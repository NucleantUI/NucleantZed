# Phase 6: the language API

What the brief calls the Zed API: the app supplies completions, snippets,
diagnostics, hovers and code actions, as it would to Monaco. Done when a
provider written in Swift fills Zed's completion list, a snippet expands
with its tab stops, an error is underlined and explained on hover, and a
quick fix changes the text.

## 6.1 Where Zed takes them

**Today.** Read in `editor`:

- **`CompletionProvider`**, set with `Editor::set_completion_provider`.
  `completions(buffer, position, trigger, …)` returns a task of
  completions; `is_completion_trigger` says whether a typed character
  should ask. Also `resolve_completions`, for filling in documentation
  late, and flags for whether the editor sorts and filters the list
  itself.
- **`SemanticsProvider`**, set with `set_semantics_provider`. `hover`,
  `document_highlights`, `definitions`, inlay hints, rename. The project
  is the usual one; ours stands in for it.
- **`CodeActionProvider`**, added with `add_code_action_provider`.
  `code_actions(buffer, range, …)` and `apply_code_action`. (Read at
  `v1.31.0`. The pinned `v1.30.2` has the trait and no way to add one:
  see [progress.md](progress.md), "Found at the edge".)

**Only searched:** diagnostics. A buffer holds them by language server id
(`Buffer::update_diagnostics`), and the editor underlines what the buffer
holds. Whether the editor shows them fully (the hover text, the gutter)
with no project behind it is the thing to check first in 6.5.

## 6.2 How a question crosses to Swift and the answer comes back

**The pattern**, the same for every provider. It is `CEFQuery`'s:

1. Zed calls the Rust provider, inside an update. It makes a channel and a
   request id, queues "completions wanted: id, document, position,
   trigger" for the host, and returns a task that waits on the channel.
2. After the update unwinds, the host is told. The Swift provider is
   called. It may answer at once or later (an `async` function).
3. The answer comes back through one C call with the id. Rust resolves the
   channel; the task finishes; Zed shows the list.
4. An id that is never answered is dropped when the editor stops waiting
   (the task is dropped), and a late answer to it is ignored.

**What crosses.** The question is a few numbers and a string: plain C. The
answer is a tree (a list of items, each with optional parts): **JSON**,
encoded by Swift's `Codable` and read by serde. It is what MonacoBridge
does, it keeps the C header small, and a completion list is nowhere near
big enough for the encoding to matter.

## 6.3 The types: `ZedApi`

**What to build.** A target of its own, with no NucleantUI in it, as
`MonacoApi` is: an app's language code can depend on it alone.

- `ZedPosition(line:column:)`, `ZedRange`: **from 1, columns in UTF-16
  units, as Monaco counts.** Zed counts from 0, in bytes; Rust converts,
  against the buffer as it was when the question was asked.
- `ZedCompletion`: label, kind, detail, documentation (plain or markdown),
  insert text, whether it is a snippet, the range it replaces, sort and
  filter text, further edits.
- `ZedCompletionContext`: invoked or typed, and the character.
- `ZedDiagnostic`: range, severity, message, source, code.
- `ZedHover`: contents (markdown, plain, or code in a language), range.
- `ZedCodeAction`: title, kind, the edits it makes.
- `ZedTextEdit`: range and new text.

**Why not take `MonacoApi`'s types as they are.** It would make an app
that wants Zed fetch NucleantMonaco and with it NucleantCEF, JavaScriptKit
and PySwiftAST. The shapes are kept close instead, field for field where
the two editors agree, so moving a provider from one to the other is
renaming.

## 6.4 Completions and snippets

**What to build.**

```swift
@MainActor
public protocol ZedCompletionProvider: AnyObject {
    /// Characters that ask for completions when typed, besides letters.
    var completionTriggerCharacters: Set<Character> { get }
    func completions(
        in document: ZedDocument, at position: ZedPosition, context: ZedCompletionContext
    ) async -> [ZedCompletion]
}
```

No-op by default, as the CEF handlers are.

**Snippets.** A completion marked as a snippet has a body in the LSP
snippet syntax (`for ${1:item} in ${2:items}:\n\t$0`), which is also
Monaco's. Zed expands it with tab stops.

**Check first.** How a completion says it is a snippet. Zed's own snippet
completions are built as if a language server had sent them, carrying an
LSP item whose insert format is "snippet". Read `snippet_completions` and
the `Completion` struct in full before writing this; it decides the Rust
side's shape.

**A snippet library.** Besides completions that happen to be snippets, an
app has a fixed set per language ("def", "class", "for"). One call
registers them: `editor.setSnippets([...], for: "Python")`. Internally the
same provider answers with them; it is a convenience over 6.4, not a second
mechanism.

## 6.5 Diagnostics

**What to build.** Push, not pull, as in Monaco (`setMarkers`):

```swift
editor.setDiagnostics([ZedDiagnostic], for: document, source: "lint")
```

Replaces what that source set before. Rust turns them into a
`DiagnosticSet` on the buffer, under a server id kept for that source.

**Check first** (see 6.1): what of a diagnostic shows without a project:
the underline, the message on hover, the gutter mark, "go to next
problem". Build what works; write the rest under "Found at the edge".

## 6.6 Hover

```swift
@MainActor
public protocol ZedHoverProvider: AnyObject {
    func hover(in document: ZedDocument, at position: ZedPosition) async -> ZedHover?
}
```

Through `SemanticsProvider::hover`. The provider's other methods (inlay
hints, definitions, rename) answer "nothing" for now; each is a later
addition in the same pattern, and is listed in progress.md as not built.

## 6.7 Code actions

```swift
@MainActor
public protocol ZedCodeActionProvider: AnyObject {
    func codeActions(in document: ZedDocument, range: ZedRange) async -> [ZedCodeAction]
}
```

An action carries its edits; applying one is Rust editing the buffer in
one transaction, so it is one undo.

**Check first.** `apply_code_action` returns a `ProjectTransaction`, a
project's type. See whether it can be made without a project.

## 6.8 Done when

Hosted tests, with providers written in the test:

- typing `pr` asks the provider, and accepting the first answer leaves
  `print`;
- accepting a snippet leaves its body with the first tab stop selected,
  and tab moves to the next;
- a diagnostic on line 2 changes the texture on line 2, and is gone when
  set to none;
- a hover asked at a position reaches the provider with that position,
  counted from 1;
- a code action's edit changes the text, and one undo puts it back;
- a provider that never answers does not hang the editor.
