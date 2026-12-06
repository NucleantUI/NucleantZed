//
//  ZedRuntime.swift
//  NucleantZed
//
//  GPUI, the framework Zed's editor is drawn with, running inside the app:
//  one for the process, started by the first editor. What it asks of the
//  system (the pointer's cursor, the clipboard, opening a link) is answered
//  per platform, in ZedRuntime+<Platform>.swift.
//

import NucleantZedCore

/// GPUI's life in this process.
///
/// Nothing needs to call this: an editor starts the runtime when it is made.
/// `start()` is here for an app that would rather pay for it at launch than
/// when its first editor appears.
@MainActor
public final class ZedRuntime {

    public enum State: Sendable, Equatable {
        case notStarted
        case running
        /// It could not be started, and why.
        case failed(String)
    }

    public private(set) static var state: State = .notStarted

    /// Starts GPUI if it is not running, and says whether it is. Once
    /// started it runs until the app ends.
    @discardableResult
    public static func start() -> Bool {
        switch state {
        case .running:
            return true
        case .failed:
            return false
        case .notStarted:
            var callbacks = systemCallbacks
            if nzed_runtime_start(&callbacks) != 0 {
                state = .running
                return true
            }
            state = .failed("GPUI could not be started")
            return false
        }
    }

    /// The version of Zed the editor comes from, such as "1.30.2".
    public static var zedVersion: String {
        String(cString: nzed_zed_version())
    }

    private init() {}
}
