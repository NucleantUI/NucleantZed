# /// script
# requires-python = ">=3.13"
# ///
"""Fetches the pinned Zed into Dependencies/zed.

A shallow checkout of one tag, checked against the commit that tag is known
to be. The Rust side (Rust/Cargo.toml) depends on Zed's crates by path into
it. To move to another Zed: change TAG and COMMIT here, and bring the patches
in Rust/Cargo.toml in line with that release's own.

    uv run scripts/fetch_zed.py
    uv run scripts/fetch_zed.py --pin      prints the tag and its commit, and fetches nothing
"""

import shutil
import subprocess
import sys
from pathlib import Path

REPOSITORY = "https://github.com/zed-industries/zed.git"
TAG = "v1.30.2"
COMMIT = "610ea4b8de1c6e887f03563f067278002f41256e"

ROOT = Path(__file__).resolve().parent.parent
CHECKOUT = ROOT / "Dependencies" / "zed"


def git(*arguments: str, cwd: Path | None = None) -> str:
    result = subprocess.run(
        ["git", *arguments], cwd=cwd, check=True, capture_output=True, text=True
    )
    return result.stdout.strip()


def checked_out_commit() -> str | None:
    if not (CHECKOUT / ".git").exists():
        return None
    try:
        return git("rev-parse", "HEAD", cwd=CHECKOUT)
    except subprocess.CalledProcessError:
        return None


def main() -> int:
    # What a release says its library was built from.
    if sys.argv[1:] == ["--pin"]:
        print(f"{TAG} {COMMIT}")
        return 0

    if checked_out_commit() == COMMIT:
        print(f"Zed {TAG} is already in {CHECKOUT.relative_to(ROOT)}")
        return 0

    if CHECKOUT.exists():
        print(f"{CHECKOUT.relative_to(ROOT)} holds another Zed: replacing it")
        shutil.rmtree(CHECKOUT)
    CHECKOUT.parent.mkdir(parents=True, exist_ok=True)

    print(f"Fetching Zed {TAG}")
    subprocess.run(
        [
            "git",
            "-c",
            "advice.detachedHead=false",
            "clone",
            "--depth",
            "1",
            "--branch",
            TAG,
            REPOSITORY,
            str(CHECKOUT),
        ],
        check=True,
    )

    found = checked_out_commit()
    if found != COMMIT:
        print(
            f"The tag {TAG} is at {found}, and {COMMIT} was expected: not used.",
            file=sys.stderr,
        )
        shutil.rmtree(CHECKOUT)
        return 1

    print(f"Zed {TAG} is in {CHECKOUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
