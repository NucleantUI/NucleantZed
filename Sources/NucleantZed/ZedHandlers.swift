//
//  ZedHandlers.swift
//  NucleantZed
//
//  A model's handlers, as closures: how `ZedEditorBase` reaches its model
//  without being generic over it.
//

/// The handlers of a `ZedEditorModel`, bound once by
/// `ZedEditorBase.attach(to:)`. Weakly: the model holds the base, not the
/// other way round.
@MainActor
struct ZedHandlers {
    var documentDidChange: (ZedDocument) -> Void
    var selectionDidChange: (ZedDocument) -> Void
    var languageDidChange: (ZedDocument) -> Void

    init<Model: ZedEditorModel>(_ model: Model) {
        documentDidChange = { [weak model] in model?.documentDidChange($0) }
        selectionDidChange = { [weak model] in model?.selectionDidChange(in: $0) }
        languageDidChange = { [weak model] in model?.languageDidChange(in: $0) }
    }
}
