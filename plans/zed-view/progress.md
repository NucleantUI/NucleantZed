# Zed view: progress

The handoff. Whoever works on the branch `zed-view` keeps this file true
after every step, and whoever picks the work up reads this and the branch,
nothing else. The plan is [README.md](README.md).

## Where it stands

2026-12-06: phases 0 to 5 are done. Zed's editor is in a `ZedEditorView`,
typed into, with documents and a model. The language API (phase 6) and the
demo (phase 7) are not started.

| Step | State | Notes |
|---|---|---|
| 0 The package | done | The README (0.5's note on the licence) waits for phase 7. |
| 1 GPUI in a texture | done | `Rust/tests/host.rs`. All three unknowns of 1.3 came out as hoped. |
| 2 The view | done | `Examples/ZedFrameCheck` is 2.5's check. |
| 3 The editor | done | Tested in Rust: `an_editor_shows_text_in_its_language`. Looked at as pictures. |
| 4 Input | done | Rust: `typing_and_keys_reach_the_buffer`, `the_pointer_selects_and_scrolls`. Swift: `ZedEditorTests`, `ZedKeyMapTests`. Not typed into by hand yet. |
| 5 The model | done | `ZedEditorTests`. See "What changed from the plan". |
| 6 The language API | not started | |
| 7 The demo | not started | |

## How to run it

```
uv run scripts/fetch_zed.py           # the pinned Zed -> Dependencies/zed
uv run scripts/build_zed.py --debug   # -> Dependencies/NucleantZedCore.xcframework
cd Rust
cargo test --lib                      # the unit tests
cargo test --test host                # the host: frames out of real windows
cd ..
NUCLEANT_LOCAL_DEV=1 swiftly run swift test
cd Examples/ZedFrameCheck
NUCLEANT_LOCAL_DEV=1 swiftly run swift build && .build/debug/ZedFrameCheck
```

- `cargo test --test host` owns the main thread (no test harness): it
  starts the runtime, opens windows that are on no screen, turns the run
  loop by hand and reads every frame's IOSurface.
- After a change in `Rust/`, run `build_zed.py` again before the Swift
  side: Swift links the xcframework, not cargo's output.
- `ZedFrameCheck` opens a real window for a few seconds, prints a `CHECK:`
  line a check, and exits 0 when all passed. It needs a screen that is on:
  NucleantUI makes its first pass when the window is shown. It gives up
  after 30 seconds.

## What changed from the plan

- **The window is made with the base, not with the first texture** (2.3).
  An editor has text, a language and providers before anything shows it,
  and all of that lives in GPUI's window. So `ZedEditorBase.init` makes
  the window, at 800 by 600, not shown; the first texture gives it its
  size and shows it. It also lets `swift test` test an editor with no
  window of NucleantUI's at all.
- **2.5's check is an app, not a hosted test.** A `ViewTexture` belongs to
  a window's render engine, and a `ViewHost` in a test has none. So the
  check of frames in a view's texture is `Examples/ZedFrameCheck`: a
  NucleantUI app that shows two test patterns, reads the textures back and
  exits with what it found. Nothing in it sends an event.
- **Frames are capped** (`ZedEditorOptions.frameRate`, 60 by default). A
  layer in no window does not wait for the screen, so a GPUI animation
  would draw as fast as the run loop turns.
- **A window nobody shows is still laid out** (4, 5). GPUI finds what a
  key or a press is for in the last frame it laid out. So a hidden window
  still gets its turns (`frame_wanted`, `nzed_window_frame`), and only the
  drawing is skipped. It is what lets a document be typed into, and the
  Swift tests run, with no view.
- **The documents came with phase 3, not 5.** The window's root view holds
  them by id from the start; there never was a one-editor C API.
- **Edit commands** go in as the keystroke they stand for, as planned;
  **dark and light** are set by the view from its colour scheme
  (`ZedEditorBase.isDark`), which 3.4 left to phase 5.
- **Options** (5.5) are `ZedSettings`, on `ZedRuntime`, since Zed's
  settings are for every editor at once. `ZedEditorOptions` keeps what is
  one editor's (the frame rate). Read only is the document's.
- **Not built of 5.1:** `reveal(line:column:)` is `ZedDocument.moveCursor`
  and `select`, which scroll to the caret; focus changes are not reported.
- **Typing with option held** is typed (4.3 said only shift): it is how a
  keyboard reaches `{`, `[` or `@` on many layouts.
- **Swift tests do not copy or paste.** They would go through the real
  clipboard and leave the test's text on it. The Rust host test covers
  both with a clipboard of its own.
- **The test patterns are reachable from Swift** as `@_spi(Checks)`
  (`ZedWindowContent`, and the `ZedEditorBase` initializer that takes
  one), for the check app. They are not in the public API.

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
- **The GPU copy sees whole frames** (2.5, `ZedFrameCheck`): 100 reads of
  the view's texture while GPUI draws a new colour each frame, none of two
  colours. Copies take 0.3 to 0.5 ms on average here (AMD Radeon RX 580,
  300 by 200 points at scale 1), the longest 2 to 3.5 ms.
- **The first editor costs about 0.6 s** in a debug build: GPUI starting,
  and the shaders being compiled (`runtime_shaders`). Later ones 15 ms.
- **The linker warns for every object of Rust's standard library**: "built
  for newer macOS version (26.0) than being linked (14.0)". Homebrew's
  Rust has its standard library built for the system it was built on. It
  links and runs here. A library built to be shipped wants rustup's
  toolchain, whose standard library is built for old systems.
- **Zed's assets are read from the checkout in a debug build** unless
  `util`'s `debug-embed` feature is on (`fs_embed!`). It is on: a library
  in someone else's app has no checkout.
- **The default key map does not load whole.** It binds keys to actions of
  every part of Zed, and the parts that are not linked have no such
  actions. `load_asset_allow_partial_failure` keeps the bindings that do
  load: the editor's.
- **`editor::init` needs a release channel set** (`release_channel::init`),
  as its tests do.
- **The checks of 3.2:** `settings::init` needs no file. `languages::init`
  takes a real file system and `NodeRuntime::unavailable()`, and starts no
  language server (there is no project to start one). An `Editor` on a
  buffer with no project works.
- **Edits close in time are one undo** (Zed groups them, 300 ms). A test
  that undoes one keystroke waits first.
- **GPUI logs an error when a window's appearance is set just before it is
  destroyed** ("handling appearance change ... window not found"). It
  handles the change in a task, and the window is gone by then. Harmless.
- **A frame is asked for by the window, not only by GPUI.** A new window,
  a new size and a window shown again each force the next frame
  (`force_render`), since the host's texture has nothing right in it then.

## Found at the edge

What Zed or another Nucleant repo lacks for this, written down and not
changed from here.

Nothing yet.

## Not checked

Nothing yet.
