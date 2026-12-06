# Phase 1: GPUI in a texture

A GPUI app that runs inside someone else's run loop, with a window that is
on no screen and whose frames come out as IOSurfaces. All of it in Rust,
tested in Rust. Done when a test opens such a window on a view that draws
known colours, asks for a frame, and reads those colours out of the
IOSurface it gets.

This is the phase that could turn out differently than it reads. 1.3 says
where.

## 1.1 The platform

**Today.** GPUI's `Platform` trait is public, and so is everything in its
signatures. `gpui_ios` is a whole platform written against that public API
in about 2,700 lines, most of it UIKit. `Application::with_platform` takes
any `Rc<dyn Platform>`.

**What to build.** `Rust/src/platform.rs`: `NucleantPlatform`.

- **Executors and text** come from `gpui_apple`, as on iOS:
  `AppleDispatcher` (tasks on the main dispatch queue and a background
  pool) and `AppleTextSystem` (CoreText; needs the crate's `font-kit`
  feature).
- **`run`** calls the launch callback and returns. That is what
  `run_embedded` expects of an embedded platform.
- **`open_window`** makes a `NucleantWindow` (1.2) of the size asked for.
- **One display**, of whatever size the host last said; nothing reads it
  but window placement.
- **The clipboard** is `NSPasteboard`, strings only.
- **`set_cursor_style`** and **`open_url`** go out through callbacks the
  host sets (phase 2 and 4).
- **Everything else** (menus, the dock, file dialogs, credentials, quit,
  restart, hide) does nothing, or answers "not available". A host app has
  its own menus and its own life.

## 1.2 The window

**What to build.** `Rust/src/window.rs`: `NucleantWindow`, a
`PlatformWindow`.

- Its **size and scale** are what the host last set. A change calls GPUI's
  resize callback and resizes the renderer's drawable.
- It is always **active and visible** while the host shows it; the host
  says when it is not (the view left the tree).
- **`frame_waker`** returns a closure that tells the host a frame is
  wanted. GPUI calls it when the window becomes dirty, and again after a
  frame if more are due (a blinking caret, a scroll still settling). The
  host answers by calling `frame()` at its next turn.
- **`frame()`** runs the request-frame callback GPUI registered. GPUI
  draws if it is dirty, and calls our `draw(scene)`.
- **Input** goes to the callback GPUI registered with `on_input`
  (phase 4).

## 1.3 Frames: from the renderer to an IOSurface

**Today.** `gpui_apple::metal_renderer::MetalRenderer` draws a scene into a
`CAMetalLayer`'s drawable. Its public API has, besides `draw`:

- `layer()`: the layer it made;
- `set_display_link_attached(true)` and `set_frame_drawable(Some(d))`:
  "draw the next frame into `d` instead of asking the layer for one". It
  is there for `CAMetalDisplayLink`, which hands out drawables itself;
- `set_presents_with_transaction(true)`: after committing the frame's
  commands, wait until they are scheduled, then present.

Its `render_frame`, which draws into any texture, is private. The public
ways to draw into a texture of the renderer's own (`render_scene`,
`render_scene_to_image`) are behind test features, and the second reads
the pixels back to the CPU.

**What to build.** `draw(scene)` in the window:

1. ask the renderer's own layer for its next drawable, and keep it;
2. hand it to the renderer (`set_frame_drawable`), and draw;
3. the drawable's texture is backed by an IOSurface: give that surface to
   the host's frame callback, which copies it into the view's texture
   before returning (`ViewTexture.write(ioSurface:)`, phase 2);
4. let the drawable go. The layer has a pool of three.

The layer is in no window. Nothing is ever shown from it; it is the
renderer's source of IOSurface-backed textures of the right size and
format (BGRA8).

**This is CEF's situation exactly**, and why the same path fits: a surface
from a small pool, valid until it is handed back, copied GPU to GPU inside
the callback.

**What is not known until it runs.** Three things, in the order to find
them out:

1. *That a layer in no window gives out drawables, and takes them back
   after `present`.* If the pool runs dry the fourth frame would wait
   forever (`allowsNextDrawableTimeout` is off). The test draws ten frames.
