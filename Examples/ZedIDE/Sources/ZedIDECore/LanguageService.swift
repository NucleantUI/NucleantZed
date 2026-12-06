//
//  LanguageService.swift
//  ZedIDECore
//
//  What ZedIDE supplies to the editor in place of a language server: it is
//  the editor's completion, hover and code action provider. Written to
//  show the API, with a text and a list of keywords to go on.
//

import NucleantZed

@MainActor
public final class LanguageService: ZedCompletionProvider, ZedHoverProvider, ZedCodeActionProvider {

    public let checker = ProblemChecker()

    public init() {}

    // MARK: Completions

    /// A dot brings the list up too: what follows one is a name.
    public var completionTriggerCharacters: Set<Character> { ["."] }

    /// The language's keywords, and every name already in the document.
    /// The editor narrows the list to what is being typed.
    public func completions(
        in document: ZedDocument, at position: ZedPosition, context: ZedCompletionContext
    ) async -> [ZedCompletion] {
        completions(in: document.text, language: document.language, at: position, context: context)
    }

    public func completions(
        in text: String, language: String?, at position: ZedPosition, context: ZedCompletionContext
    ) -> [ZedCompletion] {
        let facts = LanguageFacts.named(language)
        let source = SourceLines(text)
        // The word being typed is in the text too. It is no completion of
        // itself, unless it is also somewhere else.
        let typing = source.word(at: position)?.text
        let typedOnce = typing.map { word in
            text.split { !$0.isWordCharacter }.count { $0 == word } == 1
        } ?? false

        var completions: [ZedCompletion] = []
        // After a dot comes a name, not a keyword.
        if context.triggerCharacter != "." {
            completions += facts.keywords.map {
                ZedCompletion(label: $0, kind: .keyword, detail: "\(facts.name) keyword", sortText: "1\($0)")
            }
        }
        let keywords = Set(facts.keywords)
        for word in source.words
        where word.count >= 3 && !keywords.contains(word) && !(typedOnce && word == typing)
            && word.first?.isNumber == false {
            completions.append(ZedCompletion(
                label: word, kind: .text, detail: "In this file", sortText: "2\(word)"
            ))
        }
        return completions
    }

    // MARK: Hover

    /// Over a name the document gives a meaning to (`def area`, `struct
    /// Point`): the line that does.
    public func hover(in document: ZedDocument, at position: ZedPosition) async -> ZedHover? {
        hover(in: document.text, language: document.language, at: position)
    }

    public func hover(in text: String, language: String?, at position: ZedPosition) -> ZedHover? {
        let facts = LanguageFacts.named(language)
        let source = SourceLines(text)
        guard let word = source.word(at: position),
              let definition = definition(of: word.text, in: source, facts: facts)
        else { return nil }
        let place = definition.line == position.line
            ? "Defined here." : "Defined on line \(definition.line)."
        return ZedHover(
            .code(definition.text, language: facts.name), .markdown(place),
            range: word.range
        )
    }

    /// The first line that starts with one of the language's defining words
    /// and then `name`.
    func definition(of name: String, in source: SourceLines, facts: LanguageFacts) -> (line: Int, text: String)? {
        for (index, line) in source.lines.enumerated() {
            let trimmed = line.drop { $0 == " " || $0 == "\t" }
            for definer in facts.definers where trimmed.hasPrefix(definer + " ") {
                let rest = trimmed.dropFirst(definer.count + 1)
                let defined = rest.prefix { $0.isWordCharacter }
                if defined == name {
                    return (index + 1, String(trimmed))
                }
            }
        }
        return nil
    }

    // MARK: Code actions

    /// For lines that end in spaces: taking them off.
    public func codeActions(in document: ZedDocument, range: ZedRange) async -> [ZedCodeAction] {
        codeActions(in: document.text, range: range)
    }

    public func codeActions(in text: String, range: ZedRange) -> [ZedCodeAction] {
        let source = SourceLines(text)
        func removals(_ lines: some Sequence<Int>) -> [ZedTextEdit] {
            lines.compactMap { number in
                source.trailingWhitespace(inLine: number).map { columns in
                    .delete(ZedRange(
                        startLine: number, startColumn: columns.lowerBound,
                        endLine: number, endColumn: columns.upperBound
                    ))
                }
            }
        }
        let here = removals(range.start.line...max(range.end.line, range.start.line))
        let everywhere = removals(1...max(source.lines.count, 1))
        var actions: [ZedCodeAction] = []
        if !here.isEmpty {
            actions.append(ZedCodeAction(title: "Remove trailing whitespace", edits: here))
        }
        if everywhere.count > here.count {
            actions.append(ZedCodeAction(
                title: "Remove trailing whitespace on all \(everywhere.count) lines", edits: everywhere
            ))
        }
        return actions
    }
}
