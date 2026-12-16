//
//  ZedCompletion.swift
//  ZedApi
//
//  What an editor offers while something is typed.
//

/// What a completion is: it decides the mark shown beside it.
public enum ZedCompletionKind: String, Hashable, Sendable, Codable, CaseIterable {
    case method, function, constructor, field, variable
    case `class`, `struct`, interface, module, property
    case event, `operator`, unit, value, constant
    case `enum`, enumMember, keyword, text, color
    case file, reference, folder, typeParameter, snippet
}

/// One entry of the completion list.
///
/// ```swift
/// ZedCompletion(label: "print", kind: .function, detail: "print(*values)")
/// ZedCompletion.snippet("for", body: "for ${1:item} in ${2:items}:\n\t$0")
/// ```
public struct ZedCompletion: Hashable, Sendable, Codable {

    /// What the list shows, and what typing is matched against.
    public var label: String
    public var kind: ZedCompletionKind?
    /// One line beside the label: a signature, a type.
    public var detail: String?
    /// Shown beside the list while the entry is selected.
    public var documentation: ZedText?
    /// What goes into the document: the label, when `nil`.
    public var insertText: String?
    /// Whether `insertText` is a snippet: text with tab stops, as
    /// `ZedSnippet.body` describes.
    public var isSnippet: Bool
    /// What it replaces: the word being typed, when `nil`.
    public var range: ZedRange?
    /// Orders the list, where the labels would not.
    public var sortText: String?
    /// What typing is matched against, in place of the label. It has to be
    /// a part of the label.
    public var filterText: String?
    /// Further changes made when the entry is taken: an import at the top
    /// of the file. Their ranges are against the text as it was when the
    /// completions were asked for.
    public var additionalEdits: [ZedTextEdit]

    public init(
        label: String,
        kind: ZedCompletionKind? = nil,
        detail: String? = nil,
        documentation: ZedText? = nil,
        insertText: String? = nil,
        isSnippet: Bool = false,
        range: ZedRange? = nil,
        sortText: String? = nil,
        filterText: String? = nil,
        additionalEdits: [ZedTextEdit] = []
    ) {
        self.label = label
        self.kind = kind
        self.detail = detail
        self.documentation = documentation
        self.insertText = insertText
        self.isSnippet = isSnippet
        self.range = range
        self.sortText = sortText
        self.filterText = filterText
        self.additionalEdits = additionalEdits
    }

    /// An entry that puts in a snippet's body.
    public static func snippet(
        _ label: String, body: String, detail: String? = nil, documentation: ZedText? = nil
    ) -> ZedCompletion {
        ZedCompletion(
            label: label, kind: .snippet, detail: detail, documentation: documentation,
            insertText: body, isSnippet: true
        )
    }
}

/// Why completions are asked for.
public struct ZedCompletionContext: Hashable, Sendable {
    /// The character that brought the list up, when it was one of the
    /// provider's own (`completionTriggerCharacters`): a dot. `nil` when a
    /// word is being typed, or the user asked.
    public var triggerCharacter: Character?

    public init(triggerCharacter: Character? = nil) {
        self.triggerCharacter = triggerCharacter
    }
}

/// A piece of code offered by a short name, with places to fill in.
///
/// ```swift
/// ZedSnippet(prefix: "for", body: "for ${1:item} in ${2:items}:\n\t$0",
///            description: "A for loop")
/// ```
public struct ZedSnippet: Hashable, Sendable, Codable {
    /// What is typed to be offered it.
    public var prefix: String
    /// What goes in, in the snippet syntax language servers use: `$1`, `$2`
    /// are tab stops, in the order tab visits them; `${1:name}` is one with
    /// a text already in it, selected when the caret gets there; `$0` is
    /// where the caret ends up.
    public var body: String
    public var description: String?

    public init(prefix: String, body: String, description: String? = nil) {
        self.prefix = prefix
        self.body = body
        self.description = description
    }
}
