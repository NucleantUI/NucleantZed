//
//  ProblemChecker.swift
//  ZedIDECore
//
//  The small checker ZedIDE runs a moment after each edit. What it finds
//  goes to the editor as diagnostics.
//

import ZedApi

public struct ProblemChecker: Sendable {

    /// The longest a line may be before it is remarked on.
    public var lineLimit = 100

    public init() {}

    /// What is found in `text`, in the order it appears.
    public func problems(in text: String, language: LanguageFacts) -> [ZedDiagnostic] {
        let source = SourceLines(text)
        var problems: [ZedDiagnostic] = []
        for number in 1...max(source.lines.count, 1) {
            guard let line = source.line(number) else { continue }
            let length = line.utf16.count

            if let columns = source.trailingWhitespace(inLine: number) {
                problems.append(ZedDiagnostic(
                    range: range(number, columns), severity: .hint,
                    message: "Trailing whitespace", code: "trailing-whitespace"
                ))
            }
            if length > lineLimit {
                problems.append(ZedDiagnostic(
                    range: range(number, (lineLimit + 1)..<(length + 1)), severity: .warning,
                    message: "This line is \(length) columns long: \(length - lineLimit) over \(lineLimit)",
                    code: "line-length"
                ))
            }
            for word in source.words(inLine: number) where word.text == "TODO" {
                problems.append(ZedDiagnostic(
                    range: range(number, word.columns), severity: .information,
                    message: "Something is left to do here", code: "todo"
                ))
            }
        }
        if language.checksBrackets {
            problems += bracketProblems(in: source, language: language)
        }
        return problems.sorted { $0.range.start < $1.range.start }
    }

    private func range(_ line: Int, _ columns: Range<Int>) -> ZedRange {
        ZedRange(startLine: line, startColumn: columns.lowerBound, endLine: line, endColumn: columns.upperBound)
    }

    /// Brackets closed by the wrong one, closed without being opened, or
    /// never closed. Strings and comments are skipped, a line at a time: a
    /// string that runs over several lines is not known to be one.
    private func bracketProblems(in source: SourceLines, language: LanguageFacts) -> [ZedDiagnostic] {
        let closers: [Character: Character] = [")": "(", "]": "[", "}": "{"]
        let openers = Set(closers.values)
        var open: [(bracket: Character, line: Int, column: Int)] = []
        var problems: [ZedDiagnostic] = []

        for number in 1...max(source.lines.count, 1) {
            guard let line = source.line(number) else { continue }
            var column = 1
            var quote: Character?
            var escaped = false
            var rest = line[...]
            while let character = rest.first {
                defer {
                    column += character.utf16.count
                    rest = rest.dropFirst()
                }
                if let inside = quote {
                    if escaped {
                        escaped = false
                    } else if character == "\\" {
                        escaped = true
                    } else if character == inside {
                        quote = nil
                    }
                    continue
                }
                if let comment = language.lineComment, rest.hasPrefix(comment) { break }
                if language.quotes.contains(character) {
                    quote = character
                } else if openers.contains(character) {
                    open.append((character, number, column))
                } else if let opener = closers[character] {
                    let place = range(number, column..<(column + 1))
                    guard let last = open.popLast() else {
                        problems.append(ZedDiagnostic(
                            range: place, severity: .error,
                            message: "Nothing is open for this \(character) to close", code: "brackets"
                        ))
                        continue
                    }
                    if last.bracket != opener {
                        problems.append(ZedDiagnostic(
                            range: place, severity: .error,
                            message: "This \(character) closes the \(last.bracket) opened on line \(last.line)",
                            code: "brackets"
                        ))
                    }
                }
            }
        }
        for left in open {
            problems.append(ZedDiagnostic(
                range: range(left.line, left.column..<(left.column + 1)), severity: .error,
                message: "This \(left.bracket) is never closed", code: "brackets"
            ))
        }
        return problems
    }
}
