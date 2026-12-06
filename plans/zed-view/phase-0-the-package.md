# Phase 0: the package, the Rust side, the pinned Zed

Where things live, which Zed is used, how the Rust library is built and how
Swift links it. Done when a Swift test calls a function in the Rust library
and gets Zed's version back.

## 0.1 The layout

**Today.** The repo holds a licence, an ignore file and the brief.

**What to build.**

```
NucleantZed/
  Package.swift
  Rust/                     the Rust side: one crate, `nucleant_zed`
    Cargo.toml
    .cargo/config.toml
    include/nzed.h          the C API, written by hand
    src/
  Sources/
    ZedApi/                 the language API's types (phase 6): no NucleantUI
    NucleantZed/            the Swift API: runtime, model, view
  Tests/NucleantZedTests/
  Examples/ZedIDE/          the demo (phase 7), a package of its own
  scripts/
    fetch_zed.py            the pinned Zed checkout -> Dependencies/zed
    build_zed.py            cargo -> Dependencies/NucleantZedCore.xcframework
  Dependencies/             not in git: the checkout and the built library
  plans/zed-view/           this
```

Swift tools 6.3, macOS 14, as NucleantCEF. NucleantUI by release, or the
sibling checkout under `NUCLEANT_LOCAL_DEV=1`: the same lines NucleantCEF's
manifest has.

## 0.2 Which Zed, and how it gets here

**The decision.** Zed `v1.30.2`, the stable release of 2026-11-25, commit
`610ea4b8de1c6e887f03563f067278002f41256e`. Not the newest (`v1.31.0`, a
week later): see 0.3.

`scripts/fetch_zed.py` makes `Dependencies/zed`: a shallow clone of that
tag (about 126 MB), checked against the commit. The Rust crate depends on Zed's
crates by path into it.

**Why not a git dependency in `Cargo.toml`.** Cargo would clone Zed's whole
history to build one tag of it, and again on every machine. A shallow
checkout by a script is what NucleantCEF does with its distribution, and it
is one folder to look into when something in GPUI needs reading.

**Two things a path dependency does not bring with it**, both found in
Zed's workspace manifest and repeated in ours:

- **Its patches.** `[patch.crates-io]` applies only from the workspace
  being built. Zed patches `async-task`, `tree-sitter-language`, `notify`
  and others to its own forks; ours lists the same.
- **Its flags.** `.cargo/config.toml`: `--cfg tokio_unstable`, v0 symbol
  mangling, and `MACOSX_DEPLOYMENT_TARGET=12.0`.

**The lock file.** `Rust/Cargo.lock` is not in git. The build script seeds
it from `Dependencies/zed/Cargo.lock` when it is missing, so the versions
are the ones Zed's release was built with; cargo drops what is not used.

## 0.3 The Rust toolchain

**Today.** This machine has Rust `1.99.1` (Homebrew, first on the path),
and `1.95.0` and `1.93` through rustup. Each Zed release pins the Rust it
is built with (`rust-toolchain.toml`):

| Zed | Pins Rust | Builds with 1.99.1 |
|---|---|---|
| `v1.31.0` | 1.100.0 | No: `gpui_macros` calls `str::trim_prefix`, which 1.99 does not have. Tried. |
| `v1.30.2` | 1.98.1 | Yes. Tried. |

Nothing is installed for this. Installing a toolchain on this machine is
the user's call, so the pin is the newest Zed the installed Rust builds.

**To move to a newer Zed later:** install the Rust it pins, change the tag
and the commit in `scripts/fetch_zed.py`, and bring the patches in
`Rust/Cargo.toml` in line with that release's (0.2). Between `v1.30.2` and
`v1.31.0` one patch's revision changed.

## 0.4 The library, and how Swift links it

**What to build.** `scripts/build_zed.py`:

1. checks `Dependencies/zed` is there (and says to run the fetch if not);
2. seeds the lock file;
3. runs `cargo build --release` in `Rust/` (`--debug` for a debug build);
4. writes `Dependencies/NucleantZedCore.xcframework`: the static library
   `libnucleant_zed.a`, `nzed.h`, and a module map naming the module
   `NucleantZedCore`.

`Package.swift` takes that as a binary target by path, and `NucleantZed`
depends on it. The system frameworks GPUI needs (Metal, QuartzCore,
CoreText, AppKit, IOSurface, Security and the rest) are linker settings of
the `NucleantZed` target.

**Why a binary target and not linker flags.** A package used by version
may not carry unsafe flags, and a library path is one. A binary target is
also what a release would publish: the same manifest line with a URL in
place of the path.

**A static library, to start with.** No install name, nothing to copy
beside the executable. It will be big (every Rust dependency is in it), and
every executable that links it pays for that at link time. If linking the
tests and the demo turns out slow enough to matter, the same crate builds
as a dynamic library by changing one line; note what was measured in
progress.md before switching.

**A release build by default.** GPUI in a debug build is usable but slow,
and this is something that gets looked at. Zed's own release profile
(`lto = "thin"`, one codegen unit) is for shipping; ours keeps 16 codegen
units and no LTO, so a build is minutes and not an hour.

## 0.5 The licence

**Today.** The repo's `LICENSE` is MIT.

**What is true whatever is decided.** Zed's `editor` and everything it
needs above GPUI is GPL-3.0-or-later. `libnucleant_zed.a` contains them.
The source in this repo can be under any licence; the built library, and an
app linked with it, are under the GPL's terms.

**What to do.** Leave `LICENSE` as it is. Mark the Rust crate
`GPL-3.0-or-later` in its manifest, since it cannot be anything else, and
say in the README, near the top, what linking it means for an app.

## 0.6 Done when

- `uv run scripts/fetch_zed.py` and `uv run scripts/build_zed.py` leave an
  xcframework in `Dependencies/`.
- `swift build` builds `NucleantZed` against it.
- `swift test` runs a test that calls `nzed_zed_version()` and gets
  `"1.30.2"`.
