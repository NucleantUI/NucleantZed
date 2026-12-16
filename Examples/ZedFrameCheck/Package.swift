// swift-tools-version: 6.3
// The swift-tools-version declares the minimum version of Swift required to build this package.

import Foundation
import PackageDescription

/// As in NucleantZed's own manifest: the sibling checkout of NucleantUI under
/// `NUCLEANT_LOCAL_DEV=1`, its releases on GitHub otherwise.
let devMode: Bool = ["1", "true", "yes"].contains(
    (ProcessInfo.processInfo.environment["NUCLEANT_LOCAL_DEV"] ?? "").lowercased()
)

let nucleantUI: Package.Dependency = devMode
    ? .package(path: "../../../NucleantUI")
    : .package(url: "https://github.com/NucleantUI/NucleantUI.git", .upToNextMinor(from: "0.3.10"))

let package = Package(
    name: "ZedFrameCheck",
    platforms: [
        .macOS(.v14)
    ],
    dependencies: [
        .package(name: "NucleantZed", path: "../.."),
        nucleantUI,
    ],
    targets: [
        .executableTarget(
            name: "ZedFrameCheck",
            dependencies: [
                .product(name: "NucleantZed", package: "NucleantZed"),
                .product(name: "NucleantUI", package: "NucleantUI"),
            ]
        ),
    ]
)
