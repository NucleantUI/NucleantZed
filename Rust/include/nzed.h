// NucleantZed's C API: GPUI and Zed's editor, hosted in another app.
//
// Every function is called on the main thread. GPUI's state is entered by one
// caller at a time: a function here must not be called from inside a callback
// that this library is calling, except where the callback says it may.

#ifndef NZED_H
#define NZED_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// MARK: The runtime

// The version of Zed this library was built from, such as "1.30.2". A static
// string.
const char *nzed_zed_version(void);

// How the pointer looks, as `set_cursor` passes it.
enum {
    NZED_CURSOR_ARROW = 0,
    NZED_CURSOR_I_BEAM = 1,
    NZED_CURSOR_CROSSHAIR = 2,
    NZED_CURSOR_CLOSED_HAND = 3,
    NZED_CURSOR_OPEN_HAND = 4,
    NZED_CURSOR_POINTING_HAND = 5,
    NZED_CURSOR_RESIZE_LEFT = 6,
    NZED_CURSOR_RESIZE_RIGHT = 7,
    NZED_CURSOR_RESIZE_LEFT_RIGHT = 8,
    NZED_CURSOR_RESIZE_UP = 9,
    NZED_CURSOR_RESIZE_DOWN = 10,
    NZED_CURSOR_RESIZE_UP_DOWN = 11,
    NZED_CURSOR_NOT_ALLOWED = 12,
};

// What the runtime asks of the app it runs in. Any of these may be called
// while GPUI is in the middle of an update: none may call back into this
// library.
typedef struct nzed_runtime_callbacks {
    // Passed back as every callback's first argument.
    void *userdata;
    // Show the pointer as `style`, an NZED_CURSOR_ value.
    void (*set_cursor)(void *userdata, int32_t style);
    // Open `url` in whatever the system opens it with.
    void (*open_url)(void *userdata, const char *url);
    // Put `text` (UTF-8) on the system's clipboard.
    void (*write_clipboard)(void *userdata, const char *text);
    // The clipboard's text (UTF-8), as a string made with malloc that the
    // library frees, or NULL when it holds none.
    char *(*read_clipboard)(void *userdata);
} nzed_runtime_callbacks;

// Starts GPUI, once for the process: later calls do nothing, and keep the
// first call's callbacks. `callbacks` may be NULL. Returns 1 when GPUI is
// running, 0 when it could not be started (not the main thread).
int nzed_runtime_start(const nzed_runtime_callbacks *callbacks);

// Zed's user settings, as the JSON a Zed settings file holds: they sit over
// Zed's defaults, for every editor. Each call replaces the last. Returns 1
// when they were taken, 0 when they did not parse.
int nzed_runtime_set_settings(const char *json);

// Frees a string a `copy` function of this library returned.
void nzed_string_free(char *text);

// MARK: Windows

// A window that is on no screen: its frames come out as IOSurfaces.
typedef struct nzed_window nzed_window;

// What a window shows.
enum {
    // The editor.
    NZED_CONTENT_EDITOR = 0,
    // Four quarters: red and green over blue and white. For tests.
    NZED_CONTENT_QUARTERS = 1,
    // One colour all over, red, green, blue in turn, a new one each frame,
    // for as long as frames are drawn. For tests.
    NZED_CONTENT_CYCLE = 2,
};

// What a window tells the app that shows it.
typedef struct nzed_window_callbacks {
    // Passed back as every callback's first argument.
    void *userdata;
    // The window has something new to show: call `nzed_window_frame` at the
    // next turn of the run loop. May be called while GPUI is in the middle of
    // an update, so it must do nothing here but arrange that call.
    void (*frame_wanted)(void *userdata);
    // A frame: an IOSurfaceRef of `width` by `height` pixels, BGRA8, top row
    // first. Called from inside `nzed_window_frame`. The surface is the
    // window's again when this returns: copy it now. Must not call back into
    // this library.
    void (*frame)(void *userdata, void *surface, uint32_t width, uint32_t height);

    // The ones below are never called from inside a call into this library,
    // and may call back into it.

    // A document's text changed. `version` counts its edits.
    void (*document_changed)(void *userdata, uint64_t document, uint64_t version);
    // A document's caret moved or its selection changed: where the caret is,
    // and where the selection it ends started (the same place when nothing
    // is selected). Lines and columns from 1, columns in UTF-16 units.
    void (*selection_changed)(void *userdata, uint64_t document,
                              uint32_t line, uint32_t column,
                              uint32_t anchor_line, uint32_t anchor_column);
    // A document has a language, or another one: its name, or "" for none.
    void (*language_changed)(void *userdata, uint64_t document, const char *language);

    // The editor asks something (an NZED_REQUEST_ value) about a range of a
    // document; a place is a range that ends where it starts. `text` is the
    // character that was typed, for completions one of the window's own
    // characters brought up, and NULL otherwise. Answer with
    // `nzed_window_answer` and the same `request`, here or any time later.
    // Asked only for what `nzed_window_set_providers` said is answered.
    void (*request)(void *userdata, uint64_t request, int32_t kind,
                    uint64_t document,
                    uint32_t line, uint32_t column,
                    uint32_t end_line, uint32_t end_column,
                    const char *text);
    // The editor no longer waits for the answer to `request`: more was
    // typed, the pointer moved on. An answer that still comes is dropped.
    void (*request_cancelled)(void *userdata, uint64_t request);
} nzed_window_callbacks;

