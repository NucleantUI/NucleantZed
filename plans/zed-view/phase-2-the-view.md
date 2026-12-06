# Phase 2: the view

The Swift side of phase 1: the runtime, the object that owns a Zed window,
and a view that shows it. Done when a NucleantUI window shows the test
view's four colours, and a hosted test reads them out of the view's
texture.

## 2.1 What NucleantUI gives

**Today.** `TextureView(source:)` and the `TextureSource` protocol, which
NucleantCEF is built on. A source is told its texture (size, scale), is
told when it changes or goes, gets the view's input, and writes frames with
`ViewTexture.write(ioSurface:)`: a copy on the GPU, finished before the
call returns. `readPixels()` reads the texture back, for tests.

Nothing is missing for this phase.

**Found while reading.** There is no per-frame callback for a source. The
host has to decide when to ask GPUI for a frame. CEF pumps on a timer; we
do not need to, because GPUI says when it wants one (1.2).

## 2.2 The runtime

**What to build.** `ZedRuntime` (`ZedRuntime.swift` for the API,
`ZedRuntime+MacOS.swift` for what is AppKit).

- `start()`: starts GPUI on first use; says whether it is running. Called
  by the first editor, as `CEFRuntime.start()` is.
- `state`: not started, running, or failed with a reason.
- The process-wide callbacks: set the pointer's cursor (`NSCursor`), open
  a URL (`NSWorkspace`).

A class with static members, as `KivyLauncher` is; not an enum of static
functions.

## 2.3 The base

**What to build.** `ZedEditorBase`, the counterpart of `CEFBrowserBase`:
one Zed window and the glue between it and a `TextureView`.

- **Texture.** `textureDidChange`: make the window on first call, at the
  texture's size and scale; after that, pass on a new size or scale.
  `textureDidDisappear`: tell the window it is not shown, so GPUI stops
  drawing it.
- **Frames.** `frame_wanted` sets a flag and schedules one turn of the
  main run loop (in the common modes, so a resize or an open menu does not
  stall it). That turn calls `nzed_window_frame`. Inside it, GPUI calls
  `frame` with the surface, and the base writes it to the texture.
  At most one frame a turn, and none while the texture is gone.
- **Statistics.** Frames copied, and the time the copies took, as
  `CEFFrameStatistics` has. It is how the path is checked.
- **Life.** The window is destroyed in `isolated deinit`. C callbacks reach
  the base through an unretained pointer, as in NucleantCEF: the window
  never outlives it.

## 2.4 The view

**What to build.** For this phase only what shows the texture:

```swift
@View
public struct ZedEditorView<Model: ZedEditorModel> {
    let model: Model
    public var body: some View { TextureView(source: model) }
}
```

`ZedEditorModel` is the protocol that ties a model to `TextureSource`
through its `base`, as `CEFBrowserModel` does. Its handlers arrive in
phases 5 and 6; here it is `base` and the texture callbacks.

## 2.5 The check that settles 1.3

A hosted test (`ViewHost`, a real window's engine, no events):

- a `ZedEditorView` at 300 by 200;
- wait for the first frame;
- `readPixels()`: the four quarters hold the four colours.

And for whole frames: have the test view change colour every frame, sample
the texture a hundred times while it does, and check each sample is one
colour throughout. A torn or half-drawn frame shows as two.

## 2.6 Done when

- The hosted tests of 2.5 pass.
- Copy times are in the statistics and are written into progress.md.
