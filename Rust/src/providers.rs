//! What a language server would tell the editor, asked of the host instead: completions and
//! hovers. And the shapes the host's answers come in.
//!
//! A question goes out as a few numbers (`nzed_window_callbacks::request`), after the update it
//! was asked in has unwound. The answer comes back whenever the host has it, as JSON, through
//! `nzed_window_answer`. Places in both are the host's: lines and columns from 1, columns in
//! UTF-16 units, against the text as it was when the question was asked.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::CString,
    ops::Range,
    ptr,
    rc::Rc,
    sync::Arc,
};

use anyhow::Result;
use editor::{CompletionContext, CompletionProvider, Editor, GotoDefinitionKind, RenameTarget};
use futures::{channel::oneshot, future::Shared};
use gpui::{App, Context, Entity, ForegroundExecutor, Task, Window};
use language::{
    Buffer, BufferRow, BufferSnapshot, CharKind, CharScopeContext, CodeLabel, Diagnostic,
    DiagnosticEntry, DiagnosticMessage, DiagnosticSet, Transaction,
};
use lsp::LanguageServerId;
use project::{
    Completion, CompletionResponse, CompletionSource, DocumentHighlight, Hover, HoverBlock,
    HoverBlockKind, InlayHint, InvalidationStrategy, LocationLink, ProjectTransaction,
    lsp_store::{BufferSemanticTokens, CacheInlayHints, CompletionDocumentation},
};
use serde::Deserialize;
use text::{Anchor, Bias, BufferId, Point, PointUtf16, ToPointUtf16, Unclipped};

use crate::{outbox, window::WindowState};

/// What the host is asked: an `nzed_request`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RequestKind {
    Completions = 0,
    Hover = 1,
    CodeActions = 2,
}

/// The providers a host has, as bits: `NZED_PROVIDER_*`.
pub(crate) const PROVIDES_COMPLETIONS: u32 = 1;
pub(crate) const PROVIDES_HOVER: u32 = 2;
pub(crate) const PROVIDES_CODE_ACTIONS: u32 = 4;

/// The language server a buffer is told the host's completions and their characters come
/// from. It is the number the editor's own snippets carry: no server's.
pub(crate) const HOST_SERVER: LanguageServerId = LanguageServerId(usize::MAX);

// MARK: Places

