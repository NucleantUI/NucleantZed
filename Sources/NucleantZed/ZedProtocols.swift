//
//  ZedProtocols.swift
//  NucleantZed
//
//  What a model is made of: an editor to command, and the `TextureSource`
//  side that puts its frames on screen and the view's input into it.
//

import NucleantUI

/// Everything `ZedEditorView` needs from a model.
///
/// ```swift
/// @MainActor @Observable
/// final class Notes: ZedEditorModel {
///     @ObservationIgnored let base = ZedEditorBase()
/// }
///
/// ZedEditorView(notes).frame(width: 800, height: 600)
/// ```
@MainActor
public protocol ZedEditorModel: TextureSource where Node == NucleantRenderNode {
    /// The editor itself. One per model, made with it.
    var base: ZedEditorBase { get }
}

public extension ZedEditorModel {
    func textureDidChange(_ texture: ViewTexture<NucleantRenderNode>) {
        base.textureDidChange(texture)
    }

    func textureDidMove(_ texture: ViewTexture<NucleantRenderNode>) {}

    func textureDidDisappear(_ texture: ViewTexture<NucleantRenderNode>) {
        base.textureDidDisappear(texture)
    }

    func textureInput(_ event: TextureInputEvent) {
        base.handle(event)
    }
}
