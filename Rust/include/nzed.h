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
} nzed_window_callbacks;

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

// Whether anything shows the window. Nothing is drawn, and no frame is asked
// for, while nothing does. Showing it again asks for a frame, whether or not
// anything changed meanwhile.
void nzed_window_set_shown(nzed_window *window, int shown);

// Lets the window draw. If it has something new, `frame` is called before
// this returns.
void nzed_window_frame(nzed_window *window);

// Closes the window. No callback is called for it after this returns.
void nzed_window_destroy(nzed_window *window);

#ifdef __cplusplus
}
#endif

#endif
