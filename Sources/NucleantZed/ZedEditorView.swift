//
//  ZedEditorView.swift
//  NucleantZed
//
//  Zed's editor as a NucleantUI view.
//

import NucleantUI

/// Shows the editor of `model`, and takes the pointer and keys for it.
///
/// ```swift
/// ZedEditorView(editor)
///     .frame(width: 800, height: 600)
/// ```
///
/// The editor is drawn by GPUI, Zed's own UI framework, off screen; each
/// frame is copied, GPU to GPU, into the view's own texture as it is drawn,
/// so nothing in the view tree rebuilds for a caret to blink or a page to
/// scroll. It follows the view's size, scale and colour scheme (Zed's
/// settings name a light theme and a dark one), and draws nothing while no
/// view shows it. Give it a `.frame`: it takes the space it is offered.
@View
public struct ZedEditorView<Model: ZedEditorModel> {
    let model: Model

    public init(_ model: Model, _viewID: ViewID = #viewID) {
        self.model = model
        self._viewID = _viewID
    }

    @Environment(\.colorScheme) private var colorScheme

    public var body: some View {
        TextureView(source: model)
            .onChange(of: colorScheme, initial: true) {
                model.base.isDark = colorScheme == .dark
            }
            
    }
}
