//
//  ZedLanguageTests.swift
//  NucleantZedTests
//
//  The language API, with providers written here: what the editor asks
//  them, and what it does with what they answer. Driven as the view drives
//  an editor, through `TextureInputEvent`s; nothing here is on screen.
//

import Foundation
import Testing
import NucleantUI
@testable import NucleantZed

/// A provider of everything, that notes what it was asked and answers what
/// it was told to.
@MainActor
final class NotingProvider: ZedCompletionProvider, ZedHoverProvider, ZedCodeActionProvider {

    var completionTriggerCharacters: Set<Character> { ["."] }

    var completionsAsked: [(document: ZedDocument, position: ZedPosition, context: ZedCompletionContext)] = []
    var completions: [ZedCompletion] = []
    /// Never answer a completion: wait until the editor gives up on it.
    var neverAnswers = false
    var givenUp = 0

    var hoversAsked: [(document: ZedDocument, position: ZedPosition)] = []
    var hover: ZedHover?

    var actionsAsked: [(document: ZedDocument, range: ZedRange)] = []
    var actions: [ZedCodeAction] = []

    func completions(
        in document: ZedDocument, at position: ZedPosition, context: ZedCompletionContext
    ) async -> [ZedCompletion] {
        completionsAsked.append((document, position, context))
        if neverAnswers {
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(10))
            }
            givenUp += 1
            return []
        }
        return completions
    }

    func hover(in document: ZedDocument, at position: ZedPosition) async -> ZedHover? {
        hoversAsked.append((document, position))
        return hover
    }

    func codeActions(in document: ZedDocument, range: ZedRange) async -> [ZedCodeAction] {
        actionsAsked.append((document, range))
        return actions
    }
}

@MainActor
@Suite(.serialized)
struct ZedLanguageTests {

