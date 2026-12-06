# /// script
# requires-python = ">=3.13"
# ///
"""Take a platform's archive from the last release when nothing it is made
from has changed since, instead of building it again.

A platform's archive is the Rust side (Rust/), built against the Zed that
scripts/fetch_zed.py pins, by scripts/build_zed.py, with the third-party
notices scripts/third_party_notices.py writes in it. So it only changes when
one of those changes. Each release records a fingerprint of them per
platform in its `deps.json` asset. The next build of a platform whose
fingerprint is unchanged downloads that release's archive instead, the very
same bytes, so its checksum in Package.swift stays the same too:

    fetch <platform> --output dist
                                the last release's archive for the platform,
                                into dist/, if its fingerprint is unchanged
                                and the release has it; writes
                                reused=true|false to $GITHUB_OUTPUT
    record <platform> --output dist
                                dist/fingerprint-<platform>.txt, uploaded with
                                the archive by the job that made (or reused)
                                it
    collect dist                print deps.json from those files, for the
                                release to publish
    fingerprint <platform>      print the platform's fingerprint

The fingerprint takes in the Rust build-deps.yml builds with (RUST_VERSION,
from its environment). It cannot see the rest of how the workflow calls the
scripts (their arguments, the runners). After changing that, bump
DEPS_REVISION there, or run with `rebuild`.
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Each platform build-deps.yml makes: what its archive is made from (files
# and folders of the repository), what is not (the host tests draw frames
# out of the library and are no part of it), and the archive (the name
# release.yml publishes).
PLATFORMS: dict[str, dict] = {
    "apple": {
        "sources": [
            "Rust",
            "scripts/fetch_zed.py",
            "scripts/build_zed.py",
            "scripts/third_party_notices.py",
        ],
        "excluded": ["Rust/tests/"],
        "archives": ["NucleantZedCore.xcframework.zip"],
    },
}

# What the build is made with, from the workflow's environment.
ENVIRONMENT = ["DEPS_REVISION", "RUST_VERSION"]


def log(message: str) -> None:
    print(f"[reuse] {message}", file=sys.stderr, flush=True)


def sources(platform: str) -> list[str]:
    """The tracked files the platform's archive is made from, in order."""
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--", *PLATFORMS[platform]["sources"]],
        cwd=ROOT,
        check=True,
        capture_output=True,
    ).stdout.decode()
    excluded = tuple(PLATFORMS[platform]["excluded"])
    return sorted(name for name in listed.split("\0") if name and not name.startswith(excluded))


def fingerprint(platform: str) -> str:
    digest = hashlib.sha256()
    for name in ENVIRONMENT:
        digest.update(f"{name}={os.environ.get(name, '')}\n".encode())
    files = sources(platform)
    if not files:
        sys.exit(f"error: nothing tracked under {', '.join(PLATFORMS[platform]['sources'])}")
    for name in files:
        # Line endings normalized: a Windows checkout has CRLF, and its
        # fingerprint has to match the one the release recorded elsewhere.
        content = (ROOT / name).read_bytes().replace(b"\r\n", b"\n")
        digest.update(f"{name}\n".encode())
        digest.update(hashlib.sha256(content).hexdigest().encode())
    return digest.hexdigest()


def _request(url: str, accept: str = "application/octet-stream") -> urllib.request.Request:
    request = urllib.request.Request(url, headers={"Accept": accept, "User-Agent": "NucleantZed-build-deps"})
    token = os.environ.get("GITHUB_TOKEN")
    if token and url.startswith("https://api.github.com/"):
        request.add_header("Authorization", f"Bearer {token}")
    return request


def latest_release(repository: str) -> dict | None:
    url = f"https://api.github.com/repos/{repository}/releases/latest"
    try:
        with urllib.request.urlopen(_request(url, "application/vnd.github+json"), timeout=60) as response:
            return json.load(response)
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def download(url: str) -> bytes:
    with urllib.request.urlopen(_request(url), timeout=600) as response:
        return response.read()


def fetch(platform: str, output: Path) -> bool:
    repository = os.environ.get("GITHUB_REPOSITORY")
    if not repository:
        log("GITHUB_REPOSITORY is not set: building it")
        return False
    release = latest_release(repository)
    if release is None:
        log("no release yet: building it")
        return False
    tag = release["tag_name"]
    assets = {asset["name"]: asset["browser_download_url"] for asset in release.get("assets", [])}
    if "deps.json" not in assets:
        log(f"{tag} has no deps.json: building it")
        return False
    recorded = json.loads(download(assets["deps.json"])).get(platform)
    current = fingerprint(platform)
    if recorded != current:
        log(f"{platform} changed since {tag} ({recorded} → {current}): building it")
        return False
    missing = [name for name in PLATFORMS[platform]["archives"] if name not in assets]
    if missing:
        log(f"{tag} lacks {', '.join(missing)}: building it")
        return False

    # All of them or none: a platform half reused would be made over.
    archives = {}
    for name in PLATFORMS[platform]["archives"]:
        archives[name] = download(assets[name])
        log(f"{name} from {tag} ({len(archives[name]) // (1024 * 1024)} MB)")
    output.mkdir(parents=True, exist_ok=True)
    for name, data in archives.items():
        (output / name).write_bytes(data)
    log(f"{platform}: unchanged since {tag}, its archive reused")
    return True


def set_output(name: str, value: str) -> None:
    path = os.environ.get("GITHUB_OUTPUT")
    if path:
        with open(path, "a") as file:
            file.write(f"{name}={value}\n")
    print(f"{name}={value}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    fetch_parser = commands.add_parser("fetch")
    fetch_parser.add_argument("platform", choices=sorted(PLATFORMS))
    fetch_parser.add_argument("--output", type=Path, required=True)
    record_parser = commands.add_parser("record")
    record_parser.add_argument("platform", choices=sorted(PLATFORMS))
    record_parser.add_argument("--output", type=Path, required=True)
    commands.add_parser("collect").add_argument("directory", type=Path)
    commands.add_parser("fingerprint").add_argument("platform", choices=sorted(PLATFORMS))
    args = parser.parse_args()

    if args.command == "fetch":
        try:
            reused = fetch(args.platform, args.output)
        except Exception as error:  # a network hiccup costs a build, not the job
            log(f"could not check the last release ({error}): building it")
            reused = False
        set_output("reused", "true" if reused else "false")
    elif args.command == "record":
        args.output.mkdir(parents=True, exist_ok=True)
        (args.output / f"fingerprint-{args.platform}.txt").write_text(fingerprint(args.platform) + "\n")
    elif args.command == "collect":
        recorded = {
            path.stem.removeprefix("fingerprint-"): path.read_text().strip()
            for path in sorted(args.directory.glob("fingerprint-*.txt"))
        }
        missing = sorted(set(PLATFORMS) - set(recorded))
        if missing:
            sys.exit(f"error: no fingerprint for {', '.join(missing)}")
        print(json.dumps(recorded, indent=2))
    else:
        print(fingerprint(args.platform))
    return 0


if __name__ == "__main__":
    sys.exit(main())
