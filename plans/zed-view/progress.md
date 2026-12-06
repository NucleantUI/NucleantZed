# Zed view: progress

The handoff. Whoever works on the branch `zed-view` keeps this file true
after every step, and whoever picks the work up reads this and the branch,
nothing else. The plan is [README.md](README.md).

## Where it stands

2026-12-06: phase 1 is done. GPUI runs inside a host's run loop and its
frames come out as IOSurfaces. Phase 0 lacks its Swift package.

| Step | State | Notes |
|---|---|---|
| 0.1 The layout | started | `Rust/` and `scripts/` are there. No `Package.swift` yet. |
| 0.2 Which Zed | done | `v1.30.2` (`610ea4b`), by `scripts/fetch_zed.py`. |
| 0.3 The Rust toolchain | done | `v1.30.2` builds with Rust 1.99.1. See "What was found". |
| 0.4 The library, and how Swift links it | started | `scripts/build_zed.py` writes the xcframework. Nothing links it yet. |
| 0.5 The licence | started | The crate is marked. The README is not written. |
| 1 GPUI in a texture | done | `Rust/tests/host.rs`. All three unknowns of 1.3 came out as hoped. |
| 2 The view | not started | |
| 3 The editor | not started | |
| 4 Input | not started | |
| 5 The model | not started | |
| 6 The language API | not started | |
| 7 The demo | not started | |

## How to run it

```
uv run scripts/fetch_zed.py           # the pinned Zed -> Dependencies/zed
uv run scripts/build_zed.py --debug   # -> Dependencies/NucleantZedCore.xcframework
cd Rust
cargo test --lib                      # the unit tests
cargo test --test host                # the host: frames out of real windows
```

`cargo test --test host` owns the main thread (no test harness): it starts
the runtime, opens windows that are on no screen, turns the run loop by
hand and reads every frame's IOSurface.

## Decisions

Each as it is made: what was asked, what was chosen, when.

- **Which Zed (0.2, 0.3), 2026-12-06:** `v1.30.2`, not `v1.31.0`. The
  newest release needs Rust 1.100.0 and this machine has 1.99.1. Nothing
  was installed; the pin went back one release instead. Chosen by the
  session that wrote the plan.

The decisions listed in the README as the user's are taken as recommended
until the user says otherwise: the editor and not the whole app; a shallow
checkout by a script; JSON for what is a tree; positions counted as Monaco
counts them. The licence is not a choice, only something to know.

## What was found

- **Zed `v1.31.0` and Rust 1.99.1.** 538 crates in, `gpui_macros` fails:
  `str::trim_prefix` is unstable before 1.100
  (`derive_inspector_reflection.rs:169`). It is the first of Zed's own
  crates to compile, so there may be more behind it.
- **Zed `v1.30.2` and Rust 1.99.1.** Builds. With Zed's crates built, a
  debug build after a change of ours is a few seconds. The debug
  `libnucleant_zed.a` is 320 MB and `Rust/target` 14 GB.
- **Xcode's Metal Toolchain is not installed here**, and GPUI's build
  script needs it to compile its shaders (`xcodebuild -downloadComponent
  MetalToolchain` would add it). Not installed: `gpui_apple` is built with
  its `runtime_shaders` feature instead, which compiles the shaders when a
  renderer is made. A machine that has the component could drop the
  feature.
- **Unused patches.** Of Zed's fourteen workspace patches, six reach a
  crate this builds. The others are left out of `Rust/Cargo.toml`: cargo
  warns about a patch nothing uses.
- **1.3's three unknowns** (`Rust/tests/host.rs`):
  1. A `CAMetalLayer` in no window gives out drawables and takes them
     back: 70 frames from two windows, a pool of three each.
  2. A drawable's texture has an IOSurface, of the drawable's size.
  3. The surface holds the finished frame when the callback gets it: 60
     frames of a view that is a new colour all over each frame, each read
     at five points, none mixed and none the frame before. That is a read
     through `IOSurfaceLock`; the GPU copy on MoltenVK's queue is phase
     2's to check.
- **A frame is asked for by the window, not only by GPUI.** A new window,
  a new size and a window shown again each force the next frame
  (`force_render`), since the host's texture has nothing right in it then.

## Found at the edge

What Zed or another Nucleant repo lacks for this, written down and not
changed from here.

Nothing yet.

## Not checked

Nothing yet.
