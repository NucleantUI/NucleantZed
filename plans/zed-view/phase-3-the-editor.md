# Phase 3: the editor

Zed's `Editor` in the window, showing text in a language, in a theme. Done
when a Python file is on screen with its syntax coloured.

Most of this phase's facts were searched for, not read. Each step says
what to check first.

## 3.1 What is shown

**The decision.** One `Editor` entity fills the window: Zed's code editor
with its gutter, line numbers, scrollbar, and its own popups (the
completion list, hovers, the context menu), all of which GPUI draws inside
the window, so inside the texture.

Not Zed's `Workspace`. That brings the title bar, panes, tabs, docks and
panels, and needs a `Project`, a client, a database and a session set up
first (Zed's `component_preview` example shows the list). The editor needs
none of them to show a buffer.

**Check first.** That `Editor::for_buffer(buffer, None, window, cx)` works
with no project. Single-line fields all over Zed are editors without one,
so it should; but a full editor may reach for the project in places. The
`editor` crate still links `project` and `workspace`, whatever we use.

## 3.2 What has to be set up, once

**Today.** Zed's `markdown` example is the smallest setup found. In order:

1. assets: `Application::with_assets(assets::Assets)`. Fonts, icons, the
   default settings and key maps are embedded in that crate;
2. settings: the example uses a test store. The real one is
   `settings::init(cx)`; it loads the defaults from the assets;
3. themes: `theme_settings::init(LoadThemes::..., cx)`;
4. fonts: `Assets.load_fonts(cx)`, for Zed's own mono and sans;
5. languages: a `LanguageRegistry`, and `languages::init(...)` to put
   Zed's built-in languages in it. Needs the crate's `load-grammars`
   feature, or the registry has names and no grammars;
6. `editor::init(cx)`: the editor's actions.

**What to build.** `Rust/src/setup.rs`, run once from the launch callback.

**Check first, each of these:**

- that `settings::init` needs nothing we do not have (a file system, a
  user settings file);
- what `languages::init` wants for its file system and node runtime
  arguments when neither will be used: the example passes a fake and
  `NodeRuntime::unavailable()`;
- that registering languages starts no language server. Servers are
  started by a `Project` when a buffer is opened in it, and we have no
  project; confirm it;
- which key map to load, and how (`assets/keymaps/default-macos.json`).
  Without one the editor shows text and takes no keys.

## 3.3 A buffer with a language

**What to build.** The window's root view holds an editor on a buffer made
from a string. The language is found in the registry by name, which loads
its grammar on a background task, and set on the buffer when it is ready.

C API:

```c
nzed_editor *nzed_editor_create(nzed_window *, const char *text, const char *language);
void nzed_editor_set_text(nzed_editor *, const char *text);
void nzed_editor_set_language(nzed_editor *, const char *language);
char *nzed_editor_copy_text(nzed_editor *);     /* freed with nzed_string_free */
```

Language names are Zed's ("Python", "Rust", "TypeScript"). Phase 5 adds
finding one from a file name.

## 3.4 Light and dark

The window answers `appearance()` with what the host last set, and tells
GPUI when it changes. Zed's settings choose a light or a dark theme from
that. The host sets it from NucleantUI's colour scheme (phase 5).

## 3.5 Done when

- A hosted test shows `def f():\n    return 1\n` as Python, and the
  texture is not one colour: the keyword and the number differ from the
  plain text. (The exact colours are the theme's; the test checks there is
  more than one text colour, and that the background is the theme's.)
- The same for a second language, to see the registry is not Python alone.
- Looked at once by a person or as a picture: line numbers, the caret, the
  scrollbar.
