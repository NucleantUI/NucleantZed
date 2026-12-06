//
//  IDEViews.swift
//  ZedIDE
//
//  The window: the project's files down the left; the open files' tabs
//  over the editor; under it the problems the checker found in the file
//  showing, and a status bar.
//

import NucleantUI
import NucleantZed

/// The window's colours: the ones Zed's default dark theme draws the
/// editor with, so the editor and what is around it are one surface.
extension Color {
    static let ideEditor = Color(hex: 0x282C33)
    static let idePanel = Color(hex: 0x2F343E)
    static let ideBar = Color(hex: 0x3B414D)
    static let ideLine = Color(hex: 0x464B57)
    static let ideSelection = Color(hex: 0x454A56)
    static let ideHover = Color(hex: 0x363C46)
    static let ideText = Color(hex: 0xDCE0E5)
    static let ideDimText = Color(hex: 0x9BA1AD)
    static let ideEdited = Color(hex: 0xDEC184)
    static let ideError = Color(hex: 0xD07277)
    static let ideWarning = Color(hex: 0xDEC184)
    static let ideInformation = Color(hex: 0x74ADE8)
    static let ideHint = Color(hex: 0x788CA6)
}

@View
struct IDEScreen {
    let workspace: Workspace

    var body: some View {
        HStack(spacing: 0) {
            Sidebar(workspace: workspace)
                .frame(width: 240)
            VStack(spacing: 0) {
                EditorTabs(workspace: workspace)
                ZedEditorView(workspace)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                if workspace.showsProblems {
                    ProblemsStrip(workspace: workspace)
                        .frame(height: 132)
                }
                StatusBar(workspace: workspace)
            }
        }
        .background(Color.ideEditor)
        .colorScheme(.dark)
    }
}

// MARK: - Sidebar

@View
struct Sidebar {
    let workspace: Workspace

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(workspace.name.uppercased())
                .font(.system(size: 11, weight: .semibold))
                .foregroundColor(.ideDimText)
                .lineLimit(1)
                .padding(horizontal: 14, vertical: 10)
            ScrollView(.vertical) {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(workspace.files) { file in
                        FileRow(
                            file: file,
                            isActive: file === workspace.activeFile,
                            open: { workspace.open(file) }
                        )
                    }
                    if workspace.files.isEmpty {
                        Text("No text files in this folder.")
                            .font(.system(size: 12))
                            .foregroundColor(.ideDimText)
                            .padding(14)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(maxHeight: .infinity)
            NewFileField(workspace: workspace)
        }
        .background(Color.idePanel)
    }
}

@View
struct FileRow {
    let file: ProjectFile
    let isActive: Bool
    let open: () -> Void

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 6) {
            Text(file.path)
                .font(.system(size: 13))
                .foregroundColor(.ideText)
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
            if file.isEdited {
                Circle()
                    .fill(Color.ideEdited)
                    .frame(width: 7, height: 7)
            }
        }
        .padding(horizontal: 14, vertical: 4)
        .background(isActive ? Color.ideSelection : isHovered ? Color.ideHover : Color.clear)
        .onHover { isHovered = $0 }
        .onTapGesture { open() }
    }
}

/// Type a name, press Return (or Add): the file is made in the project
/// folder and opened.
@View
struct NewFileField {
    let workspace: Workspace

    var body: some View {
        HStack(spacing: 6) {
            TextField("new_file.py", text: Bindable(workspace).newFileName)
                .font(.system(size: 12))
                .onSubmit { workspace.createFile() }
                .frame(maxWidth: .infinity)
            BarButton(title: "Add") { workspace.createFile() }
        }
        .padding(8)
        .background(Color.ideBar)
    }
}

// MARK: - Tabs

@View
struct EditorTabs {
    let workspace: Workspace

    var body: some View {
        HStack(spacing: 0) {
            ForEach(workspace.openFiles) { file in
                EditorTab(
                    file: file,
                    isActive: file === workspace.activeFile,
                    select: { workspace.open(file) },
                    close: { workspace.close(file) }
                )
            }
            Spacer(minLength: 0)
        }
        .frame(height: 34)
        .background(Color.idePanel)
    }
}

