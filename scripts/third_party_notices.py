# /// script
# requires-python = ">=3.13"
# ///
"""Writes the third-party notices of the Rust side: the licence of every
crate the library is built from, and of the themes, icons and fonts of Zed
that are embedded in it.

    uv run scripts/third_party_notices.py                  into dist/THIRD-PARTY-NOTICES.md
    uv run scripts/third_party_notices.py --output FILE

The way Zed writes its own (script/generate-licenses in the pinned
checkout): cargo-about over the crates, with Zed's list of accepted licences,
its clarifications and its template, and Zed's theme and icon licences in
front. What differs:

  - Zed's own crates are listed, not left out as a workspace's own: they
    are third party here. So GPL-3.0-or-later is accepted too, which is
    what Zed's crates above GPUI are licensed under (GPL-3.0-only as well,
    for those that name no licence and have Zed's GPL text beside them);
  - only the crates of the targets the library is built for (TARGETS);
  - a crate that names no repository and is not from crates.io links to
    where it is from (its folder in the pinned Zed, a git repository), not
    to whatever has its name on crates.io;
  - the licences of the fonts, which are embedded with the rest of Zed's
    assets.

It fails when a crate has a licence that is not on the list, as Zed's does:
then the list, or a clarification, is what to look at.

Needs cargo-about, of the version Zed's script names; cargo fetches the
crates' sources to read their licence files.
"""

import argparse
import html
import json
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUST = ROOT / "Rust"
ZED = ROOT / "Dependencies" / "zed"
OUTPUT = ROOT / "dist" / "THIRD-PARTY-NOTICES.md"

# The crate built here: the library itself, not a third party's.
OWN_CRATE = "nucleant_zed"

# What the library is built for (.github/workflows/build-deps.yml): crates
# only other platforms use are in none of them.
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin"]

# Zed's crates above GPUI. Zed's own list has no need for these: there they
# are the workspace's own. Most name GPL-3.0-or-later. The few that name no
# licence have Zed's LICENSE-GPL beside them, and the text alone reads as
# GPL-3.0-only.
ACCEPTED_BESIDES_ZEDS = ["GPL-3.0-or-later", "GPL-3.0-only"]

RULE = "\n" + "*" * 80 + "\n\n"


def fail(message: str) -> int:
    print(message, file=sys.stderr)
    return 1


def toml(value: object) -> str:
    """A value as TOML writes it inline; the standard library only reads TOML."""
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, str):
        return json.dumps(value)
    if isinstance(value, list):
        return "[" + ", ".join(toml(item) for item in value) + "]"
    if isinstance(value, dict):
        return "{ " + ", ".join(f"{json.dumps(key)} = {toml(item)}" for key, item in value.items()) + " }"
    raise TypeError(f"no TOML for {value!r}")


def configuration() -> str:
    """Zed's cargo-about configuration, with what differs here."""
    settings = tomllib.loads((ZED / "script" / "licenses" / "zed-licenses.toml").read_text())
    settings["accepted"] = [*settings["accepted"], *ACCEPTED_BESIDES_ZEDS]
    settings["private"] = {"ignore": False}
    settings["targets"] = TARGETS
    return "".join(f"{json.dumps(key)} = {toml(value)}\n" for key, value in settings.items())


def cargo_about_version() -> str:
    """The version Zed's own script installs."""
    script = (ZED / "script" / "generate-licenses").read_text()
    found = re.search(r'^CARGO_ABOUT_VERSION="([^"]+)"$', script, re.MULTILINE)
    if not found:
        raise SystemExit("Zed's script/generate-licenses names no CARGO_ABOUT_VERSION")
    return found.group(1)


def origins(zed_commit: str) -> dict[str, str]:
    """Where each crate that is not from crates.io is from, by the name the
    template gives it ("editor 0.1.0"): its folder in the pinned Zed, or the
    git repository cargo took it from."""
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1"],
            cwd=RUST,
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    found = {}
    for package in metadata["packages"]:
        crate = f"{package['name']} {package['version']}"
        source = package["source"] or ""
        manifest = Path(package["manifest_path"])
        if not source and manifest.is_relative_to(ZED):
            folder = manifest.parent.relative_to(ZED).as_posix()
            found[crate] = f"https://github.com/zed-industries/zed/tree/{zed_commit}/{folder}"
        elif source.startswith("git+"):
            found[crate] = re.split(r"[?#]", source.removeprefix("git+"))[0].removesuffix(".git")
    return found