2. *That a drawable's texture answers `iosurface` with a surface.* Read
   from Apple's headers, not tried.
3. *That the copy sees the finished frame.* GPUI's commands and the copy's
   are on two Metal queues (GPUI's, and MoltenVK's). With
   `presents_with_transaction` the frame's commands are scheduled before
   `draw` returns. That is the same point at which a drawable is normally
   given to the window server, another reader on another queue, so it
   should hold for ours; but it is an argument, and phase 2's test of
   whole frames is what settles it.

**If 1 or 2 fails:** a drawable is an Objective-C protocol, and
`set_frame_drawable` takes anything that conforms. A class of our own that
answers `texture` with a texture we made on an IOSurface we made, and does
nothing in `present`, would do. More code, same path.

**If 3 fails:** wait for the frame to finish, not only to be scheduled. The
renderer does not give out its command buffer, so this would be the open
question to bring back.

**Not a way out:** `render_scene_to_image`. It is a read-back to the CPU.

## 1.4 Which GPU

**Found while reading.** The renderer picks its own Metal device: on a Mac
with more than one, the low-power one that is not removable. NucleantVulkan
picks its own too. If they differ the IOSurface still crosses, since that
is what it is for, but through system memory. On this machine there is one
GPU and the question does not come up. Note it in the README's limits; do
not solve it now.

## 1.5 The app, and the C API

**What to build.** `Rust/src/runtime.rs` and `Rust/src/ffi.rs`.

One GPUI app per process, started on first use and kept in a main-thread
static: `Application::with_platform(...).run_embedded(...)` gives an
`ApplicationHandle`, and every call from the host is
`handle.update(|cx| ...)`.

**The one rule that matters:** `update` must not be entered twice. GPUI's
app state is a `RefCell`, and a second borrow is a panic. So:

- every C function is called on the main thread, from outside GPUI;
- **a callback into the host from inside an update does not let the host
  call back in.** The frame callback only copies a surface. Everything
  else (text changed, a completion wanted) is queued and delivered once
  the update has unwound.

The C API of this phase, in `nzed.h`:

```c
const char *nzed_zed_version(void);
int   nzed_runtime_start(const nzed_runtime_callbacks *callbacks);
nzed_window *nzed_window_create(double width, double height, double scale,
                                const nzed_window_callbacks *callbacks);
void  nzed_window_set_size(nzed_window *, double width, double height, double scale);
void  nzed_window_set_shown(nzed_window *, int shown);
void  nzed_window_frame(nzed_window *);
void  nzed_window_destroy(nzed_window *);
```

`nzed_window_callbacks` carries `userdata`, `frame_wanted(userdata)` and
`frame(userdata, iosurface, width, height)`.

What the window shows in this phase is a test view: four coloured
quarters. Phase 3 puts the editor there.

## 1.6 The other platforms, for when they are asked for

Nothing here is built. It is what the reading found.

- **iOS.** The same renderer and the same IOSurface path. `gpui_apple` is
  shared by macOS and iOS.
- **Linux and Windows.** No IOSurface. GPUI's renderer there is
  `gpui_wgpu`, and wgpu can run on Vulkan and can be given an existing
  Vulkan device and an existing image to draw into. That would be the
  direct path the brief mentions: GPUI drawing straight into NucleantUI's
  own image, no copy. But `gpui_wgpu`'s renderer is built around a window
  surface, and its only texture target is behind a test feature and reads
  back. It needs either a change in Zed or the renderer written again here.
- **Android.** GPUI has no Android backend in this release.
- **The browser.** GPUI has one (`gpui_web`), but Zed's editor crates
  reach for files, processes and sockets, and were not written to build
  for it.

## 1.7 Done when

- `cargo test` in `Rust/` passes a test that starts the runtime, opens a
  window of 200 by 100 points at scale 2 on the test view, draws ten
  frames, and each time finds a 400 by 200 IOSurface whose four quarters
  hold the four colours.
- The same test resizes the window and finds the next frame at the new
  size.
