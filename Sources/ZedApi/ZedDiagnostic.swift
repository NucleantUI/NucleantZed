//
//  ZedDiagnostic.swift
//  ZedApi
//
//  What is wrong with a document, what there is to say about a place in it,
//  and what could be changed there.
//

public enum ZedDiagnosticSeverity: String, Hashable, Sendable, Codable, CaseIterable {
    case error, warning, information, hint
}

/// Something to tell the user about a stretch of a document: it is
/// underlined, and the message is shown when the pointer is over it.
///
/// ```swift
/// ZedDiagnostic(
///     range: ZedRange(startLine: 2, startColumn: 5, endLine: 2, endColumn: 9),
///     severity: .error, message: "oops is not defined"
/// )
/// ```
public struct ZedDiagnostic: Hashable, Sendable, Codable {
    public var range: ZedRange
    public var severity: ZedDiagnosticSeverity
    public var message: String
    /// Who says so ("pyflakes"), shown after the message. The source the
    /// diagnostics were set under, when `nil`.
    public var source: String?
    /// The rule's name or number ("E501"), shown after the source.
    public var code: String?

    public init(
        range: ZedRange,
        severity: ZedDiagnosticSeverity = .error,
        message: String,
        source: String? = nil,
        code: String? = nil
    ) {
        self.range = range
        self.severity = severity
        self.message = message
        self.source = source
        self.code = code
    }
}

/// What there is to say about what is under the pointer.
///
/// ```swift
/// ZedHover(.code("def area(self) -> float", language: "Python"),
///          .markdown("The area, in **square metres**."))
/// ```
public struct ZedHover: Hashable, Sendable, Codable {
    /// Shown one under the other.
    public var contents: [ZedText]
    /// What it is about: highlighted while the hover is up.
    public var range: ZedRange?

    public init(contents: [ZedText], range: ZedRange? = nil) {
        self.contents = contents
        self.range = range
    }

    public init(_ contents: ZedText..., range: ZedRange? = nil) {
        self.contents = contents
        self.range = range
    }
}

/// A change on offer for a place in a document: a quick fix, a refactoring.
///
/// ```swift
/// ZedCodeAction(title: "Import os", edits: [
///     .insert("import os\n", at: ZedPosition(line: 1, column: 1))
/// ])
/// ```
public struct ZedCodeAction: Hashable, Sendable, Codable {
    /// What the menu calls it.
    public var title: String
    /// What choosing it does, as one step to undo. Their ranges are against
    /// the text as it was when the actions were asked for.
    public var edits: [ZedTextEdit]

    public init(title: String, edits: [ZedTextEdit]) {
        self.title = title
        self.edits = edits
    }
}