// What the editor asks its host.
enum {
    // What could be typed at a place. The answer is a list of completions.
    NZED_REQUEST_COMPLETIONS = 0,
    // What there is to say about what is at a place. The answer is a hover,
    // or null.
    NZED_REQUEST_HOVER = 1,
    // The changes on offer for a range: the selection, when the user asks
    // (cmd-. in Zed's key map). The answer is a list of code actions, shown
    // as a menu under the caret.
    NZED_REQUEST_CODE_ACTIONS = 2,
};

// What a host answers: the bits of `nzed_window_set_providers`.
enum {
    NZED_PROVIDER_COMPLETIONS = 1 << 0,
    NZED_PROVIDER_HOVER = 1 << 1,
    NZED_PROVIDER_CODE_ACTIONS = 1 << 2,
};

// Makes a window of `width` by `height` points, drawn at `scale` pixels a
// point, showing `content` (an NZED_CONTENT_ value). `callbacks` is copied.
// Its first frame is asked for through `frame_wanted` before this returns.
// NULL when the runtime is not started or the window could not be made.
nzed_window *nzed_window_create(double width, double height, double scale,
                                int content,
                                const nzed_window_callbacks *callbacks);

// The window's size, in points, and its scale. A change asks for a frame.
void nzed_window_set_size(nzed_window *window, double width, double height,
                          double scale);

// Whether anything shows the window. While nothing does it is still laid out
// when it changes (`frame_wanted` still comes, and `nzed_window_frame` is
// still to be called), so that keys and the pointer find what is in it; but
// no pixel is drawn and `frame` is not called. Showing it again asks for a
// frame, whether or not anything changed meanwhile.
void nzed_window_set_shown(nzed_window *window, int shown);

// Whether the window has the keys: its caret blinks and its selection is
// lit only while it does.
void nzed_window_set_active(nzed_window *window, int active);

// Whether the window is dark or light. Zed's settings name a theme for each.
void nzed_window_set_dark(nzed_window *window, int dark);

// Lets the window draw. If it has something new, `frame` is called before
// this returns.
void nzed_window_frame(nzed_window *window);

// Closes the window. No callback is called for it after this returns.
void nzed_window_destroy(nzed_window *window);

// MARK: Input
//
// Positions are in points, from the window's top left.

// The keys held, as a set of these.
enum {
    NZED_MODIFIER_SHIFT = 1,
    NZED_MODIFIER_CONTROL = 2,
    NZED_MODIFIER_OPTION = 4,
    NZED_MODIFIER_COMMAND = 8,
    NZED_MODIFIER_FUNCTION = 16,
};

// A button of the pointer.
enum {
    NZED_BUTTON_PRIMARY = 0,
    // The right one: the editor's menu, where it is pressed.
    NZED_BUTTON_SECONDARY = 1,
    NZED_BUTTON_MIDDLE = 2,
};

// The pointer moved; `pressed` when the primary button is down (a drag).
void nzed_window_mouse_move(nzed_window *window, double x, double y,
                            uint32_t modifiers, int pressed);
// A button (an NZED_BUTTON_*) went down, and up. `click_count` is 2 for the
// second press of a double click, 3 for the third of a triple.
void nzed_window_mouse_down(nzed_window *window, double x, double y,
                            uint32_t modifiers, int click_count, int button);
void nzed_window_mouse_up(nzed_window *window, double x, double y,
                          uint32_t modifiers, int click_count, int button);
// The pointer left the window.
void nzed_window_mouse_exit(nzed_window *window, uint32_t modifiers);
// A wheel or trackpad delta, in points, with the pointer at (`x`, `y`).
void nzed_window_scroll(nzed_window *window, double x, double y,
                        double dx, double dy, uint32_t modifiers);

// A key went down. `key` is its name as Zed's key maps write it: the
// character it types with no modifier held ("a", "1", "["), or "enter",
// "tab", "space", "backspace", "delete", "escape", "left", "right", "up",
// "down", "home", "end", "pageup", "pagedown", "f1"... `key_char` is the
// text the press types, or NULL when it types none. A key bound to something
// does that; otherwise, with neither command nor control held, `key_char` is
// typed. Returns 1 when either happened.
int nzed_window_key_down(nzed_window *window, const char *key,
                         const char *key_char, uint32_t modifiers, int is_held);
void nzed_window_key_up(nzed_window *window, const char *key, uint32_t modifiers);

