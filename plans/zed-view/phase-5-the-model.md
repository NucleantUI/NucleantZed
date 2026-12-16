# Phase 5: the model

What an app holds: an editor, its documents, their text, the caret. In the
shape NucleantCEF and NucleantMonaco have. Done when an app can open
several documents, switch between them, read what the user typed, and be
told when it changes.

## 5.1 The protocols

**Today.** NucleantCEF's shape: a protocol names the handle (`base`), its
extension is the commands; more protocols are what the engine reports, each
method doing nothing by default; a model protocol combines them with
`TextureSource`; and a ready-made `@Observable` model for those who want
one. NucleantMonaco's `MonacoEditor` is such a model, with `CodeModel` for
a document.

**What to build.**

| Type | What it is |
|---|---|
| `ZedEditing` | Has a `base: ZedEditorBase`. Its extension: `open`, `close`, `setText`, `setLanguage`, `reveal(line:column:)`, `select`, `perform(.copy)`, `setOptions`. |
| `ZedDocumentHandler` | What the editor reports: text changed, selection changed, focus changed, the active document changed. No-ops by default. |
| `ZedEditorModel` | `ZedEditing`, `ZedDocumentHandler`, the providers of phase 6, and `TextureSource`. What `ZedEditorView` takes. |
| `ZedDocument` | `@MainActor @Observable final class`: `name`, `language`, `text`. One Zed buffer, with an editor of its own. |
| `ZedEditor` | The ready-made model: `documents`, `activeDocument`, `cursor`, `selection`. |

`ZedDocument.text` follows the buffer, as `CodeModel.text` does.

## 5.2 Documents

**The decision.** Each document is a buffer *and* an editor on it, kept
for as long as the document is open. Switching documents changes which
editor the window shows. So each keeps its own undo history, scroll
position and selection, which is what a tab is expected to do. (Monaco
does the same with one widget and many models.)

**What to build.** In Rust the window's root view holds the editors by id
and shows one. C API: create a document (text, language, name), close it,
show it.

**Language from a file name.** Zed's registry matches a path to a
language (`.py`, `Makefile`, a shebang line). Expose it, so
`ZedDocument(name: "main.py", text: …)` needs no language named.

## 5.3 Text out, and how much of it

**Today.** NucleantMonaco sends the whole document to the native side on
every edit, and says so under "not done yet": fine for source files, not
for megabytes.

**What to build.** On an edit, Rust tells the host *that* the document
changed, and a version number. The text is copied out when someone reads
it and the version has moved. `ZedDocument.text` is that: observable (it
changes when the version does), and paid for only when read.

Edits are queued and delivered after GPUI's update has unwound (1.5).

## 5.4 The caret and the selection

Reported on change: line and column of the caret, and the selected range,
counted as phase 6 counts (from 1, UTF-16 columns). `ZedEditor.cursor` is
what a status bar reads.

## 5.5 Options

A small struct, `ZedEditorOptions`: font size, font family, tab size, soft
wrap, line numbers on or off, the theme by name (or light and dark names,
to follow the system), read only. Applied through Zed's settings store, so
they hold for every editor, as they would in Zed.

**Check first.** How settings are overridden at run time without a user
settings file: the store takes user settings as JSON text.

Zed's settings are wide. This struct names the handful an embedding app
needs; a way to pass any settings JSON through is one more method, and is
there for the rest.

## 5.6 Done when

Hosted tests:

- two documents; typing into the first changes its `text` and not the
  second's;
- switching shows the other (the texture changes), and switching back
  finds the caret where it was;
- undo in one does not touch the other;
- `setText` replaces the buffer, and the handler hears of it once;
- a document named `a.rs` is Rust and one named `a.py` is Python;
- changing the font size changes the texture.