    // MARK: Helpers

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
        "a": 0x00, "b": 0x0B, "f": 0x03, "o": 0x1F, "p": 0x23, "r": 0x0F, "s": 0x01, "x": 0x07,
        ".": 0x2F,
    ]

    private func type(_ text: String, into editor: ZedEditor) {
        for character in text {
            let code = keyCodes[character]!
            editor.textureInput(.keyDown(keyCode: code, characters: String(character), modifiers: []))
            editor.textureInput(.keyUp(keyCode: code, characters: String(character), modifiers: []))
        }
    }

    private func press(_ keyCode: UInt16, _ characters: String?, in editor: ZedEditor,
                       modifiers: EventModifiers = []) {
        editor.textureInput(.keyDown(keyCode: keyCode, characters: characters, modifiers: modifiers))
    }

    private let returnKey: UInt16 = 0x24
    private let tabKey: UInt16 = 0x30
    private let periodKey: UInt16 = 0x2F
    private let downKey: UInt16 = 0x7D

    /// An editor with a Python document, its grammar loaded.
    private func pythonEditor(_ text: String = "") async -> (ZedEditor, ZedDocument) {
        let editor = ZedEditor()
        let document = editor.open(ZedDocument(name: "main.py", text: text))
        _ = await eventually { document.language == "Python" }
        return (editor, document)
    }

    // MARK: Completions

    @Test func typingAsksTheProviderAndTakingAnEntryPutsItIn() async {
        let (editor, document) = await pythonEditor()
        let provider = NotingProvider()
        provider.completions = [
            ZedCompletion(label: "property", kind: .class, sortText: "b"),
            ZedCompletion(
                label: "print", kind: .function, detail: "print(*values)",
                documentation: .markdown("Prints the **values**."), sortText: "a",
                additionalEdits: [.insert("import sys\n", at: ZedPosition(line: 1, column: 1))]
            ),
        ]
        editor.setCompletionProvider(provider)

        type("pr", into: editor)
        #expect(await eventually { !provider.completionsAsked.isEmpty })
        let asked = provider.completionsAsked[0]
        #expect(asked.document === document)
        #expect(asked.position == ZedPosition(line: 1, column: 2))
        #expect(asked.context.triggerCharacter == nil)

        // The list is up once the editor has the answer. The entry sorted
        // first is the one return takes, with its further edit.
        await settle(300)
        press(returnKey, "\r", in: editor)
        #expect(await eventually { document.text == "import sys\nprint" })

        // One of the provider's own characters asks too, and is named.
        type(".", into: editor)
        #expect(await eventually {
            provider.completionsAsked.last?.context.triggerCharacter == "."
        })
        #expect(provider.completionsAsked.last?.position == ZedPosition(line: 2, column: 7))

        // Without the provider nothing is asked.
        editor.removeCompletionProvider()
        let count = provider.completionsAsked.count
        type("a", into: editor)
        await settle(200)
        #expect(provider.completionsAsked.count == count)
    }

    @Test func aProviderThatNeverAnswersDoesNotHoldTheEditorUp() async {
        let (editor, document) = await pythonEditor()
        let provider = NotingProvider()
        provider.neverAnswers = true
        editor.setCompletionProvider(provider)

        type("ab", into: editor)
        #expect(await eventually { document.text == "ab" })
        // The editor asked again for the second letter, and let the first
        // question go: its task was cancelled.
        #expect(await eventually { provider.givenUp >= 1 })
        type("s", into: editor)
        #expect(await eventually { document.text == "abs" })
    }

    @Test func aProviderIsNotKeptAlive() async {
        let (editor, document) = await pythonEditor()
        do {
            let provider = NotingProvider()
            editor.setCompletionProvider(provider)
        }
        // Gone, and asking it is asking nobody.
        type("ab", into: editor)
        #expect(await eventually { document.text == "ab" })
    }

    // MARK: Snippets

    @Test func aSnippetGoesInWithItsTabStops() async {
        let (editor, document) = await pythonEditor()
        // Of its language only, and with no completion provider at all.
        editor.setSnippets(
            [ZedSnippet(prefix: "for", body: "for ${1:item} in ${2:items}:\n\t${0:pass}",
                        description: "A for loop")],
            for: "Python"
        )
        editor.setSnippets([ZedSnippet(prefix: "fox", body: "wrong")], for: "Rust")

        type("fo", into: editor)
        await settle(400)
        press(returnKey, "\r", in: editor)
        #expect(await eventually { document.text.hasPrefix("for item in items:\n") })
        // The first tab stop is selected; tab goes to the second.
        #expect(await eventually {
            document.selection == ZedRange(startLine: 1, startColumn: 5, endLine: 1, endColumn: 9)
        })
        press(tabKey, "\t", in: editor)
        #expect(await eventually {
            document.selection == ZedRange(startLine: 1, startColumn: 13, endLine: 1, endColumn: 18)
        })
        type("x", into: editor)
        #expect(await eventually { document.text.hasPrefix("for item in x:\n") })
    }

    // MARK: Diagnostics

    @Test func diagnosticsAreTakenForAnOpenDocument() async {
        let (editor, document) = await pythonEditor("x = 1\ny = oops\n")
        let range = ZedRange(startLine: 2, startColumn: 5, endLine: 2, endColumn: 9)
        // Every severity, with and without what is optional, is read.
        let diagnostics = ZedDiagnosticSeverity.allCases.map {
            ZedDiagnostic(range: range, severity: $0, message: "oops is not defined")
        } + [ZedDiagnostic(range: range, message: "again", source: "flakes", code: "F821")]
        #expect(editor.base.setDiagnostics(diagnostics, for: document, source: "lint"))
        #expect(editor.base.setDiagnostics([], for: document, source: "lint"))
        editor.setDiagnostics(diagnostics, for: document, source: "lint")

        // Not for one that is not open here.
        let other = ZedDocument(name: "other.py")
        #expect(!editor.base.setDiagnostics(diagnostics, for: other, source: "lint"))
    }

    // MARK: Hover

    @Test func theHoverProviderIsAskedWhatIsUnderThePointer() async {
        let (editor, document) = await pythonEditor("alpha beta gamma\nsecond line\n")
        let provider = NotingProvider()
        provider.hover = ZedHover(
            .code("alpha: int", language: "Python"), .markdown("The **first**."),
            range: ZedRange(startLine: 1, startColumn: 1, endLine: 1, endColumn: 6)
        )
        editor.setHoverProvider(provider)
        await settle(100)

        // Where a press at that place puts the caret says what is there.
        let place = Point(x: 150, y: 8)
        editor.textureInput(.pointerMoved(place))
        editor.textureInput(.pointerDown(place))
        editor.textureInput(.pointerUp(place, inside: true))
        #expect(await eventually { document.cursor.column > 1 })
        let pressed = document.cursor
        #expect(pressed.line == 1)
        #expect((2...16).contains(pressed.column), "the place is in the text")

        // The pointer away, and back: the provider is asked about that
        // place, counted from 1.
        editor.textureInput(.pointerMoved(Point(x: 600, y: 400)))
        await settle(100)
        editor.textureInput(.pointerMoved(place))
        #expect(await eventually { !provider.hoversAsked.isEmpty })
        let asked = provider.hoversAsked[0]
        #expect(asked.document === document)
        #expect(asked.position.line == 1)
        #expect(abs(asked.position.column - pressed.column) <= 1)
    }

    // MARK: Code actions

    @Test func aCodeActionChangesTheTextAsOneStep() async {
        let (editor, document) = await pythonEditor("y = oops\n")
        let oops = ZedRange(startLine: 1, startColumn: 5, endLine: 1, endColumn: 9)
        let provider = NotingProvider()
        provider.actions = [
            ZedCodeAction(title: "Rename to whoops", edits: [
                ZedTextEdit(range: oops, text: "whoops"),
                .insert("# renamed\n", at: ZedPosition(line: 1, column: 1)),
            ]),
            ZedCodeAction(title: "Remove the line", edits: [
                .delete(ZedRange(startLine: 1, startColumn: 1, endLine: 2, endColumn: 1)),
            ]),
        ]
        editor.setCodeActionProvider(provider)
        // The view has the keys, as it does when the user asks: a menu in a
        // window that does not is taken down at once.
        editor.textureInput(.focusChanged(true))
        document.select(oops)
        #expect(await eventually { document.selection == oops })

        // Command-period asks about the selection.
        press(periodKey, ".", in: editor, modifiers: [.command])
        #expect(await eventually { !provider.actionsAsked.isEmpty })
        #expect(provider.actionsAsked[0].document === document)
        #expect(provider.actionsAsked[0].range == oops)

        // The menu is up once the editor has the answer; return takes the
        // first, and one undo puts all of it back.
        await settle(300)
        press(returnKey, "\r", in: editor)
        #expect(await eventually { document.text == "# renamed\ny = whoops\n" })
        await settle(400)
        editor.perform(.undo)
        #expect(await eventually { document.text == "y = oops\n" })
    }

    // MARK: Zed's menu

    @Test func theSecondaryButtonBringsUpZedsMenu() async {
        let (editor, document) = await pythonEditor("alpha beta gamma\nsecond line\n")
        let provider = NotingProvider()
        editor.setCodeActionProvider(provider)
        await settle(100)

        // The press is the editor's, as its view asks it, and puts the
        // caret where it is made. Nothing gave the view the keys first.
        let place = Point(x: 150, y: 8)
        #expect(editor.textureSecondaryDown(at: place))
        editor.textureSecondaryUp(at: place)
        #expect(await eventually { document.cursor.column > 1 })
        #expect(document.cursor.line == 1)
        let pressed = document.cursor

        // Zed's own menu is up, its first entry selected: nine below it is
        // Show Code Actions, which asks the provider about that place.
        await settle(300)
        for _ in 0..<9 {
            press(downKey, nil, in: editor)
        }
        press(returnKey, "\r", in: editor)
        #expect(await eventually { !provider.actionsAsked.isEmpty })
        #expect(provider.actionsAsked.first?.range == ZedRange(at: pressed))
    }

    @Test func aRightClickInTheViewIsTheEditors() async {
        let (editor, document) = await pythonEditor("alpha beta gamma\nsecond line\n")
        let provider = NotingProvider()
        editor.setCodeActionProvider(provider)
        // The view in a host with no window, as NucleantUI's own tests
        // host a view: 400 by 300, the editor filling it.
        let host = ViewHost(root: ZedEditorView(editor).frame(width: 400, height: 300))
        host.setSize(Size(width: 400, height: 300))
        _ = host.update()
        await settle(100)

        // The host's right click goes to the editor, which takes it: the
        // caret is where it was made.
        host.secondaryClick(at: Point(x: 150, y: 8))
        host.secondaryRelease(at: Point(x: 150, y: 8))
        #expect(await eventually { document.cursor.column > 1 })
        let pressed = document.cursor

        // The view has the keys now, so the host's keys reach Zed's menu:
        // nine down from its first entry is Show Code Actions.
        await settle(300)
        for _ in 0..<9 {
            host.keyDown(keyCode: downKey, characters: nil)
        }
        host.keyDown(keyCode: returnKey, characters: "\r")
        #expect(await eventually { !provider.actionsAsked.isEmpty })
        #expect(provider.actionsAsked.first?.range == ZedRange(at: pressed))
    }

    // MARK: Edits

    @Test func editsAreOneStepToUndo() async {
        let editor = ZedEditor()
        let document = editor.open(ZedDocument(text: "one two\nthree\n"))
        await settle()

        document.apply([
            ZedTextEdit(range: ZedRange(startLine: 1, startColumn: 1, endLine: 1, endColumn: 4), text: "1"),
            ZedTextEdit(range: ZedRange(startLine: 2, startColumn: 1, endLine: 2, endColumn: 6), text: "3"),
        ])
        #expect(await eventually { document.text == "1 two\n3\n" })
        editor.perform(.undo)
        #expect(await eventually { document.text == "one two\nthree\n" })
    }
}
