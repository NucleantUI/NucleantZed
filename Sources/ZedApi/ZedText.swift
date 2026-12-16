//
//  ZedText.swift
//  ZedApi
//
//  Text an editor shows beside the code, and text it puts into it.
//

/// Text to show: in a hover, or as a completion's documentation.
///
/// ```swift
/// .plain("Returns the length.")
/// .markdown("Returns the **length** of `values`.")
/// .code("def len(values) -> int", language: "Python")
/// ```
public struct ZedText: Hashable, Sendable, Codable {

    public enum Kind: String, Hashable, Sendable, Codable {
        /// Shown as it is written.
        case plain
        /// Markdown.
        case markdown
        /// Code, coloured as its language.
        case code
    }

    public var kind: Kind
    public var value: String
    /// The language of `code`, by Zed's name for it ("Python", "Rust").
    public var language: String?

    public init(kind: Kind, value: String, language: String? = nil) {
        self.kind = kind
        self.value = value
        self.language = language
    }

    public static func plain(_ value: String) -> ZedText {
        ZedText(kind: .plain, value: value)
    }

    public static func markdown(_ value: String) -> ZedText {
        ZedText(kind: .markdown, value: value)
    }

    public static func code(_ value: String, language: String) -> ZedText {
        ZedText(kind: .code, value: value, language: language)
    }
}

/// A change to a document: `text` in place of what `range` holds.
public struct ZedTextEdit: Hashable, Sendable, Codable {
    public var range: ZedRange
    public var text: String

    public init(range: ZedRange, text: String) {
        self.range = range
        self.text = text
    }

    /// Puts `text` in at `position`.
    public static func insert(_ text: String, at position: ZedPosition) -> ZedTextEdit {
        ZedTextEdit(range: ZedRange(at: position), text: text)
    }

    /// Takes out what `range` holds.
    public static func delete(_ range: ZedRange) -> ZedTextEdit {
        ZedTextEdit(range: range, text: "")
    }
}
