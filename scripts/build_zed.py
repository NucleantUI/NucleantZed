# /// script
# requires-python = ">=3.13"
# ///
"""Builds the Rust side into Dependencies/NucleantZedCore.xcframework.

The xcframework holds the static library, its header (Rust/include/nzed.h)
and a module map naming the module NucleantZedCore: what Package.swift's
binary target takes.

    uv run scripts/build_zed.py            a release build, for this machine
    uv run scripts/build_zed.py --debug    a debug build: quicker to make, slow to run

A release for both of a Mac's architectures is built in two steps, so each
architecture can be built on a machine of its own
(.github/workflows/build-deps.yml):

    uv run scripts/build_zed.py --target aarch64-apple-darwin --library arm64.a
                                           the static library alone, for one
                                           target, copied to arm64.a without
                                           its debugging symbols
    uv run scripts/build_zed.py --package arm64.a x86_64.a
                                           the xcframework from libraries
                                           built so: joined into one that has
                                           every architecture
"""

import argparse
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUST = ROOT / "Rust"
ZED = ROOT / "Dependencies" / "zed"
XCFRAMEWORK = ROOT / "Dependencies" / "NucleantZedCore.xcframework"
LIBRARY = "libnucleant_zed.a"

MODULE_MAP = """module NucleantZedCore {
    header "nzed.h"
    export *
}
"""


def build(debug: bool, target: str | None) -> Path | None:
    """Builds the static library with cargo, and says where cargo left it."""
    if not (ZED / "Cargo.toml").exists():
        print(
            "There is no Zed in Dependencies/zed: run `uv run scripts/fetch_zed.py` first.",
            file=sys.stderr,
        )
        return None

    # The versions Zed's own release was built with. Cargo drops what is not used here.
    lock = RUST / "Cargo.lock"
    if not lock.exists():
        shutil.copyfile(ZED / "Cargo.lock", lock)

    command = ["cargo", "build", "--lib"]
    if not debug:
        command.append("--release")
    if target:
        command += ["--target", target]
    subprocess.run(command, cwd=RUST, check=True)

    output = RUST / "target"
    if target:
        output /= target
    library = output / ("debug" if debug else "release") / LIBRARY
    if not library.exists():
        print(f"cargo did not leave {library}", file=sys.stderr)
        return None
    return library


def package(libraries: list[Path]) -> None:
    """Makes the xcframework from one library for each architecture."""
    if XCFRAMEWORK.exists():
        shutil.rmtree(XCFRAMEWORK)
    XCFRAMEWORK.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        # One library with every architecture: an xcframework holds one
        # library for each platform, not for each architecture of one.
        joined = Path(work) / LIBRARY
        if len(libraries) == 1:
            shutil.copyfile(libraries[0], joined)
        else:
            subprocess.run(
                ["lipo", "-create", *map(str, libraries), "-output", str(joined)],
                check=True,
            )
        headers = Path(work) / "headers"
        headers.mkdir()
        shutil.copyfile(RUST / "include" / "nzed.h", headers / "nzed.h")
        (headers / "module.modulemap").write_text(MODULE_MAP)
        subprocess.run(
            [
                "xcodebuild",
                "-create-xcframework",
                "-library",
                str(joined),
                "-headers",
                str(headers),
                "-output",
                str(XCFRAMEWORK),
            ],
            check=True,
        )


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--debug", action="store_true", help="a debug build")
    parser.add_argument("--target", help="the Rust target to build for, in place of this machine's")
    parser.add_argument(
        "--library",
        type=Path,
        help="copy the static library here, and make no xcframework",
    )
    parser.add_argument(
        "--package",
        type=Path,
        nargs="+",
        metavar="LIBRARY",
        help="make the xcframework from these libraries, and build nothing",
    )
    arguments = parser.parse_args()

    if arguments.package:
        missing = [str(path) for path in arguments.package if not path.exists()]
        if missing:
            print(f"no such library: {', '.join(missing)}", file=sys.stderr)
            return 1
        package(arguments.package)
        print(f"{XCFRAMEWORK.relative_to(ROOT)}: from {len(arguments.package)} libraries")
        return 0

    library = build(arguments.debug, arguments.target)
    if library is None:
        return 1
    profile = "debug" if arguments.debug else "release"

    if arguments.library:
        arguments.library.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(library, arguments.library)
        if not arguments.debug:
            # What is shipped carries no debugging symbols: they are most of
            # its size, and every app that links it downloads it.
            subprocess.run(["strip", "-S", str(arguments.library)], check=True)
        print(f"{arguments.library}: a {profile} build for {arguments.target or 'this machine'}")
        return 0

    package([library])
    print(f"{XCFRAMEWORK.relative_to(ROOT)}: a {profile} build")
    return 0


if __name__ == "__main__":
    sys.exit(main())
