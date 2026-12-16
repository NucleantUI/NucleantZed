//
//  ZedDocument.swift
//  NucleantZed
//
//  One text an editor has open.
//

import Observation
import ZedApi

/// A document: a name, a text, a language, a caret.
///
/// ```swift
/// let document = ZedDocument(name: "main.py", text: "print('hi')\n")
/// editor.open(document)
/// ```
///
/// Made by the app and handed to an editor, which keeps Zed's own buffer
/// and editor for it until the document is closed: so each document has its
/// own undo history, selection and scroll position. Before it is opened,
/// and after it is closed, it is a text and a name and nothing more.
///
/// Everything here is observable. `text` follows what is typed; it is
/// copied out of Zed only when it is read after a change.
@MainActor
@Observable
public final class ZedDocument: Identifiable {

    /// What the app calls it: usually a file's name. With no `language`
    /// given, the name decides the language ("main.py" is Python).
    public let name: String

    /// The name of the document's language, as Zed has it ("Python",
    /// "Rust"): `nil` for plain text, and until a grammar has loaded.
    public internal(set) var language: String?

    /// Counts the edits: changes whenever `text` does.
    public internal(set) var version = 0

    /// Where the caret is.
    public internal(set) var cursor = ZedPosition(line: 1, column: 1)

    /// What is selected: empty, at the caret, when nothing is.
    public internal(set) var selection = ZedRange(at: ZedPosition(line: 1, column: 1))

    /// Whether typing changes it. Its `text` can be set either way.
    public var isReadOnly = false {
        didSet {
            guard isReadOnly != oldValue else { return }
            base?.setReadOnly(self, isReadOnly)
        }
    }

    /// The language asked for when the document was made.
    @ObservationIgnored let requestedLanguage: String?

    /// The editor that has it open, and its id there: `nil` and 0 otherwise.
    @ObservationIgnored weak var base: ZedEditorBase?
    @ObservationIgnored var documentID: UInt64 = 0

    /// The text as last read, and the version it was read at.
    @ObservationIgnored private var storedText: String
    @ObservationIgnored private var storedVersion = 0

    public init(name: String = "", text: String = "", language: String? = nil) {
        self.name = name
        self.storedText = text
        self.requestedLanguage = language
    }

    /// The document's text.
    public var text: String {
        get {
            // Read, so whoever reads the text hears of the next edit.
            let version = version
            guard let base, documentID != 0 else { return storedText }
            if storedVersion != version, let text = base.copyText(self) {
                storedText = text
                storedVersion = version
            }
            return storedText
        }
        set {
            storedText = newValue
            if let base, documentID != 0 {
                // The edit comes back as a new version; until then, what is
                // stored is what was set.
                storedVersion = version
                base.setText(self, newValue)
            } else {
                version += 1
                storedVersion = version
            }
        }
    }

    /// Gives the document another language, by Zed's name for it.
    public func setLanguage(_ language: String) {
        if let base, documentID != 0 {
            base.setLanguage(self, language)
        } else {
            self.language = language
        }
    }

    /// Selects `range`, leaving the caret at its end, and scrolls it into
    /// view. Nothing happens while no editor has the document open.
    public func select(_ range: ZedRange) {
        base?.select(self, head: range.end, anchor: range.start)
    }

    /// Moves the caret to `position` and scrolls it into view.
    public func moveCursor(to position: ZedPosition) {
        base?.select(self, head: position, anchor: position)
    }

    /// Makes `edits`, as one step to undo: each range is against the text
    /// as it is before any of them. Nothing happens while no editor has the
    /// document open.
    public func apply(_ edits: [ZedTextEdit]) {
        base?.edit(self, edits)
    }

    /// The editor has the document now: its text is Zed's from here.
    func attach(to base: ZedEditorBase, id: UInt64) {
        self.base = base
        documentID = id
        version = 0
        storedVersion = 0
    }

    /// The editor let the document go: its text stays as it was then.
    func detach(text: String?) {
        if let text { storedText = text }
        base = nil
        documentID = 0
        storedVersion = version
    }

    /// The initial text, for the editor that opens the document.
    var textToOpenWith: String { storedText }
}