@View
struct EditorTab {
    let file: ProjectFile
    let isActive: Bool
    let select: () -> Void
    let close: () -> Void

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 8) {
            Text(file.name)
                .font(.system(size: 13))
                .foregroundColor(isActive ? Color.ideText : Color.ideDimText)
                .lineLimit(1)
                .frame(maxWidth: 180, alignment: .leading)
            // An unsaved file shows a dot where the close button is, until
            // the pointer is over the tab.
            ZStack {
                if file.isEdited, !isHovered {
                    Circle()
                        .fill(Color.ideEdited)
                        .frame(width: 8, height: 8)
                } else if isHovered || isActive {
                    Text("×")
                        .font(.system(size: 15))
                        .foregroundColor(.ideDimText)
                        .onTapGesture { close() }
                }
            }
            .frame(width: 16, height: 16)
        }
        .padding(horizontal: 12)
        .frame(maxHeight: .infinity)
        .background(isActive ? Color.ideEditor : isHovered ? Color.ideHover : Color.clear)
        .onHover { isHovered = $0 }
        .onTapGesture { select() }
    }
}

// MARK: - Problems

/// What the checker found in the file showing. A row goes to its place.
@View
struct ProblemsStrip {
    let workspace: Workspace

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Rectangle()
                .fill(Color.ideLine)
                .frame(height: 1)
            ScrollView(.vertical) {
                VStack(alignment: .leading, spacing: 0) {
                    if let file = workspace.activeFile {
                        // By place: no two problems the checker finds are
                        // the same thing at the same place.
                        ForEach(file.problems, id: \.self) { problem in
                            ProblemRow(problem: problem) { workspace.goTo(problem) }
                        }
                        if file.problems.isEmpty {
                            Text("No problems in \(file.name).")
                                .font(.system(size: 12))
                                .foregroundColor(.ideDimText)
                                .padding(horizontal: 14, vertical: 8)
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(maxHeight: .infinity)
        }
        .background(Color.idePanel)
    }
}

@View
struct ProblemRow {
    let problem: ZedDiagnostic
    let open: () -> Void

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 10) {
            Circle()
                .fill(color)
                .frame(width: 8, height: 8)
            // The place is a column of its own, so the messages line up.
            Text("\(problem.range.start.line):\(problem.range.start.column)")
                .font(.system(size: 12))
                .foregroundColor(.ideDimText)
                .frame(width: 56, alignment: .leading)
            Text(problem.message)
                .font(.system(size: 12))
                .foregroundColor(.ideText)
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(horizontal: 14, vertical: 4)
        .background(isHovered ? Color.ideHover : Color.clear)
        .onHover { isHovered = $0 }
        .onTapGesture { open() }
    }

    private var color: Color {
        switch problem.severity {
        case .error: .ideError
        case .warning: .ideWarning
        case .information: .ideInformation
        case .hint: .ideHint
        }
    }
}

// MARK: - Status bar

@View
struct StatusBar {
    let workspace: Workspace

    var body: some View {
        HStack(spacing: 14) {
            Text(stateText)
                .lineLimit(1)
                .frame(width: 130, alignment: .leading)
            Text(workspace.message ?? "")
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let file = workspace.activeFile {
                // Fixed widths: these change with every key, and nothing
                // beside them should move when they do.
                Text("Ln \(file.document.cursor.line), Col \(file.document.cursor.column)")
                    .frame(width: 120, alignment: .trailing)
                Text(file.document.language ?? "Plain Text")
                    .lineLimit(1)
                    .frame(width: 90, alignment: .trailing)
                BarButton(title: problemsTitle(file.problems.count)) {
                    workspace.showsProblems.toggle()
                }
                .frame(width: 96, alignment: .trailing)
            }
        }
        .font(.system(size: 12))
        .foregroundColor(.ideText)
        .padding(horizontal: 10)
        .frame(height: 26)
        .background(Color.ideBar)
    }

    private var stateText: String {
        switch ZedRuntime.state {
        case .failed: "Editor unavailable"
        case .notStarted, .running: workspace.files.contains { $0.isEdited } ? "Unsaved changes" : "Saved"
        }
    }

    private func problemsTitle(_ count: Int) -> String {
        count == 1 ? "1 problem" : "\(count) problems"
    }
}

/// A plain text button for the bars: lit while the pointer is over it.
@View
struct BarButton {
    let title: String
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Text(title)
            .font(.system(size: 12))
            .foregroundColor(.ideText)
            .lineLimit(1)
            .padding(horizontal: 6, vertical: 2)
            .background(
                RoundedRectangle(cornerRadius: 4)
                    .fill(isHovered ? Color(white: 1, opacity: 0.15) : Color.clear)
            )
            .onHover { isHovered = $0 }
            .onTapGesture { action() }
    }
}
