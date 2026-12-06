//! The C API: `include/nzed.h`, which says what each function is for. Everything here is called
//! on the main thread, from outside GPUI.

#![allow(non_camel_case_types)]

use std::{
    ffi::{CStr, CString, c_char, c_int},
    rc::Rc,
};

use gpui::{
    AppContext, Bounds, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point,
    ScrollDelta, ScrollEvent, TouchPhase, UpdateGlobal, WindowAppearance, WindowBounds,
    WindowHandle, WindowOptions, point, px, size,
};

use settings::{ParseStatus, SettingsStore};

use crate::{
    platform::nzed_runtime_callbacks,
    providers::HostPosition,
    root::{Content, Root},
    runtime::{self, Runtime},
    window::{WindowConfig, WindowState, nzed_window_callbacks},
};

/// A window, as the host holds it.
pub struct nzed_window {
    state: Rc<WindowState>,
    root: WindowHandle<Root>,
}

impl nzed_window {
    /// Enters GPUI for this window's root view. `None` when the runtime or the window is gone.
    fn update<R>(
        &self,
        body: impl FnOnce(&mut Root, &mut gpui::Window, &mut gpui::Context<Root>) -> R,
    ) -> Option<R> {
        let runtime = runtime::get()?;
        runtime.app.update(|cx| self.root.update(cx, body).ok())
    }
}

/// # Safety
/// `text` is null or a NUL-terminated string.
unsafe fn string(text: *const c_char) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: as the caller promises.
    Some(
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// A string for the host to free with `nzed_string_free`.
fn give(text: String) -> *mut c_char {
    let text = if text.contains('\0') {
        text.replace('\0', "")
    } else {
        text
    };
    CString::new(text).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// `nzed_modifiers`, as `nzed.h` has them.
fn modifiers(bits: u32) -> Modifiers {
    Modifiers {
        shift: bits & 1 != 0,
        control: bits & 2 != 0,
        alt: bits & 4 != 0,
        platform: bits & 8 != 0,
        function: bits & 16 != 0,
    }
}

fn position(x: f64, y: f64) -> Point<Pixels> {
    point(px(x as f32), px(y as f32))
}

// MARK: The runtime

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
/// `json` is a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_runtime_set_settings(json: *const c_char) -> c_int {
    // SAFETY: as the caller promises.
    let (Some(runtime), Some(json)) = (runtime::get(), unsafe { string(json) }) else {
        return 0;
    };
    runtime.app.update(|cx| {
        let result =
            SettingsStore::update_global(cx, |store, cx| store.set_user_settings(&json, cx));
        match result.parse_status {
            ParseStatus::Failed { error } => {
                log::error!("NucleantZed: the settings were not taken: {error}");
                0
            }
            _ => 1,
        }
    })
}

/// # Safety
/// `text` came from this library, or is null. It is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_string_free(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: as the caller promises, this is a `CString::into_raw`.
        drop(unsafe { CString::from_raw(text) });
    }
}

// MARK: Windows

fn open_window(
    runtime: &Rc<Runtime>,
    window_size: gpui::Size<Pixels>,
    content: Content,
) -> anyhow::Result<WindowHandle<Root>> {
    let platform = runtime.platform.clone();
    runtime.app.update(|cx| {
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
            move |window, cx| {
                let state = platform
                    .opened_window()
                    .expect("the platform opened the window whose root this is");
                cx.new(|cx| Root::new(content, state, window, cx))
            },
        )
    })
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
    let opened = open_window(&runtime, window_size, content);
    let state = runtime.platform.take_opened_window();
    match (opened, state) {
        (Ok(root), Some(state)) => {
            state.redraw();
            Box::into_raw(Box::new(nzed_window { state, root }))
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
pub unsafe extern "C" fn nzed_window_set_active(window: *mut nzed_window, active: c_int) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    if let Some(runtime) = runtime::get() {
        if active != 0 {
            runtime
                .platform
                .set_active_window(Some(window.state.handle));
        } else {
            runtime.platform.window_closed(window.state.handle);
        }
    }
    window.state.set_active(active != 0);
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_set_dark(window: *mut nzed_window, dark: c_int) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    let appearance = if dark != 0 {
        WindowAppearance::Dark
    } else {
        WindowAppearance::Light
    };
    if let Some(runtime) = runtime::get() {
        runtime.platform.set_appearance(appearance);
    }
    window.state.set_appearance(appearance);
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
    runtime.platform.window_closed(window.state.handle);
    runtime.app.update(|cx| {
        window
            .root
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    });
}

// MARK: Input

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_mouse_move(
    window: *mut nzed_window,
    x: f64,
    y: f64,
    modifier_bits: u32,
    pressed: c_int,
) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    let (position, modifiers) = (position(x, y), modifiers(modifier_bits));
    window.state.note_pointer(position, modifiers);
    window.state.set_hovered(true);
    window
        .state
        .dispatch(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: (pressed != 0).then_some(MouseButton::Left),
            modifiers,
        }));
}

