# Zed view: progress

The handoff. Whoever works on the branch `zed-view` keeps this file true
after every step, and whoever picks the work up reads this and the branch,
nothing else. The plan is [README.md](README.md).

## Where it stands

2026-12-06: every phase is built. Zed's editor is in a `ZedEditorView`,
typed into, with documents and a model, and an app supplies completions,
snippets, diagnostics, hovers and code actions to it. The demo,
`Examples/ZedIDE`, is a code editor for a folder on top of it, and the
repo has its README. What is left is under "Not checked": a person at the
keyboard.

After the plan: **Zed's own menu for the secondary button.** A right click
in the view brings up Zed's menu. It needs NucleantUI's branch
`texture-secondary-button` (its PR 88), which lets a texture source take
that button; with NucleantUI 0.3.17 the click does not reach the editor.

| Step | State | Notes |
|---|---|---|
| 0 The package | done | |
| 1 GPUI in a texture | done | `Rust/tests/host.rs`. All three unknowns of 1.3 came out as hoped. |
| 2 The view | done | `Examples/ZedFrameCheck` is 2.5's check. |
| 3 The editor | done | Tested in Rust: `an_editor_shows_text_in_its_language`. Looked at as pictures. |
| 4 Input | done | Rust: `typing_and_keys_reach_the_buffer`, `the_pointer_selects_and_scrolls`. Swift: `ZedEditorTests`, `ZedKeyMapTests`. Not typed into by hand yet. |
| 5 The model | done | `ZedEditorTests`. See "What changed from the plan". |
| 6 The language API | done | Rust: `a_provider_fills_the_completion_list`, `diagnostics_and_hovers_show`, `the_host_offers_changes`, `edits_are_one_step_to_undo`. Swift: `ZedLanguageTests`. Looked at as pictures. |
| 7 The demo | built, not seen | `Examples/ZedIDE`, tested through its model (`WorkspaceTests`, `LanguageServiceTests`). It starts and runs; nobody has looked at its window. |

## How to run it

```
uv run scripts/fetch_zed.py           # the pinned Zed -> Dependencies/zed
uv run scripts/build_zed.py --debug   # -> Dependencies/NucleantZedCore.xcframework
uv run scripts/check_xcode_build.py   # an Xcode build takes it next to another xcframework
cd Rust
cargo test --lib                      # the unit tests
cargo test --test host                # the host: frames out of real windows
cd ..
NUCLEANT_LOCAL_DEV=1 swiftly run swift test
cd Examples/ZedFrameCheck
NUCLEANT_LOCAL_DEV=1 swiftly run swift build && .build/debug/ZedFrameCheck
cd ../ZedIDE
NUCLEANT_LOCAL_DEV=1 swiftly run swift test
NUCLEANT_LOCAL_DEV=1 swiftly run swift run ZedIDE [folder]
```

