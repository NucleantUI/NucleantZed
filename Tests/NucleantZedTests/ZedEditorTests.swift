//
//  ZedEditorTests.swift
//  NucleantZedTests
//
//  An editor, driven as the view drives it: `TextureInputEvent`s into the
//  model, and what the model then says. No window of NucleantUI's and no
//  system events: the editor is laid out without a view, and typed into
//  through the same call the view makes.
//

import Foundation
import Testing
import NucleantUI
@testable import NucleantZed

/// A model that counts what it hears.
@MainActor
final class CountingModel: ZedEditorModel {
    let base = ZedEditorBase()
    var changes: [ZedDocument] = []
    var selections = 0
    var languages: [String?] = []

    func documentDidChange(_ document: ZedDocument) { changes.append(document) }
    func selectionDidChange(in document: ZedDocument) { selections += 1 }
    func languageDidChange(in document: ZedDocument) { languages.append(document.language) }
}

@MainActor
@Suite(.serialized)
struct ZedEditorTests {

    // MARK: Helpers

    /// Lets GPUI's tasks and the editor's reports run.
    private func settle(_ milliseconds: Int = 40) async {
        try? await Task.sleep(for: .milliseconds(milliseconds))
    }

    /// `condition`, asked every 10 ms for up to five seconds.
    private func eventually(_ condition: () -> Bool) async -> Bool {
        for _ in 0..<500 {
            if condition() { return true }
            try? await Task.sleep(for: .milliseconds(10))
        }
        return condition()
    }

    /// The US layout's key codes for what the tests type.
    private let keyCodes: [Character: UInt16] = [
        "a": 0x00, "b": 0x0B, "c": 0x08, "d": 0x02, "e": 0x0E, "f": 0x03, "i": 0x22, "n": 0x2D,
        "o": 0x1F, "p": 0x23, "r": 0x0F, "t": 0x11, "x": 0x07, "y": 0x10, "z": 0x06, " ": 0x31,
    ]

    private func type<Model: ZedEditorModel>(_ text: String, into model: Model) {
        for character in text {
            let code = keyCodes[Character(character.lowercased())]!
            let modifiers: EventModifiers = character.isUppercase ? [.shift] : []
            model.textureInput(.keyDown(keyCode: code, characters: String(character), modifiers: modifiers))
            model.textureInput(.keyUp(keyCode: code, characters: String(character), modifiers: modifiers))
        }
    }

    private func press<Model: ZedEditorModel>(_ keyCode: UInt16, _ characters: String?, in model: Model,
                                               modifiers: EventModifiers = []) {
        model.textureInput(.keyDown(keyCode: keyCode, characters: characters, modifiers: modifiers))
    }

    private let returnKey: UInt16 = 0x24
    private let tabKey: UInt16 = 0x30
    private let backspaceKey: UInt16 = 0x33
    private let leftKey: UInt16 = 0x7B

    // MARK: Typing

    @Test func typingReachesTheDocument() async {
        let editor = ZedEditor()
        let document = editor.open(ZedDocument(name: "notes.txt"))
        await settle()

        type("abc De", into: editor)
        #expect(await eventually { document.text == "abc De" })
        #expect(document.version > 0)

        press(returnKey, "\r", in: editor)
        press(tabKey, "\t", in: editor)
        #expect(await eventually { document.text == "abc De\n    " })
        press(backspaceKey, "\u{7F}", in: editor)
        type("x", into: editor)
        press(leftKey, "\u{F702}", in: editor)
        type("y", into: editor)
        #expect(await eventually { document.text == "abc De\nyx" })
        #expect(await eventually { document.cursor == ZedPosition(line: 2, column: 2) })
        #expect(editor.cursor == ZedPosition(line: 2, column: 2))
        #expect(document.selection.isEmpty)
    }

