//! What a window shows: the documents of an editor, one at a time. Or, for the checks of the path
//! frames take, a pattern.

use std::{collections::HashMap, ffi::CString, ops::Range, path::PathBuf, rc::Rc};

use editor::{Editor, EditorEvent, actions::ToggleCodeActions};
use gpui::{
    Anchor as Corner, AppContext, Context, DismissEvent, Entity, Focusable, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Styled, Subscription, Task, Window, anchored,
    deferred, div, point, px, rgb,
};
use language::{Buffer, BufferEvent};
use lsp::LanguageServerId;
use node_runtime::NodeRuntime;
use project::{LocalProjectFlags, Project};
use text::{Point, PointUtf16, ToPoint};
use theme::{ActiveTheme, SystemAppearance};
use ui::ContextMenu;

use crate::{
    outbox,
    providers::{
        self, HOST_SERVER, HostCodeAction, HostDiagnostic, HostEdit, HostPosition, HostProvider,
        PROVIDES_CODE_ACTIONS, PROVIDES_COMPLETIONS, RequestKind,
    },
    setup::{Languages, ProjectParts},
    window::WindowState,
};

/// What a window is made to show: an `nzed_content`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Content {
    /// The editor.
    Editor,
    /// Four quarters of known colours: red and green over blue and white. For checking that a
    /// frame arrives whole and the right way up.
    Quarters,
    /// One colour over the whole window, a different one each frame. For checking that no
    /// frame arrives half drawn.
    Cycle,
}

impl Content {
    pub(crate) fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Editor),
            1 => Some(Self::Quarters),
            2 => Some(Self::Cycle),
            _ => None,
        }
    }
}

/// The colours `Content::Cycle` goes through, as 0xRRGGBB.
pub const CYCLE_COLORS: [u32; 3] = [0xff0000, 0x00ff00, 0x0000ff];

/// One document: a buffer, and an editor on it that is kept for as long as the document is
/// open, so each has its own undo history, selection and scroll position.
struct Document {
    buffer: Entity<Buffer>,
    editor: Entity<Editor>,
    /// Counts the edits, so the host can tell whether the text it has is still the text.
    version: u64,
    /// What stands in for a language server.
    provider: Rc<HostProvider>,
    _subscriptions: [Subscription; 2],
}

/// The changes the host offers for a place, as a menu there.
///
/// The editor has a menu of its own for these, and no way to use it here: what fills it is
/// the project's, and what applies a choice is the workspace's.
struct ActionsMenu {
    menu: Entity<ContextMenu>,
    /// Where its top left corner goes, in the window.
    position: gpui::Point<Pixels>,
    _dismissed: Subscription,
}

/// A window's root view.
pub(crate) struct Root {
    content: Content,
    /// Frames drawn so far.
    frame: usize,
    state: Rc<WindowState>,
    /// What the editors are of: no folder, no language server, and what makes Zed's editor
    /// show its own menu where the secondary button is pressed.
    project: Entity<Project>,
    documents: HashMap<u64, Document>,
    /// The document shown.
    active: Option<u64>,
    next_document: u64,
    /// The sources diagnostics came from. A buffer keeps each one's set under its place here.
    diagnostic_sources: Vec<String>,
    actions_menu: Option<ActionsMenu>,
    /// The wait for the host's answer about what to put in that menu.
    actions_asked: Option<Task<()>>,
    _appearance: Subscription,
}