- `cargo test --test host` owns the main thread (no test harness): it
  starts the runtime, opens windows that are on no screen, turns the run
  loop by hand and reads every frame's IOSurface. `NZED_TEST=<part of a
  name>` runs only the tests named so; `NZED_DUMP=<folder>` writes the
  frames a test looks at there, as `.bmp`.
- After a change in `Rust/`, run `build_zed.py` again before the Swift
  side: Swift links the xcframework, not cargo's output.
- `ZedFrameCheck` opens a real window for a few seconds, prints a `CHECK:`
  line a check, and exits 0 when all passed. It needs a screen that is on:
  NucleantUI makes its first pass when the window is shown. It gives up
  after 30 seconds.

## The release workflow

After the plan, asked for by the user. As NucleantVLC's and NucleantSkia's:

- `.github/workflows/build-deps.yml` builds the static library for
  `aarch64-apple-darwin` and `x86_64-apple-darwin` on a machine each
  (`build_zed.py --target … --library …`), joins them into
  `NucleantZedCore.xcframework.zip` (`build_zed.py --package …`), and runs
  `swift test` against the archive in `Artifacts/`
  (`NUCLEANT_ZED_ARTIFACTS=1`), with NucleantUI from GitHub. It takes the
  last release's archive instead when nothing it is made from changed
  (`scripts/reuse_release_libraries.py`).
- The xcframework keeps `nzed.h` and its module map in a
  `NucleantZedCore/` folder of `Headers/`, not at its root (2026-12-16):
  Xcode copies every library xcframework's headers into one `include/`,
  where a root `module.modulemap` collides with another xcframework's,
  and NucleantVulkan's `wgpu_native.xcframework` has one
  (NucleantUI/SpirvTools#1). `scripts/check_xcode_build.py` builds a
  package with Xcode that takes it next to such an xcframework;
  `build-deps.yml` runs it on the archive before the tests.
- `.github/workflows/release.yml`, run by hand on master with a version:
  fills in `releasedZedCore` in `Package.swift`, tags, publishes the
  archive and `deps.json`, pushes the commit to master, and builds a
  package that depends on the release.
- Built with Rust 1.99.1, without debugging information
  (`CARGO_PROFILE_RELEASE_DEBUG=false`, and `strip -S`).
- Third-party notices (`scripts/third_party_notices.py`, job `notices`):
  written the way Zed writes its own `licenses.md`, with cargo-about (the
  version Zed's `script/generate-licenses` names), Zed's list of accepted
  licences, its clarifications and its template, read out of the pinned
  checkout. In front: Zed's theme and icon licences, and the fonts'. The
  file goes into the xcframework beside `Info.plist`
  (`build_zed.py --package … --notices …`) and is attached to the release,
  taken out of the archive so both are one file. What differs from Zed's:
  - Zed's crates are listed (`private.ignore` off), so
    `GPL-3.0-or-later` is accepted. `GPL-3.0-only` too: `grammars` and
    `language_core` name no licence, and cargo-about reads Zed's
    `LICENSE-GPL` beside them as that.
  - Only the crates of the two Apple targets.
  - The library's own crate is taken out of the list and its licence's
    count.
  - A crate with no repository that is not from crates.io links to the
    pinned Zed's folder or its git repository. The template would link
    `editor` to crates.io, where that name is somebody else's.
  As of v1.30.2: 775 crates, 163 licence texts, about 940 KB.

Tried here: the packaging from a library already built, the tests against
the zipped archive in `Artifacts/`, the release commit's edit of the
manifest and its check, the fingerprint and `deps.json`, the notes, and the
consumer package (by path, against NucleantUI 0.3.18 from GitHub). The
notices too: written here (cargo-about built into a scratch folder, not
installed), also from no lock file as CI starts, packaged into the
framework, and the package built and tested against that framework. Not
tried, since a workflow runs only once it is on master: the workflows
themselves; a release build of the Rust side at all (no disk for it
here); a build for arm64; how long and how much disk the build takes on
GitHub's machines; whether GPUI draws on their GPU, which the tests need;
the notices job on Linux (written here on macOS).

**Before the first release:** NucleantUI has to be released with its PR 88
(merged after 0.3.18). `ZedLanguageTests` calls
`ViewHost.secondaryRelease(at:)`, which 0.3.18 does not have, so the
tests do not build against it and `build-deps` stops there.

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
- **Providers are set, not conformed to** (6.4, 6.6, 6.7).
  `editor.setCompletionProvider(_:)`, `setHoverProvider(_:)`,
  `setCodeActionProvider(_:)`, each generic over the provider and each
  with a `remove…` beside it. The editor asks only for what a provider was
  set for, and holds a provider weakly, as it holds its model: the model
  is usually the provider, or owns it.
- **Code actions are a menu of ours, not Zed's** (6.7). See "Found at the
  edge". The host is asked when the user presses the key Zed binds to its
  own menu (command-period), about the selection; the answer is a
  `ui::ContextMenu` under the caret, in the window's root view. Choosing
  an entry makes its edits through the editor, as one transaction.
- **`ZedDocument.apply(_:)`** makes a list of `ZedTextEdit`s as one step
  to undo: what a code action does, for an app to do itself.
- **The snippet library is Swift's** (6.4). `setSnippets(_:for:)` keeps
  them by language; they are added to what the completion provider
  answered, or are the whole answer when there is none.
- **Shown text is a struct** (6.3): `ZedText`, with a kind (`plain`,
  `markdown`, `code`), where the plan had an enum with payloads. It
  encodes as what the Rust side reads with no coding written by hand.
- **The host is told when the editor stops waiting**
  (`request_cancelled`), and the task the provider runs in is cancelled
  then. 6.2 only had late answers dropped.
- **Not built of 6.3:** a completion's kind is there, a code action's kind
  is not (nothing would show it).
- **A model hears of its documents from the first one it opens** (found
  writing 7.3). `openDocument` was on `ZedEditing` and did not attach the
  model, so a model that opened a document in its `init` heard nothing
  until a view showed it. It is on `ZedEditorModel` now and attaches.
- **The demo's files are classes** (7.3 had small structs). A
  `ProjectFile` holds its `ZedDocument`, what was last saved and its
  problems, and changes over time: an `@Observable` class, so a tab's dot
  redraws for its own file only.
- **The sample project is Python, Rust and Markdown** (7.2 had Swift).
  See "What was found": Zed has no Swift grammar built in.
- **The demo's language code is a target of its own**, `ZedIDECore`
  (depends on NucleantZed and ZedApi, not on NucleantUI's views), so it is
  tested as text in, answers out. The app's model is tested with a real
  editor behind it and no window.
- **Close Tab is shift-command-W** (7.2 named no key): command-W is the
  window's, in NucleantUI's default menu.
- **The strip of problems can be hidden** (command-J), which 7.2 did not
  ask for.
- **Every window has a Zed project** (after the plan; 3.2 had none). Zed's
  editor shows its own menu for the secondary button only when it has a
  project (`mouse_context_menu.rs`, `deploy_context_menu`). The project is
  an empty one: no folder, no language server, a client that never signs
  in. The menu is Zed's whole one, as Zed builds it. Of its entries, Cut,
  Copy, Copy and Trim and Paste work as in Zed, Show Code Actions asks the
  host's provider, and the ones a language server would answer (Go to
  Definition, Rename Symbol, Format Buffer and the like) do nothing.
- **The manifest is not macOS's alone** (after the plan). `Package.swift`
  works out the platform being built for, as NucleantSkia's does, and
  from it the Rust library's archive (an xcframework on Apple's
  platforms, an artifact bundle named for Linux and Windows, none for
  Android and WebAssembly), where it comes from (a release, once there is
  one, else Dependencies/) and what it links. Only macOS has anything
  behind it so far: the Rust host (`platform.rs`, `gpui_apple` in
  `Rust/Cargo.toml`) and the Swift `+MacOS` files are still the only
  ones.
- **A press says which button** (`nzed_window_mouse_down` and `_up`,
  `NZED_BUTTON_*`). `ZedEditorBase.secondaryDown(at:)` and
  `secondaryUp(at:)` send the right one, and the first makes the window
  active before it does: the view is given the keys only after its source
  has taken the press, and Zed's menu goes away in a window without them.
- **Zed's usage reports and its agent are off** in the settings under the
  host's (`telemetry`, `disable_ai`). With a project there is a client, and
  its telemetry would try to send; there is also no HTTP client for it to
  send with (GPUI's own, which answers nothing).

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
- **How a completion says it is a snippet** (6.4's check): by being one a
  language server sent. `Completion::is_snippet` looks at nothing but the
  LSP item inside `CompletionSource::Lsp`. So every completion of the
  host's is made as one, under the server number Zed's own snippets carry
  (`usize::MAX`, no server's). That is also where the editor reads the
  kind and the sort text from.
- **The editor names the typed character only if the buffer has it** among
  its completion triggers. So the host's trigger characters are given to
  each buffer (`Buffer::set_completion_triggers`), under that same server
  number.
- **What of a diagnostic shows with no project** (6.5's check): all of it.
  The underline, the mark in the scroll bar, the message when the pointer
  is over it, and "go to diagnostic" (F8) with the message under the
  line. Two things had to be there for the last three: a
  `SemanticsProvider` on the editor (no hover of any kind is shown
  without one), and Zed's `diagnostics` crate set up (it draws the
  message; where there is a diagnostic and nothing to draw it, the editor
  shows no hover at all, the host's included). Zed draws no mark in the
  gutter for a diagnostic.
- **`ProjectTransaction` can be made with no project** (6.7's check): it
  is a map from buffers to transactions. It turned out not to be needed.
- **An edit made later needs anchors that do not grow.** A completion's
  further edit at line 1, column 1, anchored the way a range being typed
  into is, took the completed word with it when the word started there.
  Edits hold on to exactly their text (`HostRange::edit_anchors`).
- **A menu in a window that does not have the keys is taken down at
  once.** GPUI treats nothing as focused in an inactive window, and Zed's
  context menu goes away when it loses focus. A view that shows the
  editor makes its window active when it gets the keys; a test that wants
  the menu says `.focusChanged(true)` first, as the view would.
- **The languages Zed has built in** (its `grammars` crate): Python, Rust,
  Markdown, JSON, JSONC, JavaScript, TypeScript, TSX, Go, C, C++, CSS,
  YAML, shell, diff, regex, git commit and a few more. Swift is not among
  them: it is an extension in Zed, and extensions are not loaded here. A
  `.swift` file opens as plain text.
- **A project can be made with nothing around it** (after the plan):
  `Client::production`, a `UserStore`, `Project::init` and
  `Project::local` with `init_worktree_trust` and `watch_global_configs`
  off. The editors' buffers are not the project's (they are made as
  before), and nothing so far minds. Every earlier test passes unchanged
  with it.
- **Undoing an edit made straight on the buffer logs "No selection history
  for undone transaction".** Edits from the host go through the editor
  (`Editor::transact`), which keeps the caret's place with them.

## Found at the edge

What Zed or another Nucleant repo lacks for this, written down and not
changed from here.

- **NucleantUI: a `TextureView` passed its source the primary button
  only.** A right press in a window went to
  `ViewHost.secondaryClick(at:)`, which looked for a view with
  `.contextMenu` and for nothing else, so it never reached the editor.
  Asked for by the user and added on NucleantUI's own branch
  (`texture-secondary-button`, PR 88): `TextureSource` has
  `textureSecondaryDown(at:) -> Bool` and `textureSecondaryUp(at:)`, both
  with defaults. `ZedEditorModel` answers `true` and sends the press on;
  a model that wants a `.contextMenu` around the view instead answers
  `false` from its own. Tested from the host's right click to the
  provider being asked (`aRightClickInTheViewIsTheEditors`), which fails
  against a NucleantUI without the change.
- **Zed `v1.30.2`: an editor with no project cannot be given code
  actions, and could not apply one.** The plan read
  `add_code_action_provider` at `v1.31.0`; at the pinned release the
  editor's list of code action providers is private and filled only with
  the project (`editor.rs`, `code_action_providers`). And
  `confirm_code_action` returns before applying anything when the editor
  has no workspace (`code_actions.rs`, `self.workspace()?`), by key and by
  a click on the menu alike. A workspace needs a project, a client and
  Zed's own database. So Zed's code action menu is not used: see "What
  changed from the plan". If a later Zed lets a provider be added and
  applies an action without a workspace, the menu of ours can go.

## Not built

Of what a language server answers, and the editor has a place for:

- inlay hints, go to definition, rename, document highlights, semantic
  tokens: the `SemanticsProvider` answers "nothing" for each;
- signature help;
- documentation fetched late for the selected completion
  (`resolve_completions`), and a list that is asked for again as more is
  typed (`is_incomplete`): the host answers once, with everything;
- a diagnostic's related places, and a message in markdown.

Each is the same pattern as a hover: a kind of request, a JSON answer.

## Not checked

- **A hover's JSON as Swift writes it** is checked only by its keys being
  the ones the Rust test's JSON has: nothing in `swift test` can see a
  hover. Completions, diagnostics, code actions and edits are each read
  back through what they did.
- **The menu of code actions when the text is scrolled sideways.** Its
  place is worked out from the caret's column, without the scroll.
- **Nobody has typed into it by hand yet**, in a window, with a keyboard.
- **The demo's window** (7.5: "each of 7.4's five is seen once"). The
  five are each tested through the model or the language code, and each
  was looked at as a picture of the editor alone in phase 6. The whole
  window (sidebar, tabs, strip, status bar), its menu commands and their
  keys were not seen: a window cannot be captured from this shell, and no
  events are sent to one. The app was started on a folder, ran for eight
  seconds and logged nothing but MoltenVK starting.
- **The sample project in Application Support** was not written by a run
  of the app: the run above was given a folder. `SampleProject.write` is
  tested into a temporary folder.
- **The demo against NucleantUI from GitHub.** Everything was built with
  `NUCLEANT_LOCAL_DEV=1`. NucleantUI 0.3.17, the newest release, has the
  texture API this uses.
- **A release.** Nothing builds the library for anyone else yet: the
  package reads `Dependencies/NucleantZedCore.xcframework`, which the
  build script makes and git ignores. It is not in the plan.
