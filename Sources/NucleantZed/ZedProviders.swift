//
//  ZedProviders.swift
//  NucleantZed
//
//  The language API: what a language server would tell the editor, supplied
//  by the app. Completions, hovers and code actions are asked for, of a
//  provider; diagnostics and snippets are handed over.
//

import ZedApi

/// Fills the completion list.
///
/// ```swift
/// @MainActor
/// final class Keywords: ZedCompletionProvider {
///     func completions(
///         in document: ZedDocument, at position: ZedPosition, context: ZedCompletionContext
///     ) async -> [ZedCompletion] {
///         ["def", "class", "return"].map { ZedCompletion(label: $0, kind: .keyword) }
///     }
/// }
///
/// editor.setCompletionProvider(keywords)
/// ```
///
/// Asked whenever a word is being typed, one of the trigger characters is,
/// or the user asks for the list. The editor narrows the list itself as
/// more of the word is typed, so give every entry that could follow, not
/// only those that match what is there so far.
@MainActor
public protocol ZedCompletionProvider: AnyObject {
    /// Characters that bring the list up when typed, besides the letters of
    /// a word: a dot, for members. Read when the provider is set.
    var completionTriggerCharacters: Set<Character> { get }

    /// The entries for `position` of `document`. May take its time: an
    /// answer that comes after more was typed is dropped, and the task it
    /// runs in is cancelled then.
    func completions(
        in document: ZedDocument, at position: ZedPosition, context: ZedCompletionContext
    ) async -> [ZedCompletion]
}

public extension ZedCompletionProvider {
    var completionTriggerCharacters: Set<Character> { [] }
}

/// Says what is under the pointer.
@MainActor
public protocol ZedHoverProvider: AnyObject {
    /// What to show for `position` of `document`, or `nil` for nothing.
    func hover(in document: ZedDocument, at position: ZedPosition) async -> ZedHover?
}

/// Offers changes for a place in a document. Asked when the user asks
/// (command-period, in Zed's key map), about the selection; what it
/// answers is shown as a menu under the caret.
@MainActor
public protocol ZedCodeActionProvider: AnyObject {
    func codeActions(in document: ZedDocument, range: ZedRange) async -> [ZedCodeAction]
}

public extension ZedEditing {

    /// Has `provider` fill the completion list, for every document of this
    /// editor. It is not kept alive by the editor: usually the model is the
    /// provider, or owns it. Without one the editor completes with the
    /// words of the document.
    func setCompletionProvider<Provider: ZedCompletionProvider>(_ provider: Provider) {
        base.setCompletionProvider(provider)
    }

    func removeCompletionProvider() {
        base.removeCompletionProvider()
    }

    /// Has `provider` say what is under the pointer. Not kept alive by the
    /// editor.
    func setHoverProvider<Provider: ZedHoverProvider>(_ provider: Provider) {
        base.setHoverProvider(provider)
    }

    func removeHoverProvider() {
        base.removeHoverProvider()
    }

    /// Has `provider` offer changes. Not kept alive by the editor.
    func setCodeActionProvider<Provider: ZedCodeActionProvider>(_ provider: Provider) {
        base.setCodeActionProvider(provider)
    }

    func removeCodeActionProvider() {
        base.removeCodeActionProvider()
    }

    /// The diagnostics `source` has for `document`, which must be open
    /// here. They replace what that source set before and leave other
    /// sources' alone: a linter and a type checker each set their own. An
    /// empty list clears them.
    func setDiagnostics(_ diagnostics: [ZedDiagnostic], for document: ZedDocument, source: String) {
        base.setDiagnostics(diagnostics, for: document, source: source)
    }

    /// The snippets offered in documents of `language` (Zed's name for it:
    /// "Python"), in the completion list along with what a completion
    /// provider gives. They replace the ones set for that language before.
    func setSnippets(_ snippets: [ZedSnippet], for language: String) {
        base.setSnippets(snippets, for: language)
    }
}
