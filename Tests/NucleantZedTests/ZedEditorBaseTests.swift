//
//  ZedEditorBaseTests.swift
//  NucleantZedTests
//
//  An editor before any view shows it. Its frames, in a view's texture, are
//  checked in a real window: Examples/ZedFrameCheck.
//

import Testing
@testable import NucleantZed

@MainActor
@Suite(.serialized)
struct ZedEditorBaseTests {

    @Test func anEditorIsThereBeforeAViewShowsIt() {
        let base = ZedEditorBase()
        #expect(base.isOpen)
        #expect(base.texture == nil)
        #expect(base.statistics.frames == 0)
    }

    @Test func editorsComeAndGo() async {
        for _ in 0..<5 {
            let base = ZedEditorBase()
            #expect(base.isOpen)
            // What GPUI queued for the window runs with the window gone.
            try? await Task.sleep(for: .milliseconds(10))
        }
    }

    @Test func nothingIsDrawnWithoutAView() async {
        let base = ZedEditorBase()
        try? await Task.sleep(for: .milliseconds(100))
        #expect(base.statistics.frames == 0)
    }
}
