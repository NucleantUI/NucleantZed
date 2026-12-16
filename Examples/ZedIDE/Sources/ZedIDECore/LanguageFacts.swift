//
//  LanguageFacts.swift
//  ZedIDECore
//
//  What ZedIDE knows about a language: a list of its keywords, a few
//  snippets, and how its comments and names look. Enough to show the
//  editor's language API at work; nowhere near a language server.
//

import ZedApi

public struct LanguageFacts: Sendable {

    /// The language, by Zed's name for it.
    public var name: String
    public var keywords: [String]
    public var snippets: [ZedSnippet]
    /// The words a line that gives something a name starts with, each
    /// followed by the name: `def area`, `struct Point`.
    public var definers: [String]
    /// What starts a comment that runs to the end of its line.
    public var lineComment: String?
    /// The characters a string starts and ends with.
    public var quotes: Set<Character>
    /// Whether brackets are worth checking: not in prose.
    public var checksBrackets: Bool

    public static let python = LanguageFacts(
        name: "Python",
        keywords: [
            "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
            "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
            "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return",
            "True", "try", "while", "with", "yield",
        ],
        snippets: [
            ZedSnippet(prefix: "def", body: "def ${1:name}(${2:arguments}):\n\t${0:pass}",
                       description: "A function"),
            ZedSnippet(prefix: "class",
                       body: "class ${1:Name}:\n\tdef __init__(self${2:, arguments}):\n\t\t${0:pass}",
                       description: "A class"),
            ZedSnippet(prefix: "for", body: "for ${1:item} in ${2:items}:\n\t${0:pass}",
                       description: "A for loop"),
            ZedSnippet(prefix: "if", body: "if ${1:condition}:\n\t${0:pass}",
                       description: "An if"),
            ZedSnippet(prefix: "main", body: "if __name__ == \"__main__\":\n\t${0:main()}",
                       description: "Run when started as a script"),
        ],
        definers: ["def", "class", "async def"],
        lineComment: "#",
        quotes: ["\"", "'"],
        checksBrackets: true
    )

    public static let rust = LanguageFacts(
        name: "Rust",
        keywords: [
            "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
            "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
            "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
            "trait", "true", "type", "unsafe", "use", "where", "while",
        ],
        snippets: [
            ZedSnippet(prefix: "fn", body: "fn ${1:name}(${2:arguments}) ${3:-> ${4:Type} }{\n\t$0\n}",
                       description: "A function"),
            ZedSnippet(prefix: "struct", body: "struct ${1:Name} {\n\t${2:field}: ${3:Type},\n}",
                       description: "A struct"),
            ZedSnippet(prefix: "impl", body: "impl ${1:Name} {\n\t$0\n}",
                       description: "An impl block"),
            ZedSnippet(prefix: "for", body: "for ${1:item} in ${2:items} {\n\t$0\n}",
                       description: "A for loop"),
            ZedSnippet(prefix: "match", body: "match ${1:value} {\n\t${2:pattern} => ${3:result},\n\t_ => $0,\n}",
                       description: "A match"),
        ],
        definers: [
            "fn", "pub fn", "struct", "pub struct", "enum", "pub enum", "trait", "pub trait",
            "const", "static", "type", "mod",
        ],
        lineComment: "//",
        // Not the apostrophe: it also starts a lifetime.
        quotes: ["\""],
        checksBrackets: true
    )

    public static let markdown = LanguageFacts(
        name: "Markdown",
        keywords: [],
        snippets: [
            ZedSnippet(prefix: "link", body: "[${1:text}](${2:address})", description: "A link"),
            ZedSnippet(prefix: "code", body: "```${1:language}\n$0\n```", description: "A block of code"),
        ],
        definers: [],
        lineComment: nil,
        quotes: [],
        checksBrackets: false
    )

    /// The languages ZedIDE has something to say about.
    public static let known: [LanguageFacts] = [.python, .rust, .markdown]

    /// What is known of the language named, or of none: its names still
    /// complete, and its lines are still checked.
    public static func named(_ name: String?) -> LanguageFacts {
        known.first { $0.name == name } ?? LanguageFacts(
            name: name ?? "", keywords: [], snippets: [], definers: [],
            lineComment: nil, quotes: [], checksBrackets: false
        )
    }
}