/// An `NZED_BUTTON_*`: the secondary one, the middle one, or else the primary.
fn mouse_button(code: c_int) -> MouseButton {
    match code {
        1 => MouseButton::Right,
        2 => MouseButton::Middle,
        _ => MouseButton::Left,
    }
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_mouse_down(
    window: *mut nzed_window,
    x: f64,
    y: f64,
    modifier_bits: u32,
    click_count: c_int,
    button: c_int,
) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    let (position, modifiers) = (position(x, y), modifiers(modifier_bits));
    window.state.note_pointer(position, modifiers);
    window
        .state
        .dispatch(PlatformInput::MouseDown(MouseDownEvent {
            button: mouse_button(button),
            position,
            modifiers,
            click_count: click_count.max(1) as usize,
            first_mouse: false,
        }));
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_mouse_up(
    window: *mut nzed_window,
    x: f64,
    y: f64,
    modifier_bits: u32,
    click_count: c_int,
    button: c_int,
) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    let (position, modifiers) = (position(x, y), modifiers(modifier_bits));
    window.state.note_pointer(position, modifiers);
    window.state.dispatch(PlatformInput::MouseUp(MouseUpEvent {
        button: mouse_button(button),
        position,
        modifiers,
        click_count: click_count.max(1) as usize,
    }));
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_mouse_exit(window: *mut nzed_window, modifier_bits: u32) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    let position = window.state.pointer();
    window.state.set_hovered(false);
    window
        .state
        .dispatch(PlatformInput::MouseExited(MouseExitEvent {
            position,
            pressed_button: None,
            modifiers: modifiers(modifier_bits),
        }));
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_scroll(
    window: *mut nzed_window,
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
    modifier_bits: u32,
) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    let (position, modifiers) = (position(x, y), modifiers(modifier_bits));
    window.state.note_pointer(position, modifiers);
    window.state.dispatch(PlatformInput::Scroll(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(dx as f32), px(dy as f32))),
        modifiers,
        touch_phase: TouchPhase::Moved,
        source: Default::default(),
    }));
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. `key` is a
/// NUL-terminated string; `key_char` is one or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_key_down(
    window: *mut nzed_window,
    key: *const c_char,
    key_char: *const c_char,
    modifier_bits: u32,
    is_held: c_int,
) -> c_int {
    // SAFETY: as the caller promises.
    let (Some(window), Some(key)) = (unsafe { window.as_ref() }, unsafe { string(key) }) else {
        return 0;
    };
    // SAFETY: as the caller promises.
    let key_char = unsafe { string(key_char) }.filter(|typed| !typed.is_empty());
    let handled = window.state.dispatch(PlatformInput::KeyDown(KeyDownEvent {
        keystroke: Keystroke {
            modifiers: modifiers(modifier_bits),
            key,
            key_char,
        },
        is_held: is_held != 0,
        prefer_character_input: false,
    }));
    handled as c_int
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. `key` is a
/// NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_key_up(
    window: *mut nzed_window,
    key: *const c_char,
    modifier_bits: u32,
) {
    // SAFETY: as the caller promises.
    let (Some(window), Some(key)) = (unsafe { window.as_ref() }, unsafe { string(key) }) else {
        return;
    };
    window.state.dispatch(PlatformInput::KeyUp(KeyUpEvent {
        keystroke: Keystroke {
            modifiers: modifiers(modifier_bits),
            key,
            key_char: None,
        },
    }));
}