// MARK: Documents
//
// A document is a text and an editor on it, kept until it is closed: each
// has its own undo history, selection and scroll position. A window shows
// one at a time. Only windows made with NZED_CONTENT_EDITOR have them.
// Lines and columns are counted from 1, columns in UTF-16 units.

// Makes a document holding `text`, and returns its id (never 0; 0 when it
// could not be made). Its language is the one named `language` (one of
// Zed's: "Python", "Rust"), or else the one `name` is a file name of
// ("main.py", "Makefile"); either may be NULL. The language arrives a moment
// later (`language_changed`). The first document made is shown.
uint64_t nzed_document_create(nzed_window *window, const char *text,
                              const char *language, const char *name);
void nzed_document_close(nzed_window *window, uint64_t document);
// Shows the document, and gives it the keys.
void nzed_document_show(nzed_window *window, uint64_t document);

// The document's text. Free with `nzed_string_free`. NULL for no such
// document.
char *nzed_document_copy_text(nzed_window *window, uint64_t document);
// Replaces the document's text, as one edit.
void nzed_document_set_text(nzed_window *window, uint64_t document, const char *text);

// The name of the document's language, or NULL while it has none. Free with
// `nzed_string_free`.
char *nzed_document_copy_language(nzed_window *window, uint64_t document);
// As `nzed_document_create` chooses it.
void nzed_document_set_language(nzed_window *window, uint64_t document,
                                const char *language, const char *name);

// Selects from the anchor to (`line`, `column`), where the caret is left,
// and scrolls the caret into view. The same place twice only moves the
// caret. Places past the text are brought back into it.
void nzed_document_select(nzed_window *window, uint64_t document,
                          uint32_t line, uint32_t column,
                          uint32_t anchor_line, uint32_t anchor_column);
// Where the caret is and where its selection started. Returns 0 for no such
// document.
int nzed_document_selection(nzed_window *window, uint64_t document,
                            uint32_t *line, uint32_t *column,
                            uint32_t *anchor_line, uint32_t *anchor_column);

// Whether the document can be edited by typing. Its text can still be set.
void nzed_document_set_read_only(nzed_window *window, uint64_t document, int read_only);

// MARK: The language API
//
// What a language server would tell the editor comes from the host. What is
// a tree crosses as JSON. In all of it a position is
// {"line": 1, "column": 1}, counted as everywhere in this header, and a
// range is {"start": position, "end": position}. A key marked ? may be left
// out.
//
//   text        {"kind": "plain" | "markdown" | "code", "value": string,
//                "language"?: string}          the language of "code"
//   edit        {"range": range, "text": string}
//   completion  {"label": string,
//                "kind"?: "method" | "function" | "constructor" | "field" |
//                    "variable" | "class" | "struct" | "interface" |
//                    "module" | "property" | "event" | "operator" | "unit" |
//                    "value" | "constant" | "enum" | "enumMember" |
//                    "keyword" | "text" | "color" | "file" | "reference" |
//                    "folder" | "typeParameter" | "snippet",
//                "detail"?: string,            one line, beside the label
//                "documentation"?: text,       beside the list
//                "insertText"?: string,        the label when left out
//                "isSnippet"?: bool,           insertText has tab stops:
//                                              "for ${1:x} in ${2:xs}:$0"
//                "range"?: range,              what it replaces: the word
//                                              being typed when left out
//                "sortText"?: string,          orders the list
//                "filterText"?: string,        what typing is matched to
//                "additionalEdits"?: [edit]}   made with it: an import
//   hover       {"contents": [text], "range"?: range}
//   diagnostic  {"range": range,
//                "severity": "error" | "warning" | "information" | "hint",
//                "message": string, "source"?: string, "code"?: string}
//   code action {"title": string, "edits": [edit]}

// Which requests the host answers (NZED_PROVIDER_ bits), and the characters
// that ask for completions when typed, besides the letters of a word:
// ".:" for a dot and a colon. With no completions answered the editor
// completes with the words of the document.
void nzed_window_set_providers(nzed_window *window, uint32_t providers,
                               const char *completion_triggers);

// The answer to a `request`, as JSON: a list of completions, a hover or
// null, or a list of code actions. NULL for no answer. Ranges in it are
// against the text as it was when the request was made.
void nzed_window_answer(nzed_window *window, uint64_t request, const char *json);

// The document's diagnostics from one source ("lint", "types"), as a JSON
// list: they replace what that source set before, and leave other sources'
// alone. An empty list clears them. Returns 0 when the JSON cannot be read.
int nzed_document_set_diagnostics(nzed_window *window, uint64_t document,
                                  const char *source, const char *json);

// Makes a JSON list of edits, as one step to undo. Their ranges are all
// against the text as it is before any of them. Returns 0 when the JSON
// cannot be read.
int nzed_document_edit(nzed_window *window, uint64_t document, const char *json);

#ifdef __cplusplus
}
#endif

#endif
