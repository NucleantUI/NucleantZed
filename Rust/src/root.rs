//! What a window shows: the documents of an editor, one at a time. Or, for the checks of the path
//! frames take, a pattern.

use std::{collections::HashMap, ffi::CString, path::PathBuf, rc::Rc};

use editor::{Editor, EditorEvent};
use gpui::{
    AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, rgb,
};
use language::{Buffer, BufferEvent};
use text::{Point, PointUtf16};
use theme::{ActiveTheme, SystemAppearance};

use crate::{outbox, setup::Languages, window::WindowState};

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
    _subscriptions: [Subscription; 2],
}

/// A place in a document as the host counts it: line and column from 1, columns in UTF-16
/// units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HostPosition {
    pub line: u32,
    pub column: u32,
}

impl HostPosition {
    pub(crate) fn from_point(point: PointUtf16) -> Self {
        Self {
            line: point.row + 1,
            column: point.column + 1,
        }
    }

    pub(crate) fn to_point(self) -> PointUtf16 {
        PointUtf16::new(self.line.saturating_sub(1), self.column.saturating_sub(1))
    }
}

/// A window's root view.
pub(crate) struct Root {
    content: Content,
    /// Frames drawn so far.
    frame: usize,
    state: Rc<WindowState>,
    documents: HashMap<u64, Document>,
    /// The document shown.
    active: Option<u64>,
    next_document: u64,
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
        Self {
            content,
            frame: 0,
            state,
            documents: HashMap::new(),
            active: None,
            next_document: 1,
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
        let buffer = cx.new(|cx| {
            let buffer = Buffer::local(text, cx);
            buffer.set_language_registry(languages);
            buffer
        });
        let editor = cx.new(|cx| Editor::for_buffer(buffer.clone(), None, window, cx));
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
                    .children(self.active_editor().cloned())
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
