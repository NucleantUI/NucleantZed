//
//  ZedEditorOptions.swift
//  NucleantZed
//
//  What an editor is made with, and what its frames have cost.
//

/// How an editor draws.
public struct ZedEditorOptions: Sendable {
    /// The most frames a second the editor draws, 1…120. It draws only when
    /// something changed: this caps what a scroll or an animation costs.
    public var frameRate: Int

    public init(frameRate: Int = 60) {
        self.frameRate = frameRate
    }
}

/// What an editor's frames have cost so far.
public struct ZedFrameStatistics: Sendable {
    /// Frames drawn by GPUI and copied, GPU to GPU, into the view's texture.
    public var frames = 0
    /// Time spent copying frames into the view's texture, waiting for the
    /// GPU included, in seconds: in total, and the longest single copy.
    public var totalCopyTime: Double = 0
    public var longestCopyTime: Double = 0

    public var averageCopyTime: Double {
        frames > 0 ? totalCopyTime / Double(frames) : 0
    }
}

/// What an editor's window shows. The editor, but for the checks of the path
/// its frames take.
@_spi(Checks)
public enum ZedWindowContent: Int32, Sendable {
    case editor = 0
    /// Four quarters: red and green over blue and white.
    case quarters = 1
    /// One colour all over, red, green, blue in turn, a new one each frame.
    case colorCycle = 2
}
