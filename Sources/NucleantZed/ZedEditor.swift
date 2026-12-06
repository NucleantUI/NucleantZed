//
//  ZedEditor.swift
//  NucleantZed
//
//  The ready-made model: an editor, its documents, the one shown.
//

import Observation
import NucleantUI
import ZedApi

/// An editor and its open documents.
///
/// ```swift
/// @State private var editor = ZedEditor()
///
/// var body: some View {
///     ZedEditorView(editor)
///         .task { editor.open(ZedDocument(name: "main.py", text: source)) }
/// }
/// ```
///
/// For an app that wants to hear of every edit, or to keep its documents
/// some other way, any `ZedEditorModel` of its own will do in its place.
@MainActor
@Observable
public final class ZedEditor: ZedEditorModel {

    @ObservationIgnored public let base: ZedEditorBase

    /// The open documents, in the order they were opened.
    public private(set) var documents: [ZedDocument] = []

    /// The document the editor shows.
    public private(set) var activeDocument: ZedDocument?

    /// The caret of the document shown: what a status bar reads.
    public var cursor: ZedPosition {
        activeDocument?.cursor ?? ZedPosition(line: 1, column: 1)
    }

    public init(options: ZedEditorOptions = ZedEditorOptions()) {
        base = ZedEditorBase(options: options)
        base.attach(to: self)
    }

    /// Opens `document` and shows it. One that is already open is only
    /// shown.
    @discardableResult
    public func open(_ document: ZedDocument) -> ZedDocument {
        if !documents.contains(where: { $0 === document }) {
            openDocument(document)
            documents.append(document)
        }
        activate(document)
        return document
    }

    /// Shows `document`, which must be open.
    public func activate(_ document: ZedDocument) {
        guard documents.contains(where: { $0 === document }) else { return }
        showDocument(document)
        activeDocument = document
    }

    /// Closes `document`. The one opened before it is shown in its place.
    public func close(_ document: ZedDocument) {
        guard let index = documents.firstIndex(where: { $0 === document }) else { return }
        closeDocument(document)
        documents.remove(at: index)
        guard activeDocument === document else { return }
        activeDocument = nil
        if let next = documents.indices.contains(index) ? documents[index] : documents.last {
            activate(next)
        }
    }
}
