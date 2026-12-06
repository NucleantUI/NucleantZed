# NucleantZed

[Zed](https://zed.dev)'s editor as a NucleantUI view. The editor is drawn by GPUI, Zed's own UI framework, off screen, and every frame is copied GPU to GPU into the view's own Vulkan image, the way NucleantCEF shows a page.

```swift
import NucleantUI
import NucleantZed

@View
struct Editor {
    @State private var editor = ZedEditor()

    var body: some View {
        ZedEditorView(editor)
            .task { editor.open(ZedDocument(name: "main.py", text: "print('hello')\n")) }
    }
}
```

It is the editor and not the whole of Zed: no project panel, no language servers, no extensions. What a language server would tell the editor, the app tells it, in Swift.

macOS only for now.

> **The licence.** The Swift and Rust source in this repo is MIT. The library built from it is not: it contains Zed's `editor`, `language`, `theme`, `settings` and the crates under them, which are GPL-3.0-or-later (GPUI alone is Apache-2.0). An app that ships NucleantZed ships that code and is bound by the GPL's terms. A release's library has the licence of every crate in it, and of Zed's themes, icons and fonts, in `THIRD-PARTY-NOTICES.md`: inside the framework, and attached to the release.

## Documents

A `ZedDocument` is a text with a name. The name's extension picks the language; the text is always the current one.

```swift
let document = editor.open(ZedDocument(name: "notes.md", text: "# Notes\n"))

document.text                // what is in the editor now
document.text = "# Other\n"  // replaces it
document.cursor              // ZedPosition(line: 1, column: 1)
document.select(ZedRange(startLine: 1, startColumn: 3, endLine: 1, endColumn: 8))
document.apply([.insert("> ", at: ZedPosition(line: 1, column: 1))])   // one step to undo
document.isReadOnly = true
```

Lines and columns count from 1, and a column counts UTF-16 units, as Monaco's do.

`ZedEditor` keeps the open documents and the one shown (`open`, `activate`, `close`). An app that wants to hear of every edit writes its own model instead: any `@Observable` class that is a `ZedEditorModel`.

```swift
@MainActor @Observable
final class Notes: ZedEditorModel {
    @ObservationIgnored let base = ZedEditorBase()
    let document = ZedDocument(name: "notes.md")
    private(set) var words = 0

    init() { openDocument(document) }

    func documentDidChange(_ document: ZedDocument) {
        words = document.text.split(separator: " ").count
    }
}
```

`selectionDidChange(in:)` and `languageDidChange(in:)` are there too. Each does nothing unless the model has its own.

## The language API

Completions, hovers and code actions are asked for, of a provider. Diagnostics and snippets are handed over. The types (`ZedCompletion`, `ZedDiagnostic`, `ZedHover`, …) are in the `ZedApi` product, which has no NucleantUI in it.

```swift
@MainActor
final class Python: ZedCompletionProvider, ZedHoverProvider, ZedCodeActionProvider {

    var completionTriggerCharacters: Set<Character> { ["."] }

    func completions(
        in document: ZedDocument, at position: ZedPosition, context: ZedCompletionContext
    ) async -> [ZedCompletion] {
        [
            ZedCompletion(label: "print", kind: .function, detail: "print(*values)",
                          documentation: .markdown("Prints the **values**.")),
            .snippet("main", body: "if __name__ == \"__main__\":\n\t${0:pass}"),
        ]
    }

    func hover(in document: ZedDocument, at position: ZedPosition) async -> ZedHover? {
        ZedHover(.code("def area(self) -> float", language: "Python"),
                 .markdown("The area, in **square metres**."))
    }

    func codeActions(in document: ZedDocument, range: ZedRange) async -> [ZedCodeAction] {
        [ZedCodeAction(title: "Import os", edits: [
            .insert("import os\n", at: ZedPosition(line: 1, column: 1)),
        ])]
    }
}

editor.setCompletionProvider(python)
editor.setHoverProvider(python)
editor.setCodeActionProvider(python)
```

- **Completions.** Asked while a word is typed, when a trigger character is, and when the user asks for the list. The editor narrows the list itself, so give everything that could follow. An entry can replace a range, carry further edits (an import at the top of the file) and be a snippet with tab stops.
- **Snippets.** `editor.setSnippets(_:for:)` keeps a list per language ("Python"); they are offered in the completion list, with or without a provider.
- **Diagnostics.** `editor.setDiagnostics(_:for:source:)`. Each source's replace what it set before and leave the others' alone, so a linter and a type checker each set their own. They are underlined, marked in the scroll bar, shown under the pointer, and stepped through with F8.
- **Hovers.** Plain text, markdown or code, one under the other.
- **Code actions.** Asked about the selection when the user presses ⌘. and shown as a menu under the caret. Choosing one makes its edits as one step to undo.

A provider may take its time: when more is typed before it answers, the answer is dropped and the task it runs in is cancelled. The editor holds a provider weakly. Usually the model is the provider, or owns it.

## Settings

Zed's settings are for every editor in the app.

```swift
ZedRuntime.settings = ZedSettings(fontSize: 13, tabSize: 4, softWrap: true, minimap: false)
```

`json` takes any other Zed setting, written as a Zed settings file writes it. The editor follows the view's colour scheme, with the light and the dark theme the settings name.

## The demo

`Examples/ZedIDE` is a small code editor for a folder, a package of its own that uses NucleantZed as an outside app would.

```sh
cd Examples/ZedIDE
swift run ZedIDE [folder]
```

- **Files:** a sidebar with the folder's text files and a field for a new one.
- **Tabs:** one per open file, with a dot while it has unsaved changes.
- **Menu commands:** ⌘S saves, ⌥⌘S saves all, Revert to Saved, ⇧⌘W closes the tab.
- **Problems:** a strip under the editor with the file's diagnostics (⌘J); a press on one goes to it.
- **Font size:** ⌘= and ⌘-.
- **Status bar:** the caret's line and column, the language, the count of problems.

With no folder it opens a sample project it writes to `~/Library/Application Support/ZedIDE`. Its language code is in `ZedIDECore`, written to show the API and not to be a language server: keywords and the file's own names as completions, a few snippets per language, a checker (long lines, trailing whitespace, `TODO`, brackets never closed), the defining line as a hover, and a fix that removes trailing whitespace.

## How it works

- **The Rust side** (`Rust/`) is a static library with a C API (`Rust/include/nzed.h`): GPUI's embedded mode, a window per editor that is on no screen, and Zed's `Editor` in it, on an empty Zed project (no folder, no language server, nothing on the network). Swift links it as the module `NucleantZedCore`.
- **Frames.** GPUI draws into a Metal layer in no window. Each finished frame's IOSurface is handed to Swift, which writes it into the view's `ViewTexture`. Nothing in the view tree rebuilds for a caret to blink.
- **Input.** The view's pointer, scroll, key and focus events go in as GPUI's own, and Zed's default key map does the rest. A document can be typed into with no view showing it.
- **Questions and answers.** When the editor wants completions, a hover or code actions, the Rust side posts a numbered question; Swift runs the provider in a task and answers with JSON. Diagnostics and edits go the same way in the other direction.
- **Which Zed.** `scripts/fetch_zed.py` pins the release this is built against (`v1.30.2`), and `scripts/build_zed.py` builds the library from it.

## Not done yet

- **The right button needs a NucleantUI that passes it on.** Zed's own menu comes up where the right button is pressed (cut, copy, paste, Show Code Actions, which asks the app's provider; its entries for a language server do nothing). The view hears of that button through `TextureSource.textureSecondaryDown(at:)`; with a NucleantUI that does not have it yet, a right click in the view does nothing.
- **A release.** There is none yet. The `release` workflow builds the library for both of a Mac's architectures, publishes it as `NucleantZedCore.xcframework.zip` with its third-party notices and points the package at it; until its first run the package reads the library from `Dependencies/`.
- **Other platforms.** macOS only. GPUI runs on Linux and Windows; the host for them is not written.
- **Swift files.** Zed has grammars built in for Python, Rust, Markdown, JSON, JavaScript, TypeScript, Go, C, C++, CSS, YAML, shell and a few more. Swift is an extension in Zed, and extensions are not loaded, so a `.swift` file opens as plain text.
- **Input methods.** Text composed by an input method (accents by dead keys, CJK) is not passed through; only finished characters are.
- **More of what a language server answers.** Signature help, inlay hints, go to definition, rename, document highlights and semantic tokens. Documentation fetched late for the selected completion.
- **The code action menu** is this library's own, since the pinned Zed's needs a project. It does not take the text's sideways scroll into account when it places itself.
- **Quitting with unsaved changes.** ZedIDE doesn't warn, and unsaved edits are lost.
