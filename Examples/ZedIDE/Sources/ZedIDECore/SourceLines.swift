//
//  SourceLines.swift
//  ZedIDECore
//
//  A text as lines, with places counted as the editor counts them: lines
//  and columns from 1, columns in UTF-16 units.
//

import ZedApi

extension Character {
    /// Whether the character can be part of a name.
    var isWordCharacter: Bool { isLetter || isNumber || self == "_" }
}

public struct SourceLines {

    public let lines: [Substring]

    public init(_ text: String) {
        lines = text.split(separator: "\n", omittingEmptySubsequences: false)
    }

    /// The line numbered `number`, from 1.
    public func line(_ number: Int) -> Substring? {
        lines.indices.contains(number - 1) ? lines[number - 1] : nil
    }

    /// The names in `line`, each with the columns it takes up: from its
    /// first to just past its last.
    public func words(inLine number: Int) -> [(text: String, columns: Range<Int>)] {
        guard let line = line(number) else { return [] }
        var words: [(String, Range<Int>)] = []
        var word = ""
        var start = 1
        var column = 1
        for character in line {
            if character.isWordCharacter {
                if word.isEmpty { start = column }
                word.append(character)
            } else if !word.isEmpty {
                words.append((word, start..<column))
                word = ""
            }
            column += character.utf16.count
        }
        if !word.isEmpty { words.append((word, start..<column)) }
        return words
    }

    /// The name at `position`: the one the place is in, or right after.
    public func word(at position: ZedPosition) -> (text: String, range: ZedRange)? {
        for word in words(inLine: position.line)
        where word.columns.contains(position.column) || word.columns.upperBound == position.column {
            let range = ZedRange(
                startLine: position.line, startColumn: word.columns.lowerBound,
                endLine: position.line, endColumn: word.columns.upperBound
            )
            return (word.text, range)
        }
        return nil
    }

    /// Every name in the text, once each, in the order they first appear.
    public var words: [String] {
        var seen: Set<String> = []
        var words: [String] = []
        for number in 1...max(lines.count, 1) {
            for word in self.words(inLine: number) where seen.insert(word.text).inserted {
                words.append(word.text)
            }
        }
        return words
    }

    /// The columns of the spaces and tabs `line` ends with: `nil` when it
    /// ends with none.
    public func trailingWhitespace(inLine number: Int) -> Range<Int>? {
        guard let line = line(number) else { return nil }
        let kept = line.reversed().drop { $0 == " " || $0 == "\t" }.count
        guard kept < line.count else { return nil }
        let start = line.prefix(kept).utf16.count + 1
        return start..<(line.utf16.count + 1)
    }
}
