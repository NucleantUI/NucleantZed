//
//  LanguageServiceTests.swift
//  ZedIDETests
//
//  What ZedIDE tells the editor about a text: its checker's problems, its
//  completions, its hovers and its fixes.
//

import Testing
import NucleantZed
@testable import ZedIDECore

@MainActor
@Suite struct LanguageServiceTests {

    private let service = LanguageService()

    private func range(_ line: Int, _ start: Int, _ end: Int) -> ZedRange {
        ZedRange(startLine: line, startColumn: start, endLine: line, endColumn: end)
    }

    // MARK: Places

    @Test func columnsAreCountedInUTF16Units() {
        // The emoji is two units wide, so "name" starts at column 6.
        let source = SourceLines("x 😀 name")
        let words = source.words(inLine: 1)
        #expect(words.map(\.text) == ["x", "name"])
        #expect(words[1].columns == 6..<10)
        #expect(source.word(at: ZedPosition(line: 1, column: 7))?.text == "name")
        // Right after a word still names it: where the caret is while typing.
        #expect(source.word(at: ZedPosition(line: 1, column: 10))?.text == "name")
        #expect(source.word(at: ZedPosition(line: 1, column: 3)) == nil)
        #expect(source.trailingWhitespace(inLine: 1) == nil)
        #expect(SourceLines("ab \t").trailingWhitespace(inLine: 1) == 3..<5)
    }

    // MARK: The checker

    @Test func theCheckerFindsOneOfEachInTheSample() {
        let problems = service.checker.problems(in: SampleProject.problems, language: .python)
        #expect(problems.map(\.code) == ["trailing-whitespace", "todo", "brackets", "line-length"])
        #expect(problems.map(\.severity) == [.hint, .information, .error, .warning])
        #expect(problems[0].range == range(4, 48, 51))
        #expect(problems[1].range == range(7, 3, 7))
        // The bracket that closes the wrong one.
        #expect(problems[2].range == range(8, 25, 26))
        #expect(problems[2].message == "This ) closes the [ opened on line 8")
        #expect(problems[3].range.start == ZedPosition(line: 10, column: 101))
    }

    @Test func theOtherSampleFilesAreClean() {
        #expect(service.checker.problems(in: SampleProject.shapes, language: .python).isEmpty)
        #expect(service.checker.problems(in: SampleProject.main, language: .rust).isEmpty)
        #expect(service.checker.problems(in: SampleProject.readme, language: .markdown).isEmpty)
    }

    @Test func bracketsInStringsAndCommentsAreNotCounted() {
        let python = "print(\"(\")  # a ) in a comment\nvalue = '['\n"
        #expect(service.checker.problems(in: python, language: .python).isEmpty)
        // A lifetime's apostrophe starts no string.
        let rust = "fn first<'a>(items: &'a [u8]) -> &'a u8 { &items[0] } // }\n"
        #expect(service.checker.problems(in: rust, language: .rust).isEmpty)

        let open = service.checker.problems(in: "call(\n", language: .python)
        #expect(open.map(\.message) == ["This ( is never closed"])
        let closed = service.checker.problems(in: "]\n", language: .python)
        #expect(closed.map(\.message) == ["Nothing is open for this ] to close"])
        // Prose is not checked for them.
        #expect(service.checker.problems(in: "a) b) c)\n", language: .markdown).isEmpty)
    }

    // MARK: Completions

    @Test func completionsAreKeywordsAndTheNamesInTheFile() {
        let text = "def total_area(shapes):\n    return sum(shapes)\ntot"
        let completions = service.completions(
            in: text, language: "Python", at: ZedPosition(line: 3, column: 4), context: ZedCompletionContext()
        )
        let labels = completions.map(\.label)
        #expect(labels.contains("return"))
        #expect(labels.contains("total_area"))
        #expect(labels.contains("shapes"))
        // Not what is being typed, and each name once.
        #expect(!labels.contains("tot"))
        #expect(labels.count { $0 == "shapes" } == 1)
        #expect(completions.first { $0.label == "return" }?.kind == .keyword)

        // After a dot: names, no keywords.
        let dotted = service.completions(
            in: text + ".", language: "Python", at: ZedPosition(line: 3, column: 5),
            context: ZedCompletionContext(triggerCharacter: ".")
        )
        #expect(!dotted.map(\.label).contains("return"))
        #expect(dotted.map(\.label).contains("total_area"))
    }

    // MARK: Hover

    @Test func aHoverShowsTheLineThatDefinesTheName() {
        // "area" in `shape.area()`, on the line of `total_area`'s body.
        let line = SampleProject.shapes.split(separator: "\n", omittingEmptySubsequences: false)
            .firstIndex { $0.contains("shape.area()") }! + 1
        let hover = service.hover(
            in: SampleProject.shapes, language: "Python", at: ZedPosition(line: line, column: 23)
        )
        #expect(hover?.contents.first == .code("def area(self):", language: "Python"))
        #expect(hover?.contents.last == .markdown("Defined on line 8."))
        #expect(hover?.range == range(line, 22, 26))

        // A name the file does not define says nothing.
        #expect(service.hover(in: SampleProject.shapes, language: "Python",
                              at: ZedPosition(line: 1, column: 9)) == nil)
        // Rust's defining words.
        let rust = service.hover(in: SampleProject.main, language: "Rust", at: ZedPosition(line: 14, column: 20))
        #expect(rust?.contents.first == .code("struct Point {", language: "Rust"))
    }

    // MARK: Code actions

    @Test func aLineThatEndsInSpacesIsOfferedAFix() {
        let text = "one  \ntwo\nthree\t\n"
        let first = service.codeActions(in: text, range: ZedRange(at: ZedPosition(line: 1, column: 2)))
        #expect(first.map(\.title) == [
            "Remove trailing whitespace", "Remove trailing whitespace on all 2 lines",
        ])
        #expect(first[0].edits == [.delete(range(1, 4, 6))])
        #expect(first[1].edits == [.delete(range(1, 4, 6)), .delete(range(3, 6, 7))])

        // On a line that does not, only the one for the whole file.
        let second = service.codeActions(in: text, range: ZedRange(at: ZedPosition(line: 2, column: 1)))
        #expect(second.map(\.title) == ["Remove trailing whitespace on all 2 lines"])
        #expect(service.codeActions(in: "clean\n", range: ZedRange(at: ZedPosition(line: 1, column: 1))).isEmpty)
    }
}
