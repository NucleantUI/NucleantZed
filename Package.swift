// swift-tools-version: 6.3
// The swift-tools-version declares the minimum version of Swift required to build this package.

import Foundation
import PackageDescription

/// Build against the sibling checkout (`../NucleantUI`) or against its
/// releases on GitHub.
///
/// GitHub unless `NUCLEANT_LOCAL_DEV=1` is in the environment: the sibling
/// checkout is used only when that turns it on, never just because it is
/// there.
let devMode: Bool = ["1", "true", "yes"].contains(
    (ProcessInfo.processInfo.environment["NUCLEANT_LOCAL_DEV"] ?? "").lowercased()
)

func getDependencies() -> [Package.Dependency] {
    if devMode {
        return [.package(path: "../NucleantUI")]
    }
    // By version, up to its next minor: its new 0.3.x releases are picked up
    // as they come; its 0.4.0 only once this line is moved to it.
    return [
        .package(url: "https://github.com/NucleantUI/NucleantUI.git", .upToNextMinor(from: "0.3.10")),
    ]
}

/// The platform being built for.
///
/// Package.swift is compiled by the *host* toolchain even when
/// cross-compiling, so `#if os(...)` only ever describes the host. Android
/// and WebAssembly are always cross-compiles, so each is an explicit opt-in
/// from the environment, the same one every Nucleant package reads. Linux
/// and Windows build natively: there the host is the target.
func getPlatformTarget() -> PackageDescription.Platform {
    let environment = ProcessInfo.processInfo.environment
    if environment["SWIFT_ANDROID_HOME"] != nil || environment["ANDROID_BUILD"] != nil {
        return .android
    }
    if environment["WASM_BUILD"] == "1" {
        return .wasi
    }
#if os(Linux)
    return .linux
#elseif os(Windows)
    return .windows
#else
    return .macOS
#endif
}

let platformTarget = getPlatformTarget()

/// The Rust side (Rust/): GPUI and Zed's editor as one static library, with
/// its C API (nzed.h) as the module `NucleantZedCore`. One archive per
/// platform, by this file name on a GitHub release and in Dependencies/:
/// an xcframework on Apple's platforms, a static-library artifact bundle
/// (SE-0482) on the others.
///
/// `nil` where there is no Rust side to build: GPUI has no Android platform,
/// and its web one has not been tried here.
///
/// Only the macOS archive is built so far (scripts/build_zed.py). The others
/// are named here so that adding a platform is its Rust host and its Swift
/// files, not a new manifest.
func zedCoreArchive() -> String? {
    switch platformTarget {
    case .android, .wasi:
        return nil
    case .linux:
#if arch(arm64)
        return "NucleantZedCore-linux-aarch64.artifactbundle.zip"
#else
        return "NucleantZedCore-linux-x86_64.artifactbundle.zip"
#endif
    case .windows:
#if arch(arm64)
        return "NucleantZedCore-windows-arm64.artifactbundle.zip"
#else
        return "NucleantZedCore-windows-x86_64.artifactbundle.zip"
#endif
    default:
        return "NucleantZedCore.xcframework.zip"
    }
}

/// Each archive on the latest GitHub release, by file name: its URL and
/// checksum. Written here by .github/workflows/release.yml, which commits it
/// to master with the release, so master and the release's tag both build
/// from exactly the archives on that release. In this file, not one it
/// reads, because SwiftPM caches a manifest's evaluation by its text (and
/// environment), not by the files it looks at. Empty only before the first
/// release.
let releasedZedCore: [String: (url: String, checksum: String)] = [:]

/// With NUCLEANT_ZED_ARTIFACTS=1, the archive in Artifacts/: the one
/// .github/workflows/build-deps.yml has just made, put there to build and
/// test against. It comes before the release's, which it is about to
/// replace.
let localArtifacts = ProcessInfo.processInfo.environment["NUCLEANT_ZED_ARTIFACTS"] == "1"

/// The `NucleantZedCore` binary target: the archive from Artifacts/ (above),
/// else the one on the release, else (before the first release) the one the
/// build script made in Dependencies/. None where there is no Rust side.
func zedCoreTargets() -> [Target] {
    guard let archive = zedCoreArchive() else { return [] }
    if localArtifacts {
        return [.binaryTarget(name: "NucleantZedCore", path: "Artifacts/\(archive)")]
    }
    if let release = releasedZedCore[archive] {
        return [.binaryTarget(name: "NucleantZedCore", url: release.url, checksum: release.checksum)]
    }
    // The build script leaves the xcframework unpacked.
    let local = archive.hasSuffix(".xcframework.zip") ? String(archive.dropLast(4)) : archive
    return [.binaryTarget(name: "NucleantZedCore", path: "Dependencies/\(local)")]
}

/// `NucleantZedCore` as a dependency, where it is a target.
let zedCore: [Target.Dependency] = zedCoreArchive() == nil ? [] : ["NucleantZedCore"]

/// What the static library needs of the system it is linked on.
func zedCoreLinkerSettings() -> [LinkerSetting] {
    switch platformTarget {
    case .macOS:
        return [
            .linkedFramework("AppKit"),
            .linkedFramework("CoreFoundation"),
            .linkedFramework("CoreGraphics"),
            .linkedFramework("CoreText"),
            .linkedFramework("CoreVideo"),
            .linkedFramework("Foundation"),
            .linkedFramework("IOSurface"),
            .linkedFramework("Metal"),
            .linkedFramework("QuartzCore"),
            .linkedFramework("Security"),
            .linkedLibrary("iconv"),
            .linkedLibrary("objc"),
        ]
    default:
        // Each platform's list comes with its Rust host: what GPUI links
        // there is known once it is built there.
        return []
    }
}

let package = Package(
    name: "NucleantZed",
    // Apple's deployment targets. Linux and Windows have none to state.
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .library(name: "NucleantZed", targets: ["NucleantZed"]),
        .library(name: "ZedApi", targets: ["ZedApi"]),
    ],
    dependencies: getDependencies(),
    targets: zedCoreTargets() + [
        // The types an app's language code speaks: positions, completions,
        // diagnostics. No NucleantUI in it, and nothing of a platform.
        .target(
            name: "ZedApi"
        ),
        .target(
            name: "NucleantZed",
            dependencies: zedCore + [
                "ZedApi",
                .product(name: "NucleantUI", package: "NucleantUI"),
            ],
            linkerSettings: zedCoreLinkerSettings()
        ),
        .testTarget(
            name: "NucleantZedTests",
            dependencies: zedCore + [
                "NucleantZed",
                "ZedApi",
                .product(name: "NucleantUI", package: "NucleantUI"),
            ]
        ),
    ]
)
