//
//  ZedProtocols.swift
//  NucleantZed
//
//  What a model is made of: an editor to command (`ZedEditing`), what the
//  editor reports (`ZedDocumentHandler`), and the `TextureSource` side that
//  puts its frames on screen and the view's input into it. `ZedEditorModel`
//  is all of them; `ZedEditor` is a ready-made one.
//

import NucleantUI
import ZedApi

/// Something with an editor in it. The commands are this protocol's
/// extension.
@MainActor
public protocol ZedEditing: AnyObject {
    /// The editor itself. One per model, made with it.
    var base: ZedEditorBase { get }
}

public extension ZedEditing {

    /// Closes `document`: its undo history and scroll position go, its text
    /// stays in the `ZedDocument`.
    func closeDocument(_ document: ZedDocument) {
        base.close(document)
    }

    /// Shows `document`, which must be open, and gives it the keys.
    func showDocument(_ document: ZedDocument) {
        base.show(document)
    }

    /// The document the editor shows.
    var shownDocument: ZedDocument? { base.shownDocument }

    /// Undo, redo, cut, copy, paste or select all, in the document shown.
    func perform(_ command: EditCommand) {
        base.perform(command)
    }
}

/// What an editor reports about its documents. Every method does nothing
/// unless the model has its own. None is called from inside a call into the
/// editor: a handler may do whatever it likes to it.
@MainActor
public protocol ZedDocumentHandler: AnyObject {
    /// The document's text changed: typed, pasted, undone, or set.
    func documentDidChange(_ document: ZedDocument)
    /// The caret moved or the selection changed.
    func selectionDidChange(in document: ZedDocument)
    /// The document got its language, or another one.
    func languageDidChange(in document: ZedDocument)
}

public extension ZedDocumentHandler {
    func documentDidChange(_ document: ZedDocument) {}
    func selectionDidChange(in document: ZedDocument) {}
    func languageDidChange(in document: ZedDocument) {}
}

/// Everything `ZedEditorView` needs from a model.
///
/// ```swift
/// @MainActor @Observable
/// final class Notes: ZedEditorModel {
///     @ObservationIgnored let base = ZedEditorBase()
///     let document = ZedDocument(name: "notes.md")
///     private(set) var words = 0
///
///     init() { openDocument(document) }
///
///     func documentDidChange(_ document: ZedDocument) {
///         words = document.text.split(separator: " ").count
///     }
/// }
///
/// ZedEditorView(notes).frame(width: 800, height: 600)
/// ```
///
/// `ZedEditor` is a ready-made one.
@MainActor
public protocol ZedEditorModel: ZedEditing, ZedDocumentHandler,
    TextureSource where Node == NucleantRenderNode {}

public extension ZedEditorModel {

    /// Opens `document` in the editor. The first one opened is shown. A
    /// document some editor already has open is left alone.
    ///
    /// From here on the model's handlers hear of the editor's documents,
    /// whether or not a view shows the editor yet.
    func openDocument(_ document: ZedDocument) {
        base.attach(to: self)
        base.open(document)
    }

    func textureDidChange(_ texture: ViewTexture<NucleantRenderNode>) {
        base.attach(to: self)
        base.textureDidChange(texture)
    }

    func textureDidMove(_ texture: ViewTexture<NucleantRenderNode>) {}

    func textureDidDisappear(_ texture: ViewTexture<NucleantRenderNode>) {
        base.textureDidDisappear(texture)
    }

    func textureInput(_ event: TextureInputEvent) {
        base.attach(to: self)
        base.handle(event)
    }

    /// The secondary button is the editor's: Zed's own menu comes up where
    /// it is pressed. A model that would have a `.contextMenu` around the
    /// view open in its place returns `false` from its own.
    func textureSecondaryDown(at point: Point) -> Bool {
        base.attach(to: self)
        base.secondaryDown(at: point)
        return true
    }

    func textureSecondaryUp(at point: Point) {
        base.secondaryUp(at: point)
    }
}
