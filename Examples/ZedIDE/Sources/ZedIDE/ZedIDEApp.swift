//
//  ZedIDEApp.swift
//  ZedIDE
//
//  A small code editor on NucleantUI and NucleantZed: a project folder's
//  files in a sidebar, tabs, Zed's editor in a view, saving back to disk,
//  and completions, snippets, problems, hovers and fixes that come from
//  Swift.
//
//      swift run ZedIDE [folder]
//
//  With no folder, a sample project is made in
//  ~/Library/Application Support/ZedIDE.
//

import NucleantUI

@main
struct ZedIDEApp: NucleantApp {
    var body: some Scene {
        WindowGroup("ZedIDE") {
            IDEScreen(workspace: .shared)
        }
        .defaultSize(width: 1200, height: 780)
        .commands {
            IDECommands(workspace: .shared)
        }
    }
}

struct IDECommands: Commands {
    let workspace: Workspace

    var body: some Commands {
        CommandGroup(before: .saveItem) {
            Button("Save") { workspace.saveActive() }
                .keyboardShortcut("s")
            Button("Save All") { workspace.saveAll() }
                .keyboardShortcut("s", modifiers: [.command, .option])
            Button("Revert to Saved") { workspace.revertActive() }
            Button("Close Tab") { workspace.closeActive() }
                .keyboardShortcut("w", modifiers: [.command, .shift])
        }
        CommandMenu("View") {
            Button("Toggle Problems") { workspace.showsProblems.toggle() }
                .keyboardShortcut("j")
            Button("Bigger") { workspace.changeFontSize(by: 1) }
                .keyboardShortcut("=")
            Button("Smaller") { workspace.changeFontSize(by: -1) }
                .keyboardShortcut("-")
        }
    }
}
