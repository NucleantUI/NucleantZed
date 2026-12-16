# NucleantZed: Zed's editor as a NucleantUI view

Zed's code editor, drawn by Zed's own UI framework (GPUI) into a texture a
NucleantUI view shows, the way NucleantCEF shows a browser. And a Swift API
over it, in the shape of NucleantMonaco's, for feeding it completions,
snippets, diagnostics and hovers from the app. The brief it comes from is
[plan.md](../../plan.md).

Written 2026-12-06, against Zed `v1.30.2` (`610ea4b`), NucleantUI 0.3.17,
and NucleantCEF and NucleantMonaco as they are on their main branches.
Zed was read at `v1.31.0`, the newest release, and then pinned one release
back, because `v1.31.0` needs a Rust that is not installed here
([phase 0](phase-0-the-package.md), 0.3). The files this plan rests on were
compared between the two: what it uses is in both.

## How to read this

- **This is a plan for whoever builds it**, on the branch `zed-view`. Each
  phase file says what is there today, what to build, what is decided and
  what is not, and how to tell it is done.
- **What "today" means.** Read in full for this plan:
  - in Zed: `gpui/src/platform.rs` (the `Platform`, `PlatformWindow`,
    `PlatformDispatcher`, `PlatformDisplay` traits), `gpui/src/app.rs` down
    to `run_embedded`, the frame request in `gpui/src/window.rs`,
    `gpui_apple/src/metal_renderer.rs` down to `draw_primitives_to_texture`,
    `gpui_ios/src/ios/platform.rs` and `window.rs` (the smallest backend
    built on that renderer), the head of `gpui_wgpu`'s renderer and context,
    the three provider traits in `editor` (`CompletionProvider`,
    `CodeActionProvider`, `SemanticsProvider`), the workspace `Cargo.toml`'s
    patches and profiles, and two of its examples (`markdown`,
    `component_preview`) for the order things are set up in;
  - in NucleantCEF: every Swift file of the library, and its README;
  - in NucleantUI: `TextureSource.swift`;
  - in NucleantMonaco: `MonacoEditor`, `CodeModel`, `MonacoEditorView`, the
    README, and `MonacoApi`'s completion, hover, diagnostic and range types.
- **Only searched:** the rest of `editor` (how an `Editor` is made, how
  diagnostics reach the screen), `language`, `languages`, `settings`,
  `theme`, `gpui_macos` (its key and pasteboard code is private to it). A
  finding about those says so, and is checked in the phase that builds on it.
- **One thing was tried before writing this:** whether Zed's crates build
  with the Rust that is installed here. `v1.31.0` does not; `v1.30.2`
  does, and is what the pin became. Nothing else here was built or tried
  when it was written: what came of building it is in
  [progress.md](progress.md).

## The short version

GPUI draws a window from a *scene*: a list of quads, glyphs, paths and
shadows that a renderer turns into pixels. Which windows there are, where
input comes from and who runs the loop is a *platform*, and a platform is
something an app can supply itself: `Application::with_platform`, and
`run_embedded` for a platform whose run loop belongs to someone else. That
second one is in GPUI for exactly this: "a GPUI view hosted inside a foreign
native application".

So NucleantZed is a platform of its own, in Rust:

1. **Its window is not on screen.** It owns GPUI's Metal renderer, and
   hands it a drawable to draw each frame into. A drawable's texture is an
   IOSurface. That surface goes to the view's texture the way CEF's does:
   `ViewTexture.write(ioSurface:)`, a GPU to GPU copy into the view's own
   Vulkan image. See [phase 1](phase-1-gpui-in-a-texture.md).
2. **Its run loop is NucleantUI's.** GPUI's tasks already run on the main
   dispatch queue, which a NucleantUI app drains. Frames are drawn when
   GPUI says it has one (`frame_waker`), not on a timer of our own.
3. **Its input is the view's.** `TextureView` passes pointer, scroll and
   keys; they are turned into GPUI's events. See [phase 4](phase-4-input.md).

On top of that sits Zed's `Editor`, with its own settings, themes, fonts,
key bindings and tree-sitter grammars, and without a project or a language
server. What a language server would have supplied is asked of the app
instead, through the editor's provider traits: that is the Swift API of
[phase 6](phase-6-the-language-api.md).

## Phases

