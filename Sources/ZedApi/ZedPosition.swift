//
//  ZedPosition.swift
//  ZedApi
//
//  Places in a document, counted the way an app counts them.
//

/// A place in a document: a line and a column, both from 1, the column in
/// UTF-16 units. Line 1, column 1 is before the first character.
///
/// That is how Monaco counts too, so a provider written for one editor
/// reads the same for the other. Zed's own count is from 0, in bytes; the
/// library converts.
public struct ZedPosition: Hashable, Sendable, Codable, Comparable {
    public var line: Int
    public var column: Int

    public init(line: Int, column: Int) {
        self.line = line
        self.column = column
    }

    public static func < (first: ZedPosition, second: ZedPosition) -> Bool {
        (first.line, first.column) < (second.line, second.column)
    }
}

/// A stretch of a document, from `start` up to and not including `end`.
public struct ZedRange: Hashable, Sendable, Codable {
    public var start: ZedPosition
    public var end: ZedPosition

    public init(start: ZedPosition, end: ZedPosition) {
        self.start = start
        self.end = end
    }

    public init(startLine: Int, startColumn: Int, endLine: Int, endColumn: Int) {
        self.start = ZedPosition(line: startLine, column: startColumn)
        self.end = ZedPosition(line: endLine, column: endColumn)
    }

    /// The empty range at `position`.
    public init(at position: ZedPosition) {
        self.start = position
        self.end = position
    }

    public var isEmpty: Bool { start == end }
}
