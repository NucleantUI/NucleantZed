//! The C API: `include/nzed.h`, which says what each function is for. Everything here is called
//! on the main thread, from outside GPUI.

#![allow(non_camel_case_types)]

use std::{
    ffi::{c_char, c_int},
    rc::Rc,
};

use gpui::{AppContext, Bounds, WindowBounds, WindowOptions, point, px, size};

use crate::{
    platform::nzed_runtime_callbacks,
    root::{Content, Root},
    runtime,
    window::{WindowConfig, WindowState, nzed_window_callbacks},
};

/// A window, as the host holds it.
pub struct nzed_window {
    state: Rc<WindowState>,
}

#[unsafe(no_mangle)]
pub extern "C" fn nzed_zed_version() -> *const c_char {
    concat!(env!("NZED_ZED_VERSION"), "\0").as_ptr().cast()
}

/// # Safety
/// `callbacks` is null or points to an `nzed_runtime_callbacks`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_runtime_start(callbacks: *const nzed_runtime_callbacks) -> c_int {
    // SAFETY: as the caller promises.
    let callbacks = unsafe { callbacks.as_ref() }
        .copied()
        .unwrap_or(nzed_runtime_callbacks {
            userdata: std::ptr::null_mut(),
            set_cursor: None,
            open_url: None,
            write_clipboard: None,
            read_clipboard: None,
        });
    runtime::start(callbacks) as c_int
}

/// # Safety
/// `callbacks` points to an `nzed_window_callbacks`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_create(
    width: f64,
    height: f64,
    scale: f64,
    content: c_int,
    callbacks: *const nzed_window_callbacks,
) -> *mut nzed_window {
    let Some(runtime) = runtime::get() else {
        log::error!("NucleantZed: a window was asked for before the runtime was started");
        return std::ptr::null_mut();
    };
    // SAFETY: as the caller promises.
    let (Some(content), Some(callbacks)) =
        (Content::from_code(content), unsafe { callbacks.as_ref() })
    else {
        return std::ptr::null_mut();
    };
    let window_size = size(px(width.max(1.) as f32), px(height.max(1.) as f32));
    runtime.platform.prepare_window(WindowConfig {
        size: window_size,
        scale: scale as f32,
        appearance: runtime.platform.appearance(),
        callbacks: *callbacks,
    });
    let opened = runtime.app.update(|cx| {
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(0.), px(0.)),
                    window_size,
                ))),
                titlebar: None,
                focus: false,
                ..Default::default()
            },
            move |_, cx| cx.new(|_| Root::new(content)),
        )
    });
    let state = runtime.platform.take_opened_window();
    match (opened, state) {
        (Ok(_), Some(state)) => {
            state.redraw();
            Box::into_raw(Box::new(nzed_window { state }))
        }
        (Err(error), _) => {
            log::error!("NucleantZed: no window: {error:#}");
            std::ptr::null_mut()
        }
        (Ok(_), None) => std::ptr::null_mut(),
    }
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_set_size(
    window: *mut nzed_window,
    width: f64,
    height: f64,
    scale: f64,
) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    window.state.set_size(
        size(px(width.max(1.) as f32), px(height.max(1.) as f32)),
        scale as f32,
    );
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_set_shown(window: *mut nzed_window, shown: c_int) {
    // SAFETY: as the caller promises.
    if let Some(window) = unsafe { window.as_ref() } {
        window.state.set_shown(shown != 0);
    }
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_frame(window: *mut nzed_window) {
    // SAFETY: as the caller promises.
    if let Some(window) = unsafe { window.as_ref() } {
        window.state.frame();
    }
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. It is not used
/// again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_destroy(window: *mut nzed_window) {
    if window.is_null() {
        return;
    }
    // SAFETY: as the caller promises, this is the box `nzed_window_create` made.
    let window = unsafe { Box::from_raw(window) };
    window.state.detach_host();
    let Some(runtime) = runtime::get() else {
        return;
    };
    let handle = window.state.handle;
    runtime.platform.window_closed(handle);
    runtime.app.update(|cx| {
        handle
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    });
}
