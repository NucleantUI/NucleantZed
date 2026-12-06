//
//  ZedEditorBase+MacOS.swift
//  NucleantZed
//
//  One GPUI window, and the glue between it and a `TextureView`:
//
//    * Frames. The window is on no screen. When it has something new to
//      show it says so (`frame_wanted`); at the next turn of the run loop it
//      is let draw (`nzed_window_frame`), and hands the frame over as an
//      IOSurface that is valid only until the callback returns. The frame is
//      copied into the view's texture right there, GPU to GPU
//      (`ViewTexture.write(ioSurface:)`, which returns once the copy has
//      finished).
//    * Size. The window is the texture's size, in points, at the texture's
//      scale.
//    * Life. The window is made with the base, so an editor can be filled
//      before any view shows it; it draws nothing until one does.
//
//  C callbacks reach this object through an unretained pointer: the window
//  never outlives it (`isolated deinit` destroys the window, which stops
//  every callback).
//

#if os(macOS)
import Foundation
import NucleantUI
import NucleantZedCore

@MainActor
public final class ZedEditorBase {

    public let options: ZedEditorOptions

    /// The window, or `nil` when the runtime could not be started.
    private var handle: OpaquePointer?

    /// Whether there is an editor behind this: false when GPUI could not be
    /// started (`ZedRuntime.state` says why).
    public var isOpen: Bool { handle != nil }

    public convenience init(options: ZedEditorOptions = ZedEditorOptions()) {
        self.init(options: options, content: .editor)
    }

    @_spi(Checks)
    public init(options: ZedEditorOptions = ZedEditorOptions(), content: ZedWindowContent) {
        self.options = options
        guard ZedRuntime.start() else { return }
        var callbacks = ZedEditorBase.callbacks
        callbacks.userdata = Unmanaged.passUnretained(self).toOpaque()
        handle = nzed_window_create(size.width, size.height, scale, content.rawValue, &callbacks)
        if let handle {
            // Nothing shows it yet.
            nzed_window_set_shown(handle, 0)
        } else {
            print("NucleantZed: making an editor's window failed")
        }
    }

    isolated deinit {
        if let handle { nzed_window_destroy(handle) }
    }

    // MARK: - The view's texture

    /// The texture frames are written into: `nil` while no view shows this
    /// editor.
    public private(set) var texture: ViewTexture<NucleantRenderNode>?

    /// The window's size in points and its scale: the view's, once a view
    /// shows it.
    private var size = Size(width: 800, height: 600)
    private var scale: Double = 1

    func textureDidChange(_ texture: ViewTexture<NucleantRenderNode>) {
        let shown = self.texture == nil
        self.texture = texture
        size = texture.size
        scale = texture.scale
        guard let handle else { return }
        nzed_window_set_size(handle, size.width, size.height, scale)
        if shown {
            // The new texture holds nothing yet: this asks for a frame
            // whether or not the editor changed.
            nzed_window_set_shown(handle, 1)
        }
    }

    func textureDidDisappear(_ texture: ViewTexture<NucleantRenderNode>) {
        guard self.texture === texture else { return }
        self.texture = nil
        if let handle { nzed_window_set_shown(handle, 0) }
    }

    // MARK: - Frames

    public private(set) var statistics = ZedFrameStatistics()

    /// A turn of the run loop that draws is already on its way.
    private var frameScheduled = false
    /// When the last frame was drawn, in `systemUptime`'s seconds.
    private var lastFrameTime: TimeInterval = 0

    /// The window has something new. Called from the middle of a GPUI
    /// update, so nothing is drawn here: a turn of the run loop is.
    fileprivate func frameWanted() {
        guard !frameScheduled else { return }
        frameScheduled = true
        // No sooner than the frame rate allows after the last one.
        let interval = 1 / Double(min(max(options.frameRate, 1), 120))
        let wait = lastFrameTime + interval - ProcessInfo.processInfo.systemUptime
        if wait > 0.0005 {
            DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in
                MainActor.assumeIsolated { self?.drawFrame() }
            }
        } else {
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated { self?.drawFrame() }
            }
        }
    }

    private func drawFrame() {
        frameScheduled = false
        guard let handle, texture != nil else { return }
        lastFrameTime = ProcessInfo.processInfo.systemUptime
        nzed_window_frame(handle)
    }

    /// A frame, from inside `nzed_window_frame`. The surface is the window's
    /// again once this returns.
    fileprivate func frame(surface: UnsafeMutableRawPointer) {
        guard let texture else { return }
        let start = ProcessInfo.processInfo.systemUptime
        guard texture.write(ioSurface: surface) else { return }
        let elapsed = ProcessInfo.processInfo.systemUptime - start
        statistics.frames += 1
        statistics.totalCopyTime += elapsed
        statistics.longestCopyTime = max(statistics.longestCopyTime, elapsed)
    }

    // MARK: - Input

    func handle(_ event: TextureInputEvent) {}

    // MARK: - C callbacks

    /// The callback table every window shares; each gets its own `userdata`.
    private static var callbacks: nzed_window_callbacks {
        var callbacks = nzed_window_callbacks()
        callbacks.frame_wanted = { userdata in
            let base = ZedEditorBase.from(userdata)
            MainActor.assumeIsolated { base.frameWanted() }
        }
        callbacks.frame = { userdata, surface, _, _ in
            guard let surface else { return }
            let base = ZedEditorBase.from(userdata)
            MainActor.assumeIsolated { base.frame(surface: surface) }
        }
        return callbacks
    }

    private nonisolated static func from(_ userdata: UnsafeMutableRawPointer?) -> ZedEditorBase {
        Unmanaged<ZedEditorBase>.fromOpaque(userdata!).takeUnretainedValue()
    }
}
#endif
