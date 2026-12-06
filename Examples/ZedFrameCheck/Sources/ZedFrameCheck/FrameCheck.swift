//
//  FrameCheck.swift
//  ZedFrameCheck
//
//  What is checked, in a real window: GPUI's frames, as they arrive in the
//  texture of the view that shows them.
//
//  1. A window of four known colours: the view's texture holds them, each in
//     its quarter. A frame the wrong way up, with its channels swapped, or
//     never copied does not.
//  2. A window that is a new colour all over each frame, sampled a hundred
//     times while it runs: every sample is one colour throughout (a frame
//     copied before GPUI finished drawing it is two), and the colour changes
//     between samples (a texture that stopped being written shows one).
//  3. The first view made wider: its texture follows, and still holds the
//     four colours.
//
//  Nothing is clicked or typed: the textures are read back and compared.
//

import Foundation
import Observation
import NucleantUI
@_spi(Checks) import NucleantZed

/// A window on one of the check patterns.
@MainActor
@Observable
final class Pattern: ZedEditorModel {
    @ObservationIgnored let base: ZedEditorBase

    init(_ content: ZedWindowContent) {
        base = ZedEditorBase(content: content)
    }

    /// The colour (0xRRGGBB) at each of `points`, given as fractions of the
    /// view's width and height: `nil` while the texture holds no frame.
    func colors(at points: [(x: Double, y: Double)]) -> [UInt32]? {
        guard let texture = base.texture, let image = texture.readPixels() else { return nil }
        return points.map { point in
            let column = min(Int(Double(texture.pixelWidth) * point.x), texture.pixelWidth - 1)
            let row = min(Int(Double(texture.pixelHeight) * point.y), texture.pixelHeight - 1)
            let offset = (row * image.width + column) * 4
            let (blue, green, red) = (image.bgra[offset], image.bgra[offset + 1], image.bgra[offset + 2])
            return UInt32(red) << 16 | UInt32(green) << 8 | UInt32(blue)
        }
    }
}

@MainActor
@Observable
final class FrameCheck {
    let quarters = Pattern(.quarters)
    let cycle = Pattern(.colorCycle)

    /// The first view's width, in points: changed by the third check.
    private(set) var quartersWidth: Double = 300
    /// What was found, a line a check.
    private(set) var report: [String] = []
    private var failed = false
    private var started = false

    private let quarterPoints: [(x: Double, y: Double)] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
    private let quarterColors: [UInt32] = [0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF]
    private let cyclePoints: [(x: Double, y: Double)] = [(0.01, 0.01), (0.99, 0.01), (0.5, 0.5), (0.01, 0.99), (0.99, 0.99)]
    private let cycleColors: [UInt32] = [0xFF0000, 0x00FF00, 0x0000FF]

    func run() async {
        guard !started else { return }
        started = true

        note("runtime", ZedRuntime.state == .running, "Zed \(ZedRuntime.zedVersion), \(ZedRuntime.state)")

        // 1. The four colours.
        let first = await waitFor { self.quarters.colors(at: self.quarterPoints) }
        note("four colours", first.map { matches($0, quarterColors) } ?? false,
             "found \(describe(first)), texture \(size(of: quarters))")

        // 2. Whole frames, and new ones.
        var mixed = 0
        var unknown = 0
        var seen: Set<UInt32> = []
        var changes = 0
        var previous: UInt32?
        var samples = 0
        for _ in 0..<100 {
            try? await Task.sleep(for: .milliseconds(7))
            guard let colors = cycle.colors(at: cyclePoints), let color = colors.first else { continue }
            samples += 1
            if !colors.allSatisfy({ close($0, color) }) { mixed += 1 }
            if let known = cycleColors.first(where: { close($0, color) }) {
                seen.insert(known)
                if let previous, previous != known { changes += 1 }
                previous = known
            } else {
                unknown += 1
            }
        }
        note("whole frames", samples == 100 && mixed == 0 && unknown == 0,
             "\(samples) samples, \(mixed) of two colours, \(unknown) of a colour that is not one of the three")
        note("new frames", seen.count == 3 && changes >= 10,
             "\(seen.count) of the 3 colours seen, \(changes) changes between samples")

        // 3. A new size.
        let framesBefore = quarters.base.statistics.frames
        quartersWidth = 420
        let scale = quarters.base.texture?.scale ?? 1
        let resized = await waitFor { () -> [UInt32]? in
            guard let texture = self.quarters.base.texture,
                  texture.pixelWidth == Int((420 * scale).rounded(.up)),
                  self.quarters.base.statistics.frames > framesBefore
            else { return nil }
            return self.quarters.colors(at: self.quarterPoints)
        }
        note("a new size", resized.map { matches($0, quarterColors) } ?? false,
             "found \(describe(resized)), texture \(size(of: quarters))")

        for (name, pattern) in [("four colours", quarters), ("colour cycle", cycle)] {
            let statistics = pattern.base.statistics
            say(String(
                format: "%@: %d frames, copy average %.3f ms, longest %.3f ms",
                name, statistics.frames, statistics.averageCopyTime * 1000, statistics.longestCopyTime * 1000
            ))
        }
        say(failed ? "FAILED" : "PASSED")
        // Long enough for the report to be seen in the window.
        try? await Task.sleep(for: .milliseconds(600))
        exit(failed ? 1 : 0)
    }

    private func note(_ name: String, _ passed: Bool, _ detail: String) {
        if !passed { failed = true }
        say("\(passed ? "ok" : "FAILED")  \(name): \(detail)")
    }

    /// A line of the report: into the window, and out at once, for whoever
    /// ran this from a shell.
    private func say(_ line: String) {
        report.append(line)
        print("CHECK: \(line)")
        fflush(stdout)
    }

    /// `value`, asked every 20 ms until it is there, for five seconds.
    private func waitFor<Value>(_ value: () -> Value?) async -> Value? {
        for _ in 0..<250 {
            if let value = value() { return value }
            try? await Task.sleep(for: .milliseconds(20))
        }
        return nil
    }

    private func close(_ first: UInt32, _ second: UInt32) -> Bool {
        [0, 8, 16].allSatisfy { shift in
            abs(Int((first >> shift) & 0xFF) - Int((second >> shift) & 0xFF)) <= 2
        }
    }

    private func matches(_ found: [UInt32], _ expected: [UInt32]) -> Bool {
        found.count == expected.count && zip(found, expected).allSatisfy { close($0, $1) }
    }

    private func describe(_ colors: [UInt32]?) -> String {
        guard let colors else { return "no frame" }
        return colors.map { String(format: "%06x", $0) }.joined(separator: " ")
    }

    private func size(of pattern: Pattern) -> String {
        guard let texture = pattern.base.texture else { return "none" }
        return "\(texture.pixelWidth)x\(texture.pixelHeight) at scale \(texture.scale)"
    }
}