| Phase | Topic | Why it is in this position | Size |
|---|---|---|---|
| [0](phase-0-the-package.md) | The package, the Rust side, the pinned Zed | Nothing else can start without them. Answers whether it builds here at all. | Medium |
| [1](phase-1-gpui-in-a-texture.md) | GPUI in a texture | The one part that could turn out differently than it reads. Tested in Rust alone. | Medium |
| [2](phase-2-the-view.md) | The view | First pixels in a NucleantUI window. | Small |
| [3](phase-3-the-editor.md) | The editor | Zed's `Editor` in that window, with a language and a theme. | Medium |
| [4](phase-4-input.md) | Input | Typing, the pointer, scrolling, the clipboard. After it, it is an editor. | Medium |
| [5](phase-5-the-model.md) | The model | Documents, text in and out, the caret: what an app holds. | Medium |
| [6](phase-6-the-language-api.md) | The language API | Completions, snippets, diagnostics, hovers, code actions from Swift. | Large |
| [7](phase-7-the-demo.md) | The demo | A small code editor for a folder, as NucleantMonaco has. | Medium |

After phase 4 it is an editor in a view. After phase 6 it does what the
brief asks.

## What it is not, for now

- **Not the whole of Zed.** No project panel, no tabs, no terminal, no
  agent, no language servers, no extensions. One editor per view, as Monaco
  is VS Code's editor and not VS Code. The host built in phase 1 shows any
  GPUI view, so Zed's `Workspace` could be put in it later; that is a job
  of its own (see "Decisions that are yours").
- **Not on other platforms.** macOS first, as NucleantCEF. What each other
  platform would take is written in [phase 1](phase-1-gpui-in-a-texture.md),
  1.6; none of it is built.
- **Not a release.** The library is built on the machine that uses it.
  Shipping it as a release asset is for after it works.

## Rules for whoever builds it

The workspace's own rules (`CLAUDE.md`) hold as always. These are the ones
this job could break without noticing.

- **Zed is not changed.** `Dependencies/zed` is a checkout of a tag, used
  as it is. No patch, no fork. Where GPUI lacks something, write it under
  "Found at the edge" in [progress.md](progress.md) and go on with what
  there is.
- **Other Nucleant repos are not changed from this branch.** NucleantUI has
  what this needs (`TextureView`). Where it does not, the same: write it
  down, go on.
- **No CPU path for frames.** A frame goes from Metal to Vulkan on the GPU.
  If that cannot be made to work, stop and say so; the read-back GPUI's
  tests use is not a way out.
- **macOS only.** Shared files hold the API; `+MacOS.swift` files hold
  AppKit. No other platform's file is written until asked.
- **Nothing drives a window with made-up mouse or key events.** Tests are
  Rust tests of the host, and hosted Swift tests (`ViewHost`) that call the
  model and read the texture back.
- **The demo is its own package** (`Examples/ZedIDE`), built as an outside
  user would build it.
- **[progress.md](progress.md) is the handoff.** After each step: what is
  done, what was found, what waits on a decision.

## Decisions that are yours

Each is explained where it comes up. My recommendation is first, and is
what gets built unless you say otherwise.

- **Zed's licence.** Everything of Zed's above GPUI is GPL-3.0-or-later:
  `editor`, `language`, `theme`, `settings`, all of it. GPUI alone is
  Apache-2.0. The library this builds contains those crates, so **an app
  that ships NucleantZed ships GPL code and is bound by it**. NucleantZed's
  own source can stay MIT; the binary cannot. There is no version of "Zed's
  editor in a view" without this. It is here so it is known before anything
  is built on it. (0.5)
- **The editor, not the whole app** (above, and 3.1): Zed's `Editor` in
  the view, with the app supplying what a language server would. The other
  reading of the brief is all of Zed in a view. That needs the same host
  first, so nothing built here is lost by starting with the editor.
- **How Zed is pinned** (0.2): a shallow checkout of a tag in
  `Dependencies/`, fetched by a script, as CEF's distribution is. The other
  way is a git dependency in `Cargo.toml`, which makes cargo clone Zed's
  whole history.
- **What crosses between Swift and Rust** (6.2): plain C calls for what is
  simple (text, sizes, input), JSON for what is a tree (a list of
  completions, a hover). The other way is a C struct for each of those.
- **Positions are counted as Monaco counts them** (6.3): line and column
  from 1, columns in UTF-16 units, so a provider written for one editor
  reads the same for the other. Zed's own are from 0, in bytes.
