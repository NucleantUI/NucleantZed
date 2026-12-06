//
//  Workspace.swift
//  ZedIDE
//
//  The IDE's data: a project folder on disk, its files, the tabs, and the
//  editor they open in. The workspace is the editor's model, so it hears of
//  every edit; a moment after one it checks the file again and hands the
//  editor what it found.
//

import Foundation
import Observation
import NucleantUI
import NucleantZed
import ZedIDECore

/// One file of the project, and its document in the editor.
@MainActor
@Observable
final class ProjectFile: Identifiable {
    let url: URL
    /// Relative to the project folder.
    let path: String
    let document: ZedDocument
    /// The text on disk, as last read or written.
    private(set) var savedText: String
    /// What the checker found, the last time it ran.
    fileprivate(set) var problems: [ZedDiagnostic] = []
    /// The check that waits for the typing to stop.
    @ObservationIgnored fileprivate var pendingCheck: Task<Void, Never>?

    var name: String { url.lastPathComponent }
    var isEdited: Bool { document.text != savedText }

    init(url: URL, path: String, text: String) {
        self.url = url
        self.path = path
        // The name decides the language: "shapes.py" is Python.
        self.document = ZedDocument(name: url.lastPathComponent, text: text)
        self.savedText = text
    }

    func markSaved(_ text: String) {
        savedText = text
    }
}

/// The open project.
@MainActor
@Observable
final class Workspace: ZedEditorModel {
    /// The one project this app's window shows: shared with the menu
    /// commands, which live outside the view tree.
    static let shared = Workspace(folder: Workspace.startFolder())

    @ObservationIgnored let base = ZedEditorBase()
    @ObservationIgnored let language = LanguageService()

    let folder: URL
    private(set) var files: [ProjectFile] = []

    /// The files with a tab, in tab order, and the one showing.
    private(set) var openFiles: [ProjectFile] = []
    private(set) var activeFile: ProjectFile?

    /// The sidebar's new-file field.
    var newFileName = ""

    /// The last thing that happened, for the status bar.
    private(set) var message: String?

    private(set) var fontSize: Double = 14

    /// Whether the strip of problems under the editor is up.
    var showsProblems = true

    var name: String { folder.lastPathComponent }

    init(folder: URL) {
        self.folder = folder
        files = Workspace.readFiles(in: folder)

        ZedRuntime.settings = ZedSettings(fontSize: fontSize, minimap: false)
        // What a language server would tell the editor comes from here.
        setCompletionProvider(language)
        setHoverProvider(language)
        setCodeActionProvider(language)
        for facts in LanguageFacts.known {
            setSnippets(facts.snippets, for: facts.name)
        }

        if let first = files.first(where: { $0.name == "shapes.py" }) ?? files.first {
            open(first)
        }
        message = "Opened \(folder.path): \(files.count) file\(files.count == 1 ? "" : "s")"
    }

    func file(for document: ZedDocument) -> ProjectFile? {
        files.first { $0.document === document }
    }

    // MARK: - What the editor reports