/// A place in a document as the host counts it: line and column from 1, columns in UTF-16
/// units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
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

    /// The place in `snapshot` this names, or the nearest there is.
    pub(crate) fn clipped(self, snapshot: &text::BufferSnapshot) -> Point {
        let point = snapshot.clip_point_utf16(Unclipped(self.to_point()), Bias::Left);
        snapshot.point_utf16_to_point(point)
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct HostRange {
    pub start: HostPosition,
    pub end: HostPosition,
}

impl HostRange {
    pub(crate) fn points(self, snapshot: &text::BufferSnapshot) -> Range<Point> {
        let (start, end) = (self.start.clipped(snapshot), self.end.clipped(snapshot));
        start.min(end)..start.max(end)
    }

    /// Anchors that hold on to the range as the text changes, and take in what is typed at
    /// either end of it: for a range that is being typed into.
    pub(crate) fn anchors(self, snapshot: &text::BufferSnapshot) -> Range<Anchor> {
        let points = self.points(snapshot);
        snapshot.anchor_before(points.start)..snapshot.anchor_after(points.end)
    }

    /// Anchors that hold on to just the text the range has now, for an edit made later. An
    /// empty range stays before what is put in at its place.
    pub(crate) fn edit_anchors(self, snapshot: &text::BufferSnapshot) -> Range<Anchor> {
        let points = self.points(snapshot);
        if points.is_empty() {
            let place = snapshot.anchor_before(points.start);
            return place..place;
        }
        snapshot.anchor_after(points.start)..snapshot.anchor_before(points.end)
    }
}

// MARK: The host's answers

/// Text to show: plain, markdown, or code in a language.
#[derive(Deserialize)]
pub(crate) struct HostText {
    kind: HostTextKind,
    value: String,
    language: Option<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum HostTextKind {
    Plain,
    Markdown,
    Code,
}

/// Text to put in place of a range.
#[derive(Deserialize)]
pub(crate) struct HostEdit {
    pub range: HostRange,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostCompletion {
    label: String,
    kind: Option<HostCompletionKind>,
    detail: Option<String>,
    documentation: Option<HostText>,
    insert_text: Option<String>,
    #[serde(default)]
    is_snippet: bool,
    range: Option<HostRange>,
    sort_text: Option<String>,
    filter_text: Option<String>,
    #[serde(default)]
    additional_edits: Vec<HostEdit>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum HostCompletionKind {
    Method,
    Function,
    Constructor,
    Field,
    Variable,
    Class,
    Struct,
    Interface,
    Module,
    Property,
    Event,
    Operator,
    Unit,
    Value,
    Constant,
    Enum,
    EnumMember,
    Keyword,
    Text,
    Color,
    File,
    Reference,
    Folder,
    TypeParameter,
    Snippet,
}

impl HostCompletionKind {
    fn lsp(self) -> lsp::CompletionItemKind {
        use lsp::CompletionItemKind as Kind;
        match self {
            Self::Method => Kind::METHOD,
            Self::Function => Kind::FUNCTION,
            Self::Constructor => Kind::CONSTRUCTOR,
            Self::Field => Kind::FIELD,
            Self::Variable => Kind::VARIABLE,
            Self::Class => Kind::CLASS,
            Self::Struct => Kind::STRUCT,
            Self::Interface => Kind::INTERFACE,
            Self::Module => Kind::MODULE,
            Self::Property => Kind::PROPERTY,
            Self::Event => Kind::EVENT,
            Self::Operator => Kind::OPERATOR,
            Self::Unit => Kind::UNIT,
            Self::Value => Kind::VALUE,
            Self::Constant => Kind::CONSTANT,
            Self::Enum => Kind::ENUM,
            Self::EnumMember => Kind::ENUM_MEMBER,
            Self::Keyword => Kind::KEYWORD,
            Self::Text => Kind::TEXT,
            Self::Color => Kind::COLOR,
            Self::File => Kind::FILE,
            Self::Reference => Kind::REFERENCE,
            Self::Folder => Kind::FOLDER,
            Self::TypeParameter => Kind::TYPE_PARAMETER,
            Self::Snippet => Kind::SNIPPET,
        }
    }
}

#[derive(Deserialize)]
struct HostHover {
    contents: Vec<HostText>,
    range: Option<HostRange>,
}

/// Something wrong with a range of a document.
#[derive(Deserialize)]
pub(crate) struct HostDiagnostic {
    range: HostRange,
    severity: HostSeverity,
    message: String,
    source: Option<String>,
    code: Option<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum HostSeverity {
    Error,
    Warning,
    Information,
    Hint,
}

/// A change the host offers for a range: what it is called and the edits it makes.
#[derive(Deserialize)]
pub(crate) struct HostCodeAction {
    pub title: String,
    #[serde(default)]
    pub edits: Vec<HostEdit>,
}

/// The diagnostics of one source, for a buffer. `source` is what a diagnostic that names none
/// is said to come from, and `server` the number the buffer keeps that source's set under.
pub(crate) fn diagnostic_set(
    diagnostics: Vec<HostDiagnostic>,
    source: &str,
    server: usize,
    snapshot: &BufferSnapshot,
) -> DiagnosticSet {
    let entries = diagnostics.into_iter().enumerate().map(|(index, item)| {
        let mut range = item.range.points(snapshot);
        if range.is_empty() {
            // Nothing to underline: take the character after, or else the one before.
            let after =
                snapshot.clip_point(Point::new(range.end.row, range.end.column + 1), Bias::Right);
            if after > range.end {
                range.end = after;
            } else {
                range.start = snapshot.clip_point(
                    Point::new(range.start.row, range.start.column.saturating_sub(1)),
                    Bias::Left,
                );
            }
        }
        DiagnosticEntry {
            range: snapshot.point_to_point_utf16(range.start)
                ..snapshot.point_to_point_utf16(range.end),
            diagnostic: Diagnostic {
                source: Some(item.source.unwrap_or_else(|| source.to_owned())),
                code: item.code.map(lsp::NumberOrString::String),
                severity: match item.severity {
                    HostSeverity::Error => lsp::DiagnosticSeverity::ERROR,
                    HostSeverity::Warning => lsp::DiagnosticSeverity::WARNING,
                    HostSeverity::Information => lsp::DiagnosticSeverity::INFORMATION,
                    HostSeverity::Hint => lsp::DiagnosticSeverity::HINT,
                },
                message: DiagnosticMessage::plain(item.message),
                // A group is a diagnostic and the notes that belong to it. Each of these is
                // its own, under a number no other source's has.
                group_id: server * 1_000_000 + index,
                is_primary: true,
                ..Default::default()
            },
            related_information: None,
        }
    });
    DiagnosticSet::new(entries, snapshot)
}

// MARK: Questions

/// The questions a window's host has not answered yet.
#[derive(Default)]
pub(crate) struct Requests {
    last: Cell<u64>,
    waiting: RefCell<HashMap<u64, oneshot::Sender<Option<String>>>>,
}

impl Requests {
    /// The host's answer to a question, or `None` for no answer. One to a question nobody
    /// waits for any more is dropped.
    pub(crate) fn answer(&self, request: u64, answer: Option<String>) {
        let sender = self.waiting.borrow_mut().remove(&request);
        if let Some(sender) = sender {
            sender.send(answer).ok();
        }
    }
}

/// A question the host was asked, and the wait for its answer. Dropped unanswered, it tells
/// the host to stop working on it.
pub(crate) struct Pending {
    request: u64,
    state: Rc<WindowState>,
    executor: ForegroundExecutor,
    /// Whether the host got to hear the question.
    asked: Rc<Cell<bool>>,
    receiver: oneshot::Receiver<Option<String>>,
}

impl Pending {
    /// The host's answer as JSON, or `None` when it has none.
    pub(crate) async fn answer(mut self) -> Option<String> {
        (&mut self.receiver).await.ok().flatten()
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        let unanswered = self
            .state
            .requests
            .waiting
            .borrow_mut()
            .remove(&self.request)
            .is_some();
        if !unanswered || !self.asked.get() {
            return;
        }
        let (state, request) = (self.state.clone(), self.request);
        outbox::post(&self.executor, move || {
            if let Some(host) = state.host()
                && let Some(request_cancelled) = host.request_cancelled
            {
                request_cancelled(host.userdata, request);
            }
        });
    }
}

/// Asks the host about `range` of `document`. `text` is the character that was typed, for a
/// completion one brought up.
pub(crate) fn ask(
    state: &Rc<WindowState>,
    executor: &ForegroundExecutor,
    kind: RequestKind,
    document: u64,
    range: Range<HostPosition>,
    text: Option<String>,
) -> Pending {
    let request = state.requests.last.get() + 1;
    state.requests.last.set(request);
    let (sender, receiver) = oneshot::channel();
    state.requests.waiting.borrow_mut().insert(request, sender);

    let asked = Rc::new(Cell::new(false));
    let (host_state, host_asked) = (state.clone(), asked.clone());
    outbox::post(executor, move || {
        let state = host_state;
        if !state.requests.waiting.borrow().contains_key(&request) {
            return;
        }
        let Some(host) = state.host() else {
            state.requests.answer(request, None);
            return;
        };
        let Some(ask) = host.request else {
            state.requests.answer(request, None);
            return;
        };
        host_asked.set(true);
        let text = text.and_then(|text| CString::new(text).ok());
        ask(
            host.userdata,
            request,
            kind as i32,
            document,
            range.start.line,
            range.start.column,
            range.end.line,
            range.end.column,
            text.as_ref().map_or(ptr::null(), |text| text.as_ptr()),
        );
    });
    Pending {
        request,
        state: state.clone(),
        executor: executor.clone(),
        asked,
        receiver,
    }
}

pub(crate) fn parse<'a, T: Deserialize<'a>>(what: &str, json: &'a str) -> Option<T> {
    match serde_json::from_str(json) {
        Ok(value) => Some(value),
        Err(error) => {
            log::error!("NucleantZed: the host's {what} cannot be read: {error}");
            None
        }
    }
}

// MARK: The provider

/// One document's stand-in for a language server.
pub(crate) struct HostProvider {
    state: Rc<WindowState>,
    document: u64,
    /// The further edits of the completions last given, each under the number its completion
    /// carries.
    further_edits: Rc<RefCell<FurtherEdits>>,
}

type FurtherEdits = Vec<Vec<(Range<Anchor>, String)>>;

impl HostProvider {
    pub(crate) fn new(state: Rc<WindowState>, document: u64) -> Rc<Self> {
        Rc::new(Self {
            state,
            document,
            further_edits: Rc::default(),
        })
    }
}

impl HostCompletion {
    /// The completion as the editor takes one. `typed` is what it replaces unless it names a
    /// range; its further edits are left in `further_edits`.
    fn completion(
        self,
        typed: &Range<Anchor>,
        snapshot: &BufferSnapshot,
        further_edits: &mut FurtherEdits,
    ) -> Completion {
        let item = self;
        let replace_range = match item.range {
            Some(range) => range.anchors(snapshot),
            None => typed.clone(),
        };
        let new_text = item.insert_text.unwrap_or_else(|| item.label.clone());
        let documentation = match (item.documentation, &item.detail) {
            (Some(text), _) => Some(match text.kind {
                HostTextKind::Markdown => {
                    CompletionDocumentation::MultiLineMarkdown(text.value.into())
                }
                HostTextKind::Code => CompletionDocumentation::MultiLineMarkdown(
                    fenced(&text.value, text.language.as_deref()).into(),
                ),
                HostTextKind::Plain => {
                    CompletionDocumentation::MultiLinePlainText(text.value.into())
                }
            }),
            (None, Some(detail)) => {
                Some(CompletionDocumentation::SingleLine(detail.clone().into()))
            }
            (None, None) => None,
        };

        let number = further_edits.len();
        further_edits.push(
            item.additional_edits
                .into_iter()
                .map(|edit| (edit.range.edit_anchors(snapshot), edit.text))
                .collect(),
        );

        // As if a language server had sent it: that is where the editor looks for the kind,
        // the order, and whether the text is a snippet.
        let lsp_completion = lsp::CompletionItem {
            label: item.label.clone(),
            kind: item.kind.map(HostCompletionKind::lsp),
            detail: item.detail,
            sort_text: item.sort_text,
            filter_text: item.filter_text.clone(),
            insert_text_format: Some(if item.is_snippet {
                lsp::InsertTextFormat::SNIPPET
            } else {
                lsp::InsertTextFormat::PLAIN_TEXT
            }),
            data: Some(number.into()),
            ..Default::default()
        };
        Completion {
            replace_range,
            new_text,
            label: CodeLabel::plain(item.label, item.filter_text.as_deref()),
            documentation,
            source: CompletionSource::Lsp {
                insert_range: None,
                server_id: HOST_SERVER,
                lsp_completion: Box::new(lsp_completion),
                lsp_defaults: None,
                resolved: true,
            },
            icon_path: None,
            icon_color: None,
            match_start: None,
            snippet_deduplication_key: None,
            insert_text_mode: None,
            confirm: None,
            group: None,
        }
    }
}

fn fenced(code: &str, language: Option<&str>) -> String {
    format!("```{}\n{code}\n```", language.unwrap_or_default())
}

impl CompletionProvider for HostProvider {
    fn completions(
        &self,
        buffer: &Entity<Buffer>,
        buffer_position: Anchor,
        trigger: CompletionContext,
        _window: &mut Window,
        cx: &mut Context<Editor>,
    ) -> Task<Result<Vec<CompletionResponse>>> {
        let snapshot = buffer.read(cx).snapshot();
        let position = HostPosition::from_point(buffer_position.to_point_utf16(&snapshot));
        let character = (trigger.trigger_kind == lsp::CompletionTriggerKind::TRIGGER_CHARACTER)
            .then_some(trigger.trigger_character)
            .flatten();

        // What a completion replaces unless it says otherwise: the word being typed.
        let typed =
            match snapshot.surrounding_word(buffer_position, Some(CharScopeContext::Completion)) {
                (word, Some(CharKind::Word)) => snapshot.anchor_before(word.start)..buffer_position,
                _ => buffer_position..buffer_position,
            };

        let pending = ask(
            &self.state,
            cx.foreground_executor(),
            RequestKind::Completions,
            self.document,
            position..position,
            character,
        );
        let further_edits = self.further_edits.clone();
        cx.foreground_executor().spawn(async move {
            let Some(json) = pending.answer().await else {
                return Ok(Vec::new());
            };
            let Some(items) = parse::<Vec<HostCompletion>>("completions", &json) else {
                return Ok(Vec::new());
            };
            let mut further_edits = further_edits.borrow_mut();
            further_edits.clear();
            let completions = items
                .into_iter()
                .map(|item| item.completion(&typed, &snapshot, &mut further_edits))
                .collect();
            Ok(vec![CompletionResponse {
                completions,
                display_options: Default::default(),
                is_incomplete: false,
            }])
        })
    }

    fn apply_additional_edits_for_completion(
        &self,
        buffer: Entity<Buffer>,
        completions: Rc<RefCell<Box<[Completion]>>>,
        completion_index: usize,
        push_to_history: bool,
        _all_commit_ranges: Vec<Range<Anchor>>,
        cx: &mut Context<Editor>,
    ) -> Task<Result<Option<Transaction>>> {
        let number = match completions
            .borrow()
            .get(completion_index)
            .map(|it| &it.source)
        {
            Some(CompletionSource::Lsp { lsp_completion, .. }) => {
                lsp_completion.data.as_ref().and_then(|data| data.as_u64())
            }
            _ => None,
        };
        let edits = number
            .and_then(|number| self.further_edits.borrow().get(number as usize).cloned())
            .unwrap_or_default();
        if edits.is_empty() {
            return Task::ready(Ok(None));
        }
        let transaction = buffer.update(cx, |buffer, cx| {
            buffer.finalize_last_transaction();
            buffer.start_transaction();
            buffer.edit(edits, None, cx);
            buffer.end_transaction(cx)?;
            let transaction = buffer.finalize_last_transaction()?.clone();
            if !push_to_history {
                buffer.forget_transaction(transaction.id);
            }
            Some(transaction)
        });
        Task::ready(Ok(transaction))
    }

    fn is_completion_trigger(
        &self,
        buffer: &Entity<Buffer>,
        position: Anchor,
        text: &str,
        trigger_in_words: bool,
        cx: &mut Context<Editor>,
    ) -> bool {
        let mut characters = text.chars();
        let Some(character) = characters.next() else {
            return false;
        };
        if characters.next().is_some() {
            return false;
        }
        let classifier = buffer
            .read(cx)
            .snapshot()
            .char_classifier_at(position)
            .scope_context(Some(CharScopeContext::Completion));
        if trigger_in_words && classifier.is_word(character) {
            return true;
        }
        // The host's characters, which the buffer was given.
        buffer.read(cx).completion_triggers().contains(text)
    }
}

impl editor::SemanticsProvider for HostProvider {
    fn hover(
        &self,
        buffer: &Entity<Buffer>,
        position: Anchor,
        cx: &mut App,
    ) -> Option<Task<Option<Vec<Hover>>>> {
        if !self.state.provides(PROVIDES_HOVER) {
            return None;
        }
        let snapshot = buffer.read(cx).snapshot();
        let place = HostPosition::from_point(position.to_point_utf16(&snapshot));
        let pending = ask(
            &self.state,
            cx.foreground_executor(),
            RequestKind::Hover,
            self.document,
            place..place,
            None,
        );
        Some(cx.foreground_executor().spawn(async move {
            let json = pending.answer().await?;
            let hover = parse::<Option<HostHover>>("hover", &json)??;
            let contents = hover
                .contents
                .into_iter()
                .map(|text| HoverBlock {
                    text: text.value,
                    kind: match text.kind {
                        HostTextKind::Plain => HoverBlockKind::PlainText,
                        HostTextKind::Markdown => HoverBlockKind::Markdown,
                        HostTextKind::Code => HoverBlockKind::Code {
                            language: text.language.unwrap_or_default(),
                        },
                    },
                })
                .collect();
            Some(vec![Hover {
                contents,
                range: hover.range.map(|range| range.anchors(&snapshot)),
                language: snapshot.language().cloned(),
            }])
        }))
    }

    // The rest of what a language server answers is not asked of the host yet.

    fn inline_values(
        &self,
        _buffer: Entity<Buffer>,
        _range: Range<Anchor>,
        _cx: &mut App,
    ) -> Option<Task<Result<Vec<InlayHint>>>> {
        None
    }

    fn applicable_inlay_chunks(
        &self,
        _buffer: &Entity<Buffer>,
        _ranges: &[Range<Anchor>],
        _cx: &mut App,
    ) -> Vec<Range<BufferRow>> {
        Vec::new()
    }

    fn invalidate_inlay_hints(&self, _for_buffers: &collections::HashSet<BufferId>, _cx: &mut App) {
    }

    fn inlay_hints(
        &self,
        _invalidate: InvalidationStrategy,
        _buffer: Entity<Buffer>,
        _ranges: Vec<Range<Anchor>>,
        _known_chunks: Option<(clock::Global, collections::HashSet<Range<BufferRow>>)>,
        _cx: &mut App,
    ) -> Option<collections::HashMap<Range<BufferRow>, Task<Result<CacheInlayHints>>>> {
        None
    }

    fn semantic_tokens(
        &self,
        _buffer: Entity<Buffer>,
        _cx: &mut App,
    ) -> Option<Shared<Task<std::result::Result<BufferSemanticTokens, Arc<anyhow::Error>>>>> {
        None
    }

    fn supports_inlay_hints(&self, _buffer: &Entity<Buffer>, _cx: &mut App) -> bool {
        false
    }

    fn supports_semantic_tokens(&self, _buffer: &Entity<Buffer>, _cx: &mut App) -> bool {
        false
    }

    fn document_highlights(
        &self,
        _buffer: &Entity<Buffer>,
        _position: Anchor,
        _cx: &mut App,
    ) -> Option<Task<Result<Vec<DocumentHighlight>>>> {
        None
    }

    fn definitions(
        &self,
        _buffer: &Entity<Buffer>,
        _position: Anchor,
        _kind: GotoDefinitionKind,
        _cx: &mut App,
    ) -> Option<Task<Result<Option<Vec<LocationLink>>>>> {
        None
    }

    fn range_for_rename(
        &self,
        _buffer: &Entity<Buffer>,
        _position: Anchor,
        _cx: &mut App,
    ) -> Task<Result<Option<RenameTarget>>> {
        Task::ready(Ok(None))
    }

    fn perform_rename(
        &self,
        _buffer: &Entity<Buffer>,
        _position: Anchor,
        _new_name: String,
        _language_server_id: Option<LanguageServerId>,
        _cx: &mut App,
    ) -> Option<Task<Result<ProjectTransaction>>> {
        None
    }
}