// MARK: Documents

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. `text`,
/// `language` and `name` are NUL-terminated strings or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_create(
    window: *mut nzed_window,
    text: *const c_char,
    language: *const c_char,
    name: *const c_char,
) -> u64 {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return 0;
    };
    // SAFETY: as the caller promises.
    let (text, language, name) = unsafe { (string(text), string(language), string(name)) };
    let language = language.filter(|language| !language.is_empty());
    let name = name.filter(|name| !name.is_empty());
    window
        .update(|root, window, cx| {
            root.create_document(text.unwrap_or_default(), language, name, window, cx)
        })
        .unwrap_or(0)
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_close(window: *mut nzed_window, document: u64) {
    // SAFETY: as the caller promises.
    if let Some(window) = unsafe { window.as_ref() } {
        window.update(|root, _, cx| root.close_document(document, cx));
    }
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_show(window: *mut nzed_window, document: u64) {
    // SAFETY: as the caller promises.
    if let Some(window) = unsafe { window.as_ref() } {
        window.update(|root, window, cx| root.show_document(document, window, cx));
    }
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_copy_text(
    window: *mut nzed_window,
    document: u64,
) -> *mut c_char {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return std::ptr::null_mut();
    };
    window
        .update(|root, _, cx| root.text(document, cx))
        .flatten()
        .map_or(std::ptr::null_mut(), give)
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. `text` is a
/// NUL-terminated string or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_set_text(
    window: *mut nzed_window,
    document: u64,
    text: *const c_char,
) {
    // SAFETY: as the caller promises.
    let (Some(window), text) = (unsafe { window.as_ref() }, unsafe { string(text) }) else {
        return;
    };
    window.update(|root, _, cx| root.set_text(document, text.unwrap_or_default(), cx));
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_copy_language(
    window: *mut nzed_window,
    document: u64,
) -> *mut c_char {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return std::ptr::null_mut();
    };
    window
        .update(|root, _, cx| root.language(document, cx))
        .flatten()
        .map_or(std::ptr::null_mut(), give)
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. `language` and
/// `name` are NUL-terminated strings or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_set_language(
    window: *mut nzed_window,
    document: u64,
    language: *const c_char,
    name: *const c_char,
) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    // SAFETY: as the caller promises.
    let (language, name) = unsafe { (string(language), string(name)) };
    let language = language.filter(|language| !language.is_empty());
    let name = name.filter(|name| !name.is_empty());
    window.update(|root, _, cx| root.set_language(document, language, name, cx));
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_select(
    window: *mut nzed_window,
    document: u64,
    line: u32,
    column: u32,
    anchor_line: u32,
    anchor_column: u32,
) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    let head = HostPosition { line, column };
    let tail = HostPosition {
        line: anchor_line,
        column: anchor_column,
    };
    window.update(|root, window, cx| root.select(document, head, tail, window, cx));
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. The four results
/// point to a `u32` each.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_selection(
    window: *mut nzed_window,
    document: u64,
    line: *mut u32,
    column: *mut u32,
    anchor_line: *mut u32,
    anchor_column: *mut u32,
) -> c_int {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return 0;
    };
    let Some((head, tail)) = window
        .update(|root, _, cx| root.selection(document, cx))
        .flatten()
    else {
        return 0;
    };
    // SAFETY: as the caller promises.
    unsafe {
        *line = head.line;
        *column = head.column;
        *anchor_line = tail.line;
        *anchor_column = tail.column;
    }
    1
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_set_read_only(
    window: *mut nzed_window,
    document: u64,
    read_only: c_int,
) {
    // SAFETY: as the caller promises.
    if let Some(window) = unsafe { window.as_ref() } {
        window.update(|root, _, cx| root.set_read_only(document, read_only != 0, cx));
    }
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. `json` is a
/// NUL-terminated string or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_answer(
    window: *mut nzed_window,
    request: u64,
    json: *const c_char,
) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    // SAFETY: as the caller promises.
    let answer = unsafe { string(json) };
    // No update: this only wakes the task that waits, which runs at the next turn.
    window.state.requests.answer(request, answer);
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed.
/// `completion_triggers` is a NUL-terminated string or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_window_set_providers(
    window: *mut nzed_window,
    providers: u32,
    completion_triggers: *const c_char,
) {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return;
    };
    // SAFETY: as the caller promises.
    let triggers = unsafe { string(completion_triggers) }.unwrap_or_default();
    window.update(|root, _, cx| root.set_providers(providers, triggers, cx));
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. `source` and
/// `json` are NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_set_diagnostics(
    window: *mut nzed_window,
    document: u64,
    source: *const c_char,
    json: *const c_char,
) -> c_int {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return 0;
    };
    // SAFETY: as the caller promises.
    let (Some(source), Some(json)) = (unsafe { (string(source), string(json)) }) else {
        return 0;
    };
    window
        .update(|root, _, cx| root.set_diagnostics(document, source, &json, cx))
        .unwrap_or(false) as c_int
}

/// # Safety
/// `window` is null or came from `nzed_window_create` and was not destroyed. `json` is a
/// NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nzed_document_edit(
    window: *mut nzed_window,
    document: u64,
    json: *const c_char,
) -> c_int {
    // SAFETY: as the caller promises.
    let Some(window) = (unsafe { window.as_ref() }) else {
        return 0;
    };
    // SAFETY: as the caller promises.
    let Some(json) = (unsafe { string(json) }) else {
        return 0;
    };
    window
        .update(|root, window, cx| root.edit(document, &json, window, cx))
        .unwrap_or(false) as c_int
}