    func documentDidChange(_ document: ZedDocument) {
        guard let file = file(for: document) else { return }
        // Not on every key: once the typing has stopped for a moment.
        file.pendingCheck?.cancel()
        file.pendingCheck = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            self?.check(file)
        }
    }

    func languageDidChange(in document: ZedDocument) {
        // The checker goes by the language: its brackets, its comments.
        if let file = file(for: document) { check(file) }
    }

    /// Runs the checker over `file` and gives the editor what it found.
    private func check(_ file: ProjectFile) {
        guard openFiles.contains(where: { $0 === file }) else { return }
        let facts = LanguageFacts.named(file.document.language)
        file.problems = language.checker.problems(in: file.document.text, language: facts)
        setDiagnostics(file.problems, for: file.document, source: "ZedIDE")
    }

    /// Puts the caret on `problem`, in the file showing.
    func goTo(_ problem: ZedDiagnostic) {
        activeFile?.document.select(problem.range)
    }

    // MARK: - Tabs

    func open(_ file: ProjectFile) {
        if !openFiles.contains(where: { $0 === file }) {
            openDocument(file.document)
            openFiles.append(file)
            check(file)
        }
        showDocument(file.document)
        activeFile = file
    }

    /// Closes the file's tab. Unsaved edits stay with the file (the sidebar
    /// still marks it) until it is saved or reverted.
    func close(_ file: ProjectFile) {
        guard let index = openFiles.firstIndex(where: { $0 === file }) else { return }
        file.pendingCheck?.cancel()
        closeDocument(file.document)
        openFiles.remove(at: index)
        file.problems = []
        guard activeFile === file else { return }
        activeFile = nil
        if let next = openFiles.indices.contains(index) ? openFiles[index] : openFiles.last {
            open(next)
        }
    }

    func closeActive() {
        if let file = activeFile { close(file) }
    }

    // MARK: - Files

    func save(_ file: ProjectFile) {
        let text = file.document.text
        do {
            try text.write(to: file.url, atomically: true, encoding: .utf8)
            file.markSaved(text)
            message = "Saved \(file.path)"
        } catch {
            message = "Could not save \(file.path): \(error.localizedDescription)"
        }
    }

    func saveActive() {
        if let file = activeFile { save(file) }
    }

    func saveAll() {
        let edited = files.filter(\.isEdited)
        for file in edited { save(file) }
        if edited.isEmpty { message = "Nothing to save" }
    }

    /// Puts the file back to what is on disk.
    func revert(_ file: ProjectFile) {
        guard let text = try? String(contentsOf: file.url, encoding: .utf8) else {
            message = "Could not read \(file.path)"
            return
        }
        file.markSaved(text)
        file.document.text = text
        message = "Reverted \(file.path)"
    }

    func revertActive() {
        if let file = activeFile { revert(file) }
    }

    /// Makes the file named in the new-file field, and opens it.
    func createFile() {
        let name = newFileName.trimmingCharacters(in: .whitespaces)
        guard !name.isEmpty else { return }
        guard !name.contains("/"), !name.hasPrefix(".") else {
            message = "“\(name)” is not a plain file name"
            return
        }
        let url = folder.appendingPathComponent(name)
        if let existing = files.first(where: { $0.url == url }) {
            newFileName = ""
            open(existing)
            return
        }
        guard !FileManager.default.fileExists(atPath: url.path) else {
            message = "\(name) already exists"
            return
        }
        do {
            try "".write(to: url, atomically: true, encoding: .utf8)
        } catch {
            message = "Could not create \(name): \(error.localizedDescription)"
            return
        }
        let file = ProjectFile(url: url, path: name, text: "")
        files.append(file)
        files.sort { $0.path.localizedStandardCompare($1.path) == .orderedAscending }
        newFileName = ""
        open(file)
        message = "Created \(name)"
    }

    // MARK: - Editor

    func changeFontSize(by step: Double) {
        let size = min(max(fontSize + step, 9), 32)
        guard size != fontSize else { return }
        fontSize = size
        ZedRuntime.settings.fontSize = size
    }

    // MARK: - Folder

    /// The folder to open: the first argument, or else a sample project in
    /// Application Support, made on first launch.
    static func startFolder() -> URL {
        let arguments = CommandLine.arguments.dropFirst().filter { !$0.hasPrefix("-") }
        if let path = arguments.first {
            return URL(fileURLWithPath: (path as NSString).expandingTildeInPath, isDirectory: true)
        }
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSTemporaryDirectory())
        let sample = support.appendingPathComponent("ZedIDE/Sample Project", isDirectory: true)
        if !FileManager.default.fileExists(atPath: sample.path) {
            try? SampleProject().write(to: sample)
        }
        return sample
    }

    /// The folder's text files, sorted by path: UTF-8, under 1 MB, not
    /// hidden, not inside a build or dependency folder.
    private static func readFiles(in folder: URL) -> [ProjectFile] {
        let skipped: Set<String> = ["node_modules", "build", "dist", "target", "__pycache__", "DerivedData"]
        guard let enumerator = FileManager.default.enumerator(
            at: folder,
            includingPropertiesForKeys: [.isRegularFileKey, .isDirectoryKey, .fileSizeKey],
            options: [.skipsHiddenFiles, .skipsPackageDescendants]
        ) else { return [] }

        let base = folder.standardizedFileURL.path + "/"
        var files: [ProjectFile] = []
        for case let url as URL in enumerator {
            let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .isDirectoryKey, .fileSizeKey])
            if values?.isDirectory == true {
                if skipped.contains(url.lastPathComponent) { enumerator.skipDescendants() }
                continue
            }
            guard values?.isRegularFile == true, (values?.fileSize ?? 0) < 1_000_000,
                  let text = try? String(contentsOf: url, encoding: .utf8) else { continue }
            let full = url.standardizedFileURL.path
            let path = full.hasPrefix(base) ? String(full.dropFirst(base.count)) : url.lastPathComponent
            files.append(ProjectFile(url: url, path: path, text: text))
            if files.count >= 500 { break }
        }
        return files.sorted { $0.path.localizedStandardCompare($1.path) == .orderedAscending }
    }
}
