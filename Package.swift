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

let package = Package(
    name: "NucleantZed",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .library(name: "NucleantZed", targets: ["NucleantZed"]),
        .library(name: "ZedApi", targets: ["ZedApi"]),
    ],
    dependencies: getDependencies(),
    targets: [
        // The Rust side (Rust/): GPUI and Zed's editor as a static library,
        // with its C API (nzed.h) as the module NucleantZedCore. Built by
        // scripts/build_zed.py.
        .binaryTarget(
            name: "NucleantZedCore",
            path: "Dependencies/NucleantZedCore.xcframework"
        ),
        // The types an app's language code speaks: positions, completions,
        // diagnostics. No NucleantUI in it.
        .target(
            name: "ZedApi"
        ),
        .target(
            name: "NucleantZed",
            dependencies: [
                "NucleantZedCore",
                "ZedApi",
                .product(name: "NucleantUI", package: "NucleantUI"),
            ],
            // What the static library needs of the system.
            linkerSettings: [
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
        ),
        .testTarget(
            name: "NucleantZedTests",
            dependencies: [
                "NucleantZed",
                "NucleantZedCore",
                "ZedApi",
                .product(name: "NucleantUI", package: "NucleantUI"),
            ]
        ),
    ]
)