def without_own_crate(text: str) -> str | None:
    """The library's own crate is no third party's: out of the list of its
    licence, and out of that licence's count in the overview."""
    entry = re.compile(rf"^\* \[{re.escape(OWN_CRATE)} [^\]]*\]\([^)]*\)\n", re.MULTILINE)
    found = entry.findall(text)
    if len(found) != 1:
        print(f"expected {OWN_CRATE} once among the crates, not {len(found)} times", file=sys.stderr)
        return None
    before = text[: entry.search(text).start()]
    licence = re.findall(r"^#### (.+)$", before, re.MULTILINE)[-1]
    count = re.compile(rf"^\* {re.escape(licence)} \((\d+)\)$", re.MULTILINE)
    if len(count.findall(text)) != 1:
        print(f"expected {licence} once in the overview", file=sys.stderr)
        return None
    text = count.sub(lambda match: f"* {licence} ({int(match.group(1)) - 1})", text)
    return entry.sub("", text)


def crates(zed_commit: str) -> str | None:
    """The licences of the crates, from cargo-about."""
    # The versions Zed's own release was built with, as scripts/build_zed.py
    # has them.
    lock = RUST / "Cargo.lock"
    if not lock.exists():
        shutil.copyfile(ZED / "Cargo.lock", lock)

    with tempfile.TemporaryDirectory() as work:
        config = Path(work) / "about.toml"
        config.write_text(configuration())
        result = subprocess.run(
            [
                "cargo",
                "about",
                "generate",
                "--fail",
                "--config",
                str(config),
                str(ZED / "script" / "licenses" / "template.md.hbs"),
            ],
            cwd=RUST,
            stdout=subprocess.PIPE,
            text=True,
        )
    if result.returncode != 0:
        return None
    # The template's output is escaped for HTML; this is not HTML.
    text = without_own_crate(html.unescape(result.stdout))
    if text is None:
        return None
    # The template links a crate that names no repository to crates.io. What
    # has the name of one of Zed's own there is somebody else's crate.
    for crate, origin in origins(zed_commit).items():
        name = crate.split()[0]
        text = text.replace(
            f"* [{crate}]( https://crates.io/crates/{name} )",
            f"* [{crate}]( {origin} )",
        )
    return text


def fonts() -> str:
    """The licence of each font in Zed's assets, under the font's name."""
    sections = []
    for folder in sorted((ZED / "assets" / "fonts").iterdir()):
        if not folder.is_dir():
            continue
        licences = sorted(
            path
            for path in folder.iterdir()
            if path.name.lower().startswith(("license", "licence", "ofl"))
        )
        if not licences:
            raise SystemExit(f"{folder.relative_to(ROOT)} has fonts and no licence")
        faces = ", ".join(sorted(path.stem for path in folder.glob("*.ttf")))
        for licence in licences:
            sections.append(f"## {folder.name}\n\n{faces}\n\n{licence.read_text().strip()}\n")
    return RULE.join(sections)


def notices(zed_tag: str, zed_commit: str) -> str | None:
    code = crates(zed_commit)
    if code is None:
        return None
    themes = (ZED / "assets" / "themes" / "LICENSES").read_text().strip()
    icons = (ZED / "assets" / "icons" / "LICENSES").read_text().strip()
    return "\n".join(
        [
            "# Third-party notices",
            "",
            "NucleantZedCore is a static library built from "
            f"[Zed {zed_tag}](https://github.com/zed-industries/zed/tree/{zed_commit}): GPUI, "
            "the crates of Zed's editor, and the crates those are built from. "
            "Zed's themes, icons and fonts are embedded in it. "
            "These are their licences. An app that links the library ships all of it.",
            "",
            "# ###### THEME LICENSES ######",
            "",
            themes,
            "",
            "# ###### ICON LICENSES ######",
            "",
            icons,
            "",
            "# ###### FONT LICENSES ######",
            "",
            fonts(),
            "# ###### CODE LICENSES ######",
            "",
            code.strip(),
            "",
        ]
    )


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--output", type=Path, default=OUTPUT, help="the file to write")
    parser.add_argument(
        "--cargo-about-version",
        action="store_true",
        help="print the cargo-about version the pinned Zed's script names, and write nothing",
    )
    arguments = parser.parse_args()

    if not (ZED / "Cargo.toml").exists():
        return fail("There is no Zed in Dependencies/zed: run `uv run scripts/fetch_zed.py` first.")
    wanted = cargo_about_version()
    if arguments.cargo_about_version:
        print(wanted)
        return 0

    found = subprocess.run(["cargo", "about", "--version"], capture_output=True, text=True)
    if found.returncode != 0:
        return fail(f"cargo-about is not installed: `cargo install cargo-about@{wanted} --locked`")
    if found.stdout.split() != ["cargo-about", wanted]:
        return fail(f"cargo-about {wanted} is what Zed's licences are written with, not {found.stdout.strip()}")

    pin = subprocess.run(
        [sys.executable, str(ROOT / "scripts" / "fetch_zed.py"), "--pin"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.split()
    text = notices(*pin)
    if text is None:
        return fail("cargo-about did not write the crates' licences")

    arguments.output.parent.mkdir(parents=True, exist_ok=True)
    arguments.output.write_text(text)
    licences = len(re.findall(r"^#### ", text, re.MULTILINE))
    print(f"{arguments.output}: {licences} licence texts, {len(text) // 1024} KB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
