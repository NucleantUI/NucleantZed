# Phase 4: input

The view's pointer, scroll and keys, turned into GPUI's events. Done when
text can be typed, selected with the mouse, scrolled, cut, copied and
pasted, and a hosted test does each of those through the model and reads
the result out of the buffer.

## 4.1 What the view passes

**Today.** `TextureInputEvent`, in the view's own space (points, origin top
left):

- the pointer: moved, exited, down, dragged, up. Left button only; no
  modifiers on pointer events;
- scroll: a delta in points;
- keys: down and up, with the platform's key code, the characters typed,
  and the modifiers held;
- focus gained and lost;
- an Edit menu command (undo, redo, cut, copy, paste, select all): on
  macOS these arrive as menu commands, never as key presses.

**What GPUI takes.** `PlatformInput`: `MouseMove`, `MouseDown`, `MouseUp`,
`MouseExited`, `ScrollWheel`, `KeyDown`, `KeyUp`, `ModifiersChanged`. A key
is a `Keystroke`: modifiers, a key *name* ("a", "enter", "left", "f5"), and
the character it types, if any.

## 4.2 The pointer and scrolling

**What to build.** One C call an event, coordinates in points:

```c
void nzed_window_mouse_move(nzed_window *, double x, double y, uint32_t modifiers, int pressed);
void nzed_window_mouse_down(nzed_window *, double x, double y, uint32_t modifiers, int click_count);
void nzed_window_mouse_up(nzed_window *, double x, double y, uint32_t modifiers, int click_count);
void nzed_window_mouse_exit(nzed_window *, uint32_t modifiers);
void nzed_window_scroll(nzed_window *, double x, double y, double dx, double dy, uint32_t modifiers);
```

- **Modifiers** for pointer events are the ones held now
  (`NSEvent.modifierFlags`), read in the `+MacOS` file, as NucleantCEF
  does.
- **Click count** is counted in Swift the way NucleantCEF counts it: a
  press close in time and place to the last one. A double click selects a
  word, a triple a line.
- **Scroll** deltas are pixels (`ScrollDelta::Pixels`), with a touch phase
  of "moved". Momentum comes from AppKit as more deltas, so nothing to do.

## 4.3 Keys

**The gap.** GPUI wants a key's name; the view gives a key code and the
characters. `gpui_macos` has the conversion, from an `NSEvent`, but keeps
it private.

**What to build.** In Swift (`ZedKeyMap+MacOS.swift`), a key's name from
its code and characters:

- the keys that type nothing have fixed codes: return, tab, escape,
  delete, the arrows, home, end, page up and down, the function keys;
- for the rest, the name is the character the key types *without* its
  modifiers. `TextureInputEvent` carries the characters with them. While a
  real event is being handled, AppKit has the event itself
  (`NSApp.currentEvent`), and its `charactersIgnoringModifiers` is exactly
  the name. A test has no event; there, a table for the US layout.

Then one call:

```c
int nzed_window_key_down(nzed_window *, const char *key, const char *key_char,
                         uint32_t modifiers, int is_held);
void nzed_window_key_up(nzed_window *, const char *key, uint32_t modifiers);
```

**In Rust**, as GPUI's X11 backend does it (read there, not in
`gpui_macos`):

1. send `KeyDown` to GPUI. A binding that matches (an arrow, cmd-z, tab)
   handles it;
2. if nothing did, and the key types a character, and no modifier but
   shift is held: give the character to the focused input handler
   (`replace_text_in_range`). That is how typing reaches the editor.

**Edit commands** from the menu are sent as the keystroke the command
stands for (cmd-c, cmd-v, …), so Zed's own bindings run them.

**Not built: input methods.** Composing text (accents by dead keys, the
character palette, CJK input) goes through `NSTextInputClient` in Zed. The
view gives us finished characters only, as it does for CEF. Dead keys that
AppKit resolves itself arrive resolved. Say so in the README's limits.

## 4.4 Focus

`focusChanged(true/false)` sets the window active or not, which is what
makes the caret blink and the selection dim. GPUI's own focus (which
element has the keys) is the editor's from the start.

## 4.5 The clipboard and the cursor

- **Clipboard:** the platform's `write_to_clipboard` and
  `read_from_clipboard`, on `NSPasteboard`, strings only (1.1). Zed also
  keeps per-selection metadata with a copy so a multi-caret paste lines up;
  that needs its JSON beside the string. Check what `gpui_macos` writes
  before deciding to carry it.
- **Cursor:** GPUI calls `set_cursor_style` as the pointer moves (an
  I-beam over text, an arrow over the scrollbar). It goes to the host's
  callback, which sets the `NSCursor`. When the pointer leaves the view:
  the arrow.

## 4.6 Done when

Hosted tests, each through `ZedEditorBase.handle(_:)` with made-up
`TextureInputEvent`s (the view's own type; no system events):

- typing "abc" puts "abc" in the buffer;
- return, then tab, then backspace do what they do;
- a press, a drag and a release select the text between;
- a double press selects a word;
- select all, copy, move to the end, paste: the text is there twice;
- scrolling a long file moves it (the texture changes).

And by hand, once: typing in the demo feels right.