impl Root {
    pub(crate) fn new(
        content: Content,
        state: Rc<WindowState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Zed's settings name a light theme and a dark one. Which is used follows the window.
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            *SystemAppearance::global_mut(cx) = SystemAppearance(window.appearance().into());
            theme_settings::reload_theme(cx);
            theme_settings::reload_icon_theme(cx);
            let theme = cx.theme().clone();
            cx.global::<Languages>().0.set_theme(theme);
        });
        let parts = cx.global::<ProjectParts>();
        let (client, user_store, fs) = (
            parts.client.clone(),
            parts.user_store.clone(),
            parts.fs.clone(),
        );
        let languages = cx.global::<Languages>().0.clone();
        // Not Zed's own settings and tasks files, and no asking whether a folder is trusted:
        // there is none.
        let flags = LocalProjectFlags {
            init_worktree_trust: false,
            watch_global_configs: false,
        };
        let project = Project::local(
            client,
            NodeRuntime::unavailable(),
            user_store,
            languages,
            fs,
            None,
            flags,
            cx,
        );
        Self {
            content,
            frame: 0,
            state,
            project,
            documents: HashMap::new(),
            active: None,
            next_document: 1,
            diagnostic_sources: Vec::new(),
            actions_menu: None,
            actions_asked: None,
            _appearance: appearance,
        }
    }

    // MARK: Documents

    /// Makes a document, in the language named, or else the language `name` is a file name of.
    /// The first one made is shown.
    pub(crate) fn create_document(
        &mut self,
        text: String,
        language: Option<String>,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        let id = self.next_document;
        self.next_document += 1;

        let languages = cx.global::<Languages>().0.clone();
        let triggers = self.state.completion_triggers();
        let buffer = cx.new(|cx| {
            let mut buffer = Buffer::local(text, cx);
            buffer.set_language_registry(languages);
            buffer.set_completion_triggers(HOST_SERVER, triggers, cx);
            buffer
        });
        let provider = HostProvider::new(self.state.clone(), id);
        let editor = cx.new(|cx| {
            let mut editor =
                Editor::for_buffer(buffer.clone(), Some(self.project.clone()), window, cx);
            // Always there: the editor shows no hover, a diagnostic's included, without one.
            // Whether the host is asked for hovers is the provider's to check.
            editor.set_semantics_provider(Some(provider.clone()));
            if self.state.provides(PROVIDES_COMPLETIONS) {
                editor.set_completion_provider(Some(provider.clone()));
            }
            editor
        });
        let subscriptions = [
            cx.subscribe(&buffer, move |root, _, event: &BufferEvent, cx| {
                root.buffer_event(id, event, cx)
            }),
            cx.subscribe(&editor, move |root, _, event: &EditorEvent, cx| {
                root.editor_event(id, event, cx)
            }),
        ];
        self.documents.insert(
            id,
            Document {
                buffer,
                editor,
                version: 0,
                provider,
                _subscriptions: subscriptions,
            },
        );
        self.set_language(id, language, name, cx);
        if self.active.is_none() {
            self.show_document(id, window, cx);
        }
        id
    }

    pub(crate) fn close_document(&mut self, id: u64, cx: &mut Context<Self>) {
        self.documents.remove(&id);
        if self.active == Some(id) {
            self.active = None;
        }
        cx.notify();
    }

    pub(crate) fn show_document(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.documents.get(&id) else {
            return;
        };
        self.active = Some(id);
        let focus = document.editor.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(crate) fn text(&self, id: u64, cx: &Context<Self>) -> Option<String> {
        Some(self.documents.get(&id)?.buffer.read(cx).text())
    }

    pub(crate) fn set_text(&mut self, id: u64, text: String, cx: &mut Context<Self>) {
        if let Some(document) = self.documents.get(&id) {
            document.buffer.update(cx, |buffer, cx| {
                buffer.set_text(text, cx);
            });
        }
    }

    /// The name of the document's language, once it has one.
    pub(crate) fn language(&self, id: u64, cx: &Context<Self>) -> Option<String> {
        let buffer = self.documents.get(&id)?.buffer.read(cx);
        Some(buffer.language()?.name().to_string())
    }

    /// Gives the document the language named (one of Zed's: "Python", "Rust"), or else the one
    /// `name` is a file name of ("main.py", "Makefile"). A grammar is loaded on first use, so
    /// the language arrives a moment later: the host hears of it then.
    pub(crate) fn set_language(
        &mut self,
        id: u64,
        language: Option<String>,
        name: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.documents.get(&id) else {
            return;
        };
        if language.is_none() && name.is_none() {
            return;
        }
        let buffer = document.buffer.downgrade();
        let languages = cx.global::<Languages>().0.clone();
        cx.spawn(async move |_, cx| {
            let loaded = match (&language, &name) {
                (Some(language), _) => languages.language_for_name(language).await,
                (None, Some(name)) => {
                    languages
                        .load_language_for_file_path(&PathBuf::from(name))
                        .await
                }
                (None, None) => return,
            };
            match loaded {
                Ok(loaded) => {
                    buffer
                        .update(cx, |buffer, cx| buffer.set_language(Some(loaded), cx))
                        .ok();
                }
                Err(error) => log::warn!(
                    "NucleantZed: no language for {:?}: {error:#}",
                    language.or(name)
                ),
            }
        })
        .detach();
    }

    /// Where the caret is, and where the selection it ends started: the same place when
    /// nothing is selected.
    pub(crate) fn selection(
        &self,
        id: u64,
        cx: &mut Context<Self>,
    ) -> Option<(HostPosition, HostPosition)> {
        let editor = self.documents.get(&id)?.editor.clone();
        Some(editor.update(cx, |editor, cx| {
            let snapshot = editor.display_snapshot(cx);
            let selection = editor.selections.newest::<PointUtf16>(&snapshot);
            (
                HostPosition::from_point(selection.head()),
                HostPosition::from_point(selection.tail()),
            )
        }))
    }

    /// Selects from `tail` to `head`, where the caret is left, and scrolls it into view.
    pub(crate) fn select(
        &mut self,
        id: u64,
        head: HostPosition,
        tail: HostPosition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.documents.get(&id) else {
            return;
        };
        let snapshot = document.buffer.read(cx).snapshot();
        let clip = |position: HostPosition| -> Point {
            let point =
                snapshot.clip_point_utf16(text::Unclipped(position.to_point()), text::Bias::Left);
            snapshot.point_utf16_to_point(point)
        };
        let (head, tail) = (clip(head), clip(tail));
        document.editor.update(cx, |editor, cx| {
            editor.change_selections(Default::default(), window, cx, |selections| {
                selections.select_ranges([tail..head]);
            });
        });
    }

    pub(crate) fn set_read_only(&mut self, id: u64, read_only: bool, cx: &mut Context<Self>) {
        if let Some(document) = self.documents.get(&id) {
            document.editor.update(cx, |editor, cx| {
                editor.set_read_only(read_only);
                cx.notify();
            });
        }
    }

    /// The editor of the document shown.
    pub(crate) fn active_editor(&self) -> Option<&Entity<Editor>> {
        Some(&self.documents.get(&self.active?)?.editor)
    }

    // MARK: What the host supplies

    /// Which questions the host answers (`NZED_PROVIDER_*`), and the characters that ask for
    /// completions when typed.
    pub(crate) fn set_providers(
        &mut self,
        providers: u32,
        completion_triggers: String,
        cx: &mut Context<Self>,
    ) {
        self.state.set_providers(providers, &completion_triggers);
        let completes = self.state.provides(PROVIDES_COMPLETIONS);
        let triggers = self.state.completion_triggers();
        for document in self.documents.values() {
            let provider = document.provider.clone();
            document.editor.update(cx, |editor, _| {
                // With none the editor completes with the words of the buffer, as it does
                // for a file no language server knows.
                editor.set_completion_provider(completes.then_some(provider as _));
            });
            // The buffer keeps the characters: the editor tells a provider which one was
            // typed only when the buffer has it.
            document.buffer.update(cx, |buffer, cx| {
                buffer.set_completion_triggers(HOST_SERVER, triggers.clone(), cx);
            });
        }
    }

    /// Replaces the diagnostics `source` set for the document with these, as JSON. `false`
    /// when they cannot be read.
    pub(crate) fn set_diagnostics(
        &mut self,
        id: u64,
        source: String,
        json: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let Ok(diagnostics) = serde_json::from_str::<Vec<HostDiagnostic>>(json) else {
            return false;
        };
        let Some(document) = self.documents.get(&id) else {
            return true;
        };
        let server = match self.diagnostic_sources.iter().position(|it| *it == source) {
            Some(server) => server,
            None => {
                self.diagnostic_sources.push(source.clone());
                self.diagnostic_sources.len() - 1
            }
        };
        document.buffer.update(cx, |buffer, cx| {
            let set = providers::diagnostic_set(diagnostics, &source, server, &buffer.snapshot());
            buffer.update_diagnostics(LanguageServerId(server), set, cx);
        });
        true
    }

    /// Makes the edits, given as JSON, as one step to undo. Their ranges are all against the
    /// text as it is now. `false` when they cannot be read.
    pub(crate) fn edit(
        &mut self,
        id: u64,
        json: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Ok(edits) = serde_json::from_str::<Vec<HostEdit>>(json) else {
            return false;
        };
        if let Some(document) = self.documents.get(&id) {
            let snapshot = document.buffer.read(cx).snapshot();
            let edits = edits
                .into_iter()
                .map(|edit| (edit.range.points(&snapshot), edit.text))
                .collect();
            self.apply_edits(id, edits, window, cx);
        }
        true
    }

    /// Through the editor, so that undoing them puts the caret back too.
    fn apply_edits(
        &mut self,
        id: u64,
        edits: Vec<(Range<Point>, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.documents.get(&id) else {
            return;
        };
        document.buffer.update(cx, |buffer, _| {
            buffer.finalize_last_transaction();
        });
        document.editor.update(cx, |editor, cx| {
            editor.transact(window, cx, |editor, _, cx| editor.edit(edits, cx));
        });
        document.buffer.update(cx, |buffer, _| {
            buffer.finalize_last_transaction();
        });
    }

    // MARK: The changes the host offers

    /// Asks the host what it offers for the selection of the document shown, and puts the
    /// answer up as a menu under the caret. Or takes the menu down, when it is up.
    fn toggle_code_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.actions_asked = None;
        if self.actions_menu.is_some() {
            self.dismiss_code_actions(window, cx);
            return;
        }
        let Some(id) = self.active else {
            return;
        };
        let Some(document) = self.documents.get(&id) else {
            return;
        };
        let snapshot = document.buffer.read(cx).snapshot();
        let (range, position) = document.editor.update(cx, |editor, cx| {
            let display = editor.display_snapshot(cx);
            let selection = editor.selections.newest::<PointUtf16>(&display);
            let range =
                HostPosition::from_point(selection.start)..HostPosition::from_point(selection.end);

            // Where the line under the caret starts, in the window: the editor's place, its
            // gutter, and the caret's place in its text.
            let editor_snapshot = editor.snapshot(window, cx);
            let caret = editor.selections.newest_anchor().head();
            let caret = editor.to_pixel_point(caret, &editor_snapshot, window, cx);
            let style = editor.style(cx).clone();
            let font = window.text_system().resolve_font(&style.text.font());
            let font_size = style.text.font_size.to_pixels(window.rem_size());
            let line_height = style.text.line_height_in_pixels(window.rem_size());
            let gutter = editor_snapshot.gutter_dimensions(font, font_size, &style, window, cx);
            let origin = editor.last_bounds().map(|bounds| bounds.origin);
            let position = origin.unwrap_or_default()
                + caret.map_or(point(gutter.full_width(), line_height), |caret| {
                    point(gutter.full_width() + caret.x, caret.y + line_height)
                });
            (range, position)
        });

        let pending = providers::ask(
            &self.state,
            cx.foreground_executor(),
            RequestKind::CodeActions,
            id,
            range,
            None,
        );
        self.actions_asked = Some(cx.spawn_in(window, async move |root, cx| {
            let Some(json) = pending.answer().await else {
                return;
            };
            let Some(actions) = providers::parse::<Vec<HostCodeAction>>("code actions", &json)
            else {
                return;
            };
            // Their edits hold on to the text they were made for, whatever was typed since.
            let actions: Vec<_> = actions
                .into_iter()
                .map(|action| {
                    let edits: Vec<_> = action
                        .edits
                        .into_iter()
                        .map(|edit| (edit.range.edit_anchors(&snapshot), edit.text))
                        .collect();
                    (action.title, edits)
                })
                .collect();
            root.update_in(cx, |root, window, cx| {
                root.show_code_actions(id, actions, position, window, cx)
            })
            .ok();
        }));
    }

    fn show_code_actions(
        &mut self,
        id: u64,
        actions: Vec<(String, Vec<(Range<text::Anchor>, String)>)>,
        position: gpui::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if actions.is_empty() || self.active != Some(id) {
            return;
        }
        let root = cx.weak_entity();
        let menu = ContextMenu::build(window, cx, |mut menu, _, _| {
            for (title, edits) in actions {
                let root = root.clone();
                menu = menu.entry(title, None, move |window, cx| {
                    let edits = edits.clone();
                    root.update(cx, |root, cx| root.apply_code_action(id, edits, window, cx))
                        .ok();
                });
            }
            menu
        });
        window.focus(&menu.focus_handle(cx), cx);
        let dismissed = cx.subscribe_in(&menu, window, |root, _, _: &DismissEvent, window, cx| {
            root.dismiss_code_actions(window, cx);
        });
        self.actions_menu = Some(ActionsMenu {
            menu,
            position,
            _dismissed: dismissed,
        });
        cx.notify();
    }

    fn dismiss_code_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.actions_menu.take().is_none() {
            return;
        }
        if let Some(editor) = self.active_editor() {
            let focus = editor.focus_handle(cx);
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn apply_code_action(
        &mut self,
        id: u64,
        edits: Vec<(Range<text::Anchor>, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(document) = self.documents.get(&id) else {
            return;
        };
        let snapshot = document.buffer.read(cx).snapshot();
        let edits = edits
            .into_iter()
            .map(|(range, text)| {
                (
                    range.start.to_point(&snapshot)..range.end.to_point(&snapshot),
                    text,
                )
            })
            .collect();
        self.apply_edits(id, edits, window, cx);
    }

    // MARK: What the host hears

    fn buffer_event(&mut self, id: u64, event: &BufferEvent, cx: &mut Context<Self>) {
        let Some(document) = self.documents.get_mut(&id) else {
            return;
        };
        let state = self.state.clone();
        match event {
            BufferEvent::Edited { .. } => {
                document.version += 1;
                let version = document.version;
                outbox::post(cx.foreground_executor(), move || {
                    if let Some(host) = state.host()
                        && let Some(document_changed) = host.document_changed
                    {
                        document_changed(host.userdata, id, version);
                    }
                });
            }
            BufferEvent::LanguageChanged(_) => {
                let name = document
                    .buffer
                    .read(cx)
                    .language()
                    .map(|language| language.name().to_string())
                    .unwrap_or_default();
                outbox::post(cx.foreground_executor(), move || {
                    if let Some(host) = state.host()
                        && let Some(language_changed) = host.language_changed
                        && let Ok(name) = CString::new(name)
                    {
                        language_changed(host.userdata, id, name.as_ptr());
                    }
                });
            }
            _ => {}
        }
    }

    fn editor_event(&mut self, id: u64, event: &EditorEvent, cx: &mut Context<Self>) {
        if !matches!(event, EditorEvent::SelectionsChanged { .. }) {
            return;
        }
        let Some((head, tail)) = self.selection(id, cx) else {
            return;
        };
        let state = self.state.clone();
        outbox::post(cx.foreground_executor(), move || {
            if let Some(host) = state.host()
                && let Some(selection_changed) = host.selection_changed
            {
                selection_changed(
                    host.userdata,
                    id,
                    head.line,
                    head.column,
                    tail.line,
                    tail.column,
                );
            }
        });
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame += 1;
        match self.content {
            Content::Editor => {
                let font = theme_settings::setup_ui_font(window, cx);
                let colors = cx.theme().colors();
                div()
                    .size_full()
                    .font(font)
                    .text_color(colors.text)
                    .bg(colors.editor_background)
                    // Before the editor hears of it: its own menu has nothing to show here.
                    .capture_action(cx.listener(|root, _: &ToggleCodeActions, window, cx| {
                        if root.state.provides(PROVIDES_CODE_ACTIONS) {
                            cx.stop_propagation();
                            root.toggle_code_actions(window, cx);
                        }
                    }))
                    .children(self.active_editor().cloned())
                    .children(self.actions_menu.as_ref().map(|menu| {
                        deferred(
                            anchored()
                                .position(menu.position)
                                .anchor(Corner::TopLeft)
                                .snap_to_window_with_margin(px(8.))
                                .child(menu.menu.clone()),
                        )
                        .with_priority(1)
                    }))
            }
            Content::Quarters => div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .child(div().flex_1().bg(rgb(0xff0000)))
                        .child(div().flex_1().bg(rgb(0x00ff00))),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .child(div().flex_1().bg(rgb(0x0000ff)))
                        .child(div().flex_1().bg(rgb(0xffffff))),
                ),
            Content::Cycle => {
                window.request_animation_frame();
                div()
                    .size_full()
                    .bg(rgb(CYCLE_COLORS[self.frame % CYCLE_COLORS.len()]))
            }
        }
    }
}
