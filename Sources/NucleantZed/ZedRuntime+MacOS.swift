//
//  ZedRuntime+MacOS.swift
//  NucleantZed
//
//  What GPUI asks of macOS: the pointer's cursor, the clipboard, and opening
//  a link.
//

#if os(macOS)
import AppKit
import NucleantZedCore

extension ZedRuntime {

    /// Called by GPUI, some of them from the middle of an update: none may
    /// call back into the library.
    static var systemCallbacks: nzed_runtime_callbacks {
        var callbacks = nzed_runtime_callbacks()
        callbacks.set_cursor = { _, style in
            MainActor.assumeIsolated { ZedRuntime.cursor(for: style).set() }
        }
        callbacks.open_url = { _, url in
            guard let url, let url = URL(string: String(cString: url)) else { return }
            MainActor.assumeIsolated { _ = NSWorkspace.shared.open(url) }
        }
        callbacks.write_clipboard = { _, text in
            guard let text else { return }
            let string = String(cString: text)
            MainActor.assumeIsolated {
                let pasteboard = NSPasteboard.general
                pasteboard.clearContents()
                pasteboard.setString(string, forType: .string)
            }
        }
        callbacks.read_clipboard = { _ in
            let text = MainActor.assumeIsolated { NSPasteboard.general.string(forType: .string) }
            // The library frees it.
            return text.flatMap { strdup($0) }
        }
        return callbacks
    }

    private static func cursor(for style: Int32) -> NSCursor {
        switch Int(style) {
        case NZED_CURSOR_I_BEAM:            .iBeam
        case NZED_CURSOR_CROSSHAIR:         .crosshair
        case NZED_CURSOR_CLOSED_HAND:       .closedHand
        case NZED_CURSOR_OPEN_HAND:         .openHand
        case NZED_CURSOR_POINTING_HAND:     .pointingHand
        case NZED_CURSOR_RESIZE_LEFT:       .resizeLeft
        case NZED_CURSOR_RESIZE_RIGHT:      .resizeRight
        case NZED_CURSOR_RESIZE_LEFT_RIGHT: .resizeLeftRight
        case NZED_CURSOR_RESIZE_UP:         .resizeUp
        case NZED_CURSOR_RESIZE_DOWN:       .resizeDown
        case NZED_CURSOR_RESIZE_UP_DOWN:    .resizeUpDown
        case NZED_CURSOR_NOT_ALLOWED:       .operationNotAllowed
        default:                            .arrow
        }
    }
}
#endif
