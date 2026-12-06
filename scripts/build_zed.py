# /// script
# requires-python = ">=3.13"
# ///
"""Builds the Rust side into Dependencies/NucleantZedCore.xcframework.

The xcframework holds the static library, its header (Rust/include/nzed.h)
and a module map naming the module NucleantZedCore: what Package.swift's
binary target takes.

    uv run scripts/build_zed.py            a release build
    uv run scripts/build_zed.py --debug    a debug build: quicker to make, slow to run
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

MODULE_MAP = """module NucleantZedCore {
    header "nzed.h"
    export *
}
"""


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--debug", action="store_true", help="a debug build")
    arguments = parser.parse_args()

    if not (ZED / "Cargo.toml").exists():
        print(
            "There is no Zed in Dependencies/zed: run `uv run scripts/fetch_zed.py` first.",
            file=sys.stderr,
        )
        return 1

    # The versions Zed's own release was built with. Cargo drops what is not used here.
    lock = RUST / "Cargo.lock"
    if not lock.exists():
        shutil.copyfile(ZED / "Cargo.lock", lock)

    profile = "debug" if arguments.debug else "release"
    command = ["cargo", "build", "--lib"]
    if not arguments.debug:
        command.append("--release")
    subprocess.run(command, cwd=RUST, check=True)

    library = RUST / "target" / profile / "libnucleant_zed.a"
    if not library.exists():
        print(f"cargo did not leave {library}", file=sys.stderr)
        return 1

    if XCFRAMEWORK.exists():
        shutil.rmtree(XCFRAMEWORK)
    with tempfile.TemporaryDirectory() as headers:
        shutil.copyfile(RUST / "include" / "nzed.h", Path(headers) / "nzed.h")
        (Path(headers) / "module.modulemap").write_text(MODULE_MAP)
        subprocess.run(
            [
                "xcodebuild",
                "-create-xcframework",
                "-library",
                str(library),
                "-headers",
                headers,
                "-output",
                str(XCFRAMEWORK),
            ],
            check=True,
        )

    print(f"{XCFRAMEWORK.relative_to(ROOT)}: a {profile} build")
    return 0


if __name__ == "__main__":
    sys.exit(main())
