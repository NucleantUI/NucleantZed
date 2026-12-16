# /// script
# requires-python = ">=3.13"
# ///
"""Builds a package that takes NucleantZedCore.xcframework with Xcode for
macOS, next to another library xcframework.

    uv run scripts/check_xcode_build.py            Dependencies/NucleantZedCore.xcframework,
                                                   as scripts/build_zed.py left it
    uv run scripts/check_xcode_build.py dist/NucleantZedCore.xcframework.zip
                                                   an archive of it

Xcode copies every library xcframework's Headers/ into the one
$(BUILT_PRODUCTS_DIR)/include/, so two that both have a module.modulemap at
the root of Headers/ fail the build before anything compiles ("Multiple
commands produce '…/include/module.modulemap'"). NucleantVulkan's
wgpu_native.xcframework has one there, and every app with a ZedEditorView
links it next to NucleantZedCore. The other xcframework here, COther, is
shaped like wgpu_native's. `swift build` copies no headers, so only an Xcode
build shows the collision.

The package made here is a library that imports both modules and calls into
each: the build has to place both xcframeworks' headers, and clang has to
find NucleantZedCore's module map where the xcframework keeps it. Nothing is
linked, so the check needs none of what the Rust library links.

It is made in scripts/.work/xcode-check, with its own derived data.
"""

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
XCFRAMEWORK = ROOT / "Dependencies" / "NucleantZedCore.xcframework"
WORK = Path(__file__).resolve().parent / ".work" / "xcode-check"

OTHER_HEADER = "int other_answer(void);\n"
OTHER_SOURCE = "int other_answer(void) { return 42; }\n"
# At the root of Headers/, as in wgpu_native.xcframework.
OTHER_MODULE_MAP = """module COther {
    header "other.h"
    export *
}
"""

# Read by the SwiftPM inside the Xcode that builds it, which on a GitHub
# runner is older than the Swift the package itself is built with: the tools
# version is one every such Xcode reads.
CONSUMER_MANIFEST = """// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Consumer",
    platforms: [.macOS(.v14)],
    products: [
        .library(name: "Consumer", targets: ["Consumer"]),
    ],
    targets: [
        .binaryTarget(name: "COther", path: "COther.xcframework"),
        .binaryTarget(name: "NucleantZedCore", path: "NucleantZedCore.xcframework"),
        .target(name: "Consumer", dependencies: ["COther", "NucleantZedCore"]),
    ]
)
"""

CONSUMER_SOURCE = """import COther
import NucleantZedCore

public func zedVersion() -> String {
    String(cString: nzed_zed_version())
}

public func otherAnswer() -> Int32 {
    other_answer()
}
"""


def run(command: list[str], cwd: Path | None = None) -> None:
    print("$ " + " ".join(command), flush=True)
    if subprocess.run(command, cwd=cwd).returncode != 0:
        sys.exit(f"error: {command[0]} failed")


def make_other(consumer: Path) -> None:
    """COther.xcframework: a static library, its module map at the root of Headers/."""
    source = WORK / "other"
    include = source / "include"
    include.mkdir(parents=True)
    (include / "other.h").write_text(OTHER_HEADER)
    (include / "module.modulemap").write_text(OTHER_MODULE_MAP)
    (source / "other.c").write_text(OTHER_SOURCE)
    run(
        [
            "xcrun",
            "clang",
            "-c",
            "-arch",
            "arm64",
            "-arch",
            "x86_64",
            "-mmacosx-version-min=14.0",
            str(source / "other.c"),
            "-o",
            str(source / "other.o"),
        ]
    )
    run(["libtool", "-static", "-o", str(source / "libCOther.a"), str(source / "other.o")])
    run(
        [
            "xcodebuild",
            "-create-xcframework",
            "-library",
            str(source / "libCOther.a"),
            "-headers",
            str(include),
            "-output",
            str(consumer / "COther.xcframework"),
        ]
    )


def take_zed_core(xcframework: Path, consumer: Path) -> None:
    """NucleantZedCore.xcframework into the package: a binary target's path
    is inside its package."""
    if xcframework.suffix == ".zip":
        run(["ditto", "-x", "-k", str(xcframework), str(consumer)])
    else:
        run(["ditto", str(xcframework), str(consumer / XCFRAMEWORK.name)])
    if not (consumer / XCFRAMEWORK.name / "Info.plist").exists():
        sys.exit(f"error: {xcframework} holds no {XCFRAMEWORK.name}")


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument(
        "xcframework",
        type=Path,
        nargs="?",
        default=XCFRAMEWORK,
        help="NucleantZedCore.xcframework, or a zip of it",
    )
    arguments = parser.parse_args()

    if sys.platform != "darwin":
        sys.exit("error: an Xcode build needs macOS")
    for tool in ("xcrun", "libtool", "xcodebuild", "ditto"):
        if shutil.which(tool) is None:
            sys.exit(f"error: {tool} not found on PATH")
    xcframework: Path = arguments.xcframework.resolve()
    if not xcframework.exists():
        sys.exit(f"error: no {arguments.xcframework}: run scripts/build_zed.py first")

    if WORK.exists():
        shutil.rmtree(WORK)
    consumer = WORK / "Consumer"
    (consumer / "Sources" / "Consumer").mkdir(parents=True)
    (consumer / "Package.swift").write_text(CONSUMER_MANIFEST)
    (consumer / "Sources" / "Consumer" / "Consumer.swift").write_text(CONSUMER_SOURCE)
    make_other(consumer)
    take_zed_core(xcframework, consumer)

    run(
        [
            "xcodebuild",
            "build",
            "-scheme",
            "Consumer",
            "-destination",
            "platform=macOS",
            "-derivedDataPath",
            str(WORK / "DerivedData"),
        ],
        cwd=consumer,
    )
    print("the Xcode build takes NucleantZedCore next to COther")
    return 0


if __name__ == "__main__":
    sys.exit(main())
