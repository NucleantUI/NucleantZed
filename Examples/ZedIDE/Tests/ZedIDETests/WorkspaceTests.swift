//
//  WorkspaceTests.swift
//  ZedIDETests
//
//  The app's model, with a real editor behind it and no window: a folder
//  is opened, typed into as the view types, checked, fixed and saved.
//

import Foundation
import Testing
import NucleantUI
import NucleantZed
import ZedIDECore
@testable import ZedIDE

@MainActor
@Suite(.serialized)
struct WorkspaceTests {

    // MARK: Helpers

    /// A workspace on a copy of the sample project, in a folder of its own.
    private func sampleWorkspace() throws -> Workspace {
        let folder = FileManager.default.temporaryDirectory
            .appendingPathComponent("ZedIDETests-\(UUID().uuidString)", isDirectory: true)
        try SampleProject().write(to: folder)
        return Workspace(folder: folder)
    }

    private func remove(_ workspace: Workspace) {
        try? FileManager.default.removeItem(at: workspace.folder)
    }

    /// `condition`, asked every 10 ms for up to five seconds.
    private func eventually(_ condition: () -> Bool) async -> Bool {
        for _ in 0..<500 {
            if condition() { return true }
            try? await Task.sleep(for: .milliseconds(10))
        }
        return condition()
    }

    private func settle(_ milliseconds: Int) async {
        try? await Task.sleep(for: .milliseconds(milliseconds))
    }

    /// The US layout's key codes for what the tests type.
    private let keyCodes: [Character: UInt16] = ["a": 0x00, "i": 0x22, "m": 0x2E, ".": 0x2F]
    private let returnKey: UInt16 = 0x24

    private func type(_ text: String, into workspace: Workspace) {
        for character in text {
            let code = keyCodes[character]!
            workspace.textureInput(.keyDown(keyCode: code, characters: String(character), modifiers: []))
            workspace.textureInput(.keyUp(keyCode: code, characters: String(character), modifiers: []))
        }
    }

    private func file(_ name: String, in workspace: Workspace) -> ProjectFile {
        workspace.files.first { $0.name == name }!
    }

    // MARK: Tests

    @Test func aFolderOpensWithItsFilesAndATab() throws {
        let workspace = try sampleWorkspace()
        defer { remove(workspace) }
        #expect(workspace.files.map(\.name) == ["main.rs", "problems.py", "README.md", "shapes.py"])
        #expect(workspace.activeFile?.name == "shapes.py")
        #expect(workspace.openFiles.count == 1)

        // A second tab, back to the first, and closing the one showing
        // shows the one beside it.
        let readme = file("README.md", in: workspace)
        workspace.open(readme)
        #expect(workspace.openFiles.map(\.name) == ["shapes.py", "README.md"])
        #expect(workspace.shownDocument === readme.document)
        workspace.open(file("shapes.py", in: workspace))
        #expect(workspace.openFiles.count == 2)
        workspace.closeActive()
        #expect(workspace.activeFile === readme)
        #expect(workspace.openFiles.map(\.name) == ["README.md"])
    }

    @Test func anOpenFileIsCheckedAndCheckedAgainAfterAnEdit() async throws {
        let workspace = try sampleWorkspace()
        defer { remove(workspace) }
        let problems = file("problems.py", in: workspace)
        workspace.open(problems)
        // All four, once the file is known to be Python: its brackets are
        // checked then.
        #expect(await eventually { problems.problems.count == 4 })
        #expect(problems.problems.map(\.severity) == [.hint, .information, .error, .warning])
        #expect(file("shapes.py", in: workspace).problems.isEmpty)

        // An edit is checked a moment after it.
        problems.document.text = "value = (1\n"
        #expect(await eventually { problems.problems.map(\.message) == ["This ( is never closed"] })
        problems.document.text = "value = (1)\n"
        #expect(await eventually { problems.problems.isEmpty })
    }

    @Test func theFixTakesTheSpacesOffTheLine() async throws {
        let workspace = try sampleWorkspace()
        defer { remove(workspace) }
        let problems = file("problems.py", in: workspace)
        workspace.open(problems)
        #expect(await eventually { problems.problems.count == 4 })
        let spaces = problems.problems[0]
        #expect(spaces.code == "trailing-whitespace")

        // The caret on the problem, as a press on its row puts it; the
        // view has the keys; command-period, and return on the first fix.
        workspace.textureInput(.focusChanged(true))
        workspace.goTo(spaces)
        #expect(await eventually { problems.document.cursor.line == spaces.range.start.line })
        workspace.textureInput(.keyDown(keyCode: 0x2F, characters: ".", modifiers: [.command]))
        await settle(400)
        workspace.textureInput(.keyDown(keyCode: returnKey, characters: "\r", modifiers: []))
        #expect(await eventually {
            problems.document.text.contains("for value in values]\n")
        })
        // And the checker, a moment later, no longer finds it.
        #expect(await eventually { problems.problems.map(\.code) == ["todo", "brackets", "line-length"] })
    }

    @Test func aSnippetOfTheLanguageIsOffered() async throws {
        let workspace = try sampleWorkspace()
        defer { remove(workspace) }
        workspace.newFileName = "new.py"
        workspace.createFile()
        let new = file("new.py", in: workspace)
        #expect(workspace.activeFile === new)
        #expect(await eventually { new.document.language == "Python" })

        type("mai", into: workspace)
        await settle(400)
        workspace.textureInput(.keyDown(keyCode: returnKey, characters: "\r", modifiers: []))
        #expect(await eventually { new.document.text.hasPrefix("if __name__ == \"__main__\":\n") })
    }

    @Test func savingWritesTheFileAndRevertingReadsIt() async throws {
        let workspace = try sampleWorkspace()
        defer { remove(workspace) }
        let shapes = file("shapes.py", in: workspace)
        let original = shapes.document.text
        #expect(!shapes.isEdited)

        shapes.document.text = "print(1)\n"
        #expect(shapes.isEdited)
        workspace.saveActive()
        #expect(!shapes.isEdited)
        #expect(try String(contentsOf: shapes.url, encoding: .utf8) == "print(1)\n")
        #expect(workspace.message == "Saved shapes.py")

        // Reverting goes back to what is on disk now.
        shapes.document.text = original
        #expect(shapes.isEdited)
        workspace.revertActive()
        #expect(shapes.document.text == "print(1)\n")
        #expect(!shapes.isEdited)
    }
}