    @Test func editCommandsRun() async {
        let editor = ZedEditor()
        let document = editor.open(ZedDocument(text: "one two"))
        await settle()

        editor.textureInput(.edit(.selectAll))
        #expect(await eventually {
            document.selection == ZedRange(startLine: 1, startColumn: 1, endLine: 1, endColumn: 8)
        })
        type("z", into: editor)
        #expect(await eventually { document.text == "z" })
        editor.perform(.undo)
        #expect(await eventually { document.text == "one two" })
        editor.perform(.redo)
        #expect(await eventually { document.text == "z" })
    }

    @Test func aReadOnlyDocumentIsNotTypedInto() async {
        let editor = ZedEditor()
        let document = editor.open(ZedDocument(text: "fixed"))
        document.isReadOnly = true
        await settle()
        type("abc", into: editor)
        await settle()
        #expect(document.text == "fixed")

        // Its text can still be set.
        document.text = "changed"
        #expect(document.text == "changed")
        await settle()
        #expect(document.text == "changed")

        document.isReadOnly = false
        editor.perform(.selectAll)
        type("a", into: editor)
        #expect(await eventually { document.text == "a" })
    }

    // MARK: The pointer

    @Test func thePointerSelects() async {
        let editor = ZedEditor()
        let lines = (1...50).map { "line number \($0)" }.joined(separator: "\n")
        let document = editor.open(ZedDocument(text: lines))
        await settle(100)

        // A press far right in the first row: the end of line 1.
        editor.textureInput(.pointerMoved(Point(x: 500, y: 8)))
        editor.textureInput(.pointerDown(Point(x: 500, y: 8)))
        editor.textureInput(.pointerUp(Point(x: 500, y: 8), inside: true))
        #expect(await eventually { document.cursor == ZedPosition(line: 1, column: 14) })

        // A press, a drag down and a release select across lines. (Each press
        // of this test is in a place of its own: presses close together in
        // place and time count as one double or triple press.)
        editor.textureInput(.pointerDown(Point(x: 520, y: 8)))
        editor.textureInput(.pointerDragged(Point(x: 520, y: 200)))
        editor.textureInput(.pointerUp(Point(x: 520, y: 200), inside: true))
        #expect(await eventually {
            document.selection.start == ZedPosition(line: 1, column: 14) && document.selection.end.line > 3
        })
        #expect(document.cursor == document.selection.end)

        // Two presses in one place select a word.
        for _ in 0..<2 {
            editor.textureInput(.pointerDown(Point(x: 540, y: 8)))
            editor.textureInput(.pointerUp(Point(x: 540, y: 8), inside: true))
        }
        #expect(await eventually {
            document.selection == ZedRange(startLine: 1, startColumn: 13, endLine: 1, endColumn: 14)
        })

        // The wheel moves the page: the same press lands further down.
        editor.textureInput(.scroll(dx: 0, dy: -400))
        await settle(100)
        editor.textureInput(.pointerDown(Point(x: 560, y: 8)))
        editor.textureInput(.pointerUp(Point(x: 560, y: 8), inside: true))
        #expect(await eventually { document.cursor.line > 5 })
    }

    // MARK: Documents

    @Test func documentsKeepToThemselves() async {
        let editor = ZedEditor()
        let first = editor.open(ZedDocument(name: "first.txt", text: "first"))
        let second = editor.open(ZedDocument(name: "second.txt", text: "second"))
        #expect(editor.documents.count == 2)
        #expect(editor.activeDocument === second)
        await settle()

        // Typing goes to the one shown.
        type("a", into: editor)
        #expect(await eventually { second.text == "asecond" })
        #expect(first.text == "first")

        // Switching shows the other, with its own caret.
        editor.activate(first)
        first.moveCursor(to: ZedPosition(line: 1, column: 6))
        await settle()
        type("b", into: editor)
        #expect(await eventually { first.text == "firstb" })
        #expect(second.text == "asecond")

        // Back: the caret is where it was left, after the "a".
        editor.activate(second)
        await settle()
        type("c", into: editor)
        #expect(await eventually { second.text == "acsecond" })

        // Undo in one does not touch the other.
        editor.perform(.undo)
        #expect(await eventually { second.text == "second" || second.text == "asecond" })
        #expect(first.text == "firstb")

        // Closing the one shown shows the one before it, and keeps the text.
        let text = second.text
        editor.close(second)
        #expect(editor.documents.count == 1)
        #expect(editor.activeDocument === first)
        #expect(second.text == text)
        await settle()
        type("d", into: editor)
        #expect(await eventually { first.text == "firstbd" })
    }

    @Test func setTextIsHeardOnce() async {
        let model = CountingModel()
        let document = ZedDocument(name: "a.txt", text: "before")
        // A model hears of its documents from the first one it opens: no
        // view has shown this editor.
        model.openDocument(document)
        await settle()
        model.changes.removeAll()

        document.text = "after"
        #expect(document.text == "after")
        #expect(await eventually { model.changes.count == 1 })
        await settle()
        #expect(model.changes.count == 1)
        #expect(model.changes.first === document)
        #expect(document.text == "after")
    }

    @Test func theNameDecidesTheLanguage() async {
        let model = CountingModel()
        let rust = ZedDocument(name: "a.rs", text: "fn main() {}\n")
        let python = ZedDocument(name: "a.py", text: "print(1)\n")
        let plain = ZedDocument(name: "a.unknown-extension", text: "text\n")
        let named = ZedDocument(name: "untitled", text: "{}\n", language: "JSON")
        for document in [rust, python, plain, named] { model.openDocument(document) }

        #expect(await eventually { rust.language == "Rust" })
        #expect(await eventually { python.language == "Python" })
        #expect(await eventually { named.language == "JSON" })
        #expect(plain.language == nil)
        #expect(model.languages.contains("Rust"))

        plain.setLanguage("Markdown")
        #expect(await eventually { plain.language == "Markdown" })
    }

    @Test func aDocumentBeforeAndAfterAnEditor() async {
        let document = ZedDocument(name: "a.txt", text: "alone")
        #expect(document.text == "alone")
        document.text = "still alone"
        #expect(document.text == "still alone")
        #expect(document.version == 1)

        do {
            let editor = ZedEditor()
            editor.open(document)
            await settle()
            type("a", into: editor)
            #expect(await eventually { document.text == "astill alone" })
        }
        // The editor is gone; the text is the document's.
        await settle()
        #expect(document.text == "astill alone")
    }

    // MARK: Settings

    @Test func settingsReachTheEditor() async {
        defer { ZedRuntime.settings = ZedSettings() }
        let editor = ZedEditor()
        let document = editor.open(ZedDocument(name: "a.txt"))
        await settle()

        ZedRuntime.settings = ZedSettings(tabSize: 2)
        #expect(ZedRuntime.settings.tabSize == 2)
        await settle()
        press(tabKey, "\t", in: editor)
        #expect(await eventually { document.text == "  " })

        // Any other of Zed's settings, as its settings file writes them.
        ZedRuntime.settings = ZedSettings(json: #"{"tab_size": 8}"#)
        await settle()
        editor.perform(.selectAll)
        press(tabKey, "\t", in: editor)
        #expect(await eventually { document.text == "        " })

        // What does not parse is not taken.
        let before = ZedRuntime.settings
        ZedRuntime.settings = ZedSettings(json: "not json")
        #expect(ZedRuntime.settings == before)
    }
}
