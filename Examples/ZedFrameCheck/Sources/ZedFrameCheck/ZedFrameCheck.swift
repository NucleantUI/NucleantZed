//
//  ZedFrameCheck.swift
//  ZedFrameCheck
//
//  Checks, in a real window, that the frames GPUI draws reach the texture of
//  the view that shows them whole and the right way up (`FrameCheck`), says
//  what it found, and quits: status 0 when every check passed.
//
//      swift run ZedFrameCheck
//

import Foundation
import NucleantUI
import NucleantZed

@main
struct ZedFrameCheck: NucleantApp {
    init() {
        // The checks start with the window's first pass. Where there is none
        // (the screen is off, the session is locked), say so and stop.
        DispatchQueue.main.asyncAfter(deadline: .now() + 30) {
            print("CHECK: FAILED  not done after 30 seconds: is the window on a screen that is on?")
            exit(2)
        }
    }

    var body: some Scene {
        WindowGroup("NucleantZed frame check") {
            CheckScreen()
        }
        .defaultSize(width: 800, height: 420)
    }
}

@View
struct CheckScreen {
    @State private var check = FrameCheck()

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 12) {
                ZedEditorView(check.quarters)
                    .frame(width: check.quartersWidth, height: 200)
                ZedEditorView(check.cycle)
                    .frame(width: 300, height: 200)
            }
            VStack(alignment: .leading, spacing: 4) {
                ForEach(check.report, id: \.self) { line in
                    Text(line)
                }
            }
            .frame(width: 760, height: 150, alignment: .topLeading)
        }
        .padding(16)
        .task { await check.run() }
    }
}
