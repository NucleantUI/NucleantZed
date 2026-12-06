//! A GPUI platform for an app that lives inside another app: the run loop, the menus and the
//! screen are the host's, and the windows are textures the host shows.

use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString, OsString, c_char, c_void},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use anyhow::anyhow;
use futures::channel::oneshot;
use gpui::{
    Action, ActivityGuard, AnyWindowHandle, BackgroundExecutor, ClipboardItem, CursorStyle,
    DummyKeyboardMapper, ForegroundExecutor, Keymap, Menu, MenuItem, OperatingSystem,
    PathPromptOptions, Platform, PlatformDisplay, PlatformInfo, PlatformKeyboardLayout,
    PlatformKeyboardMapper, PlatformTarget, PlatformTextSystem, PlatformWindow, PowerMode, Task,
    ThermalState, WindowAppearance, WindowParams,
};
use gpui_apple::{
    AppleDispatcher, AppleTextSystem, metal_renderer::Context as RendererContext, process_info,
};

use crate::{
    display::NucleantDisplay,
    slot::Slot,
    window::{NucleantWindow, WindowConfig, WindowState},
};

/// What the runtime asks of its host. Every function is called on the main thread, and may be
/// called while GPUI is in the middle of an update: none may call back into this library.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct nzed_runtime_callbacks {
    /// Passed back as every callback's first argument.
    pub userdata: *mut c_void,
    /// Show the pointer as `style`: an `nzed_cursor_style`.
    pub set_cursor: Option<extern "C" fn(userdata: *mut c_void, style: i32)>,
    /// Open `url` in whatever the system opens it with.
    pub open_url: Option<extern "C" fn(userdata: *mut c_void, url: *const c_char)>,
    /// Put `text` on the system's clipboard.
    pub write_clipboard: Option<extern "C" fn(userdata: *mut c_void, text: *const c_char)>,
    /// The clipboard's text, as a string made with `malloc` that the library frees, or null
    /// when it holds none.
    pub read_clipboard: Option<extern "C" fn(userdata: *mut c_void) -> *mut c_char>,
}

pub(crate) struct NucleantPlatform(pub Rc<PlatformState>);

pub(crate) struct PlatformState {
    background_executor: BackgroundExecutor,
    foreground_executor: ForegroundExecutor,
    text_system: Arc<dyn PlatformTextSystem>,
    /// The renderers' pool of instance buffers, shared by every window.
    renderer_context: RendererContext,
    host: nzed_runtime_callbacks,
    /// What the next window GPUI opens starts out as. Set just before asking GPUI for one.
    next_window: Cell<Option<WindowConfig>>,
    /// The state of the window GPUI opened last, for whoever asked for it to collect.
    opened_window: RefCell<Option<Rc<WindowState>>>,
    /// The window that has the keys.
    active_window: Cell<Option<AnyWindowHandle>>,
    appearance: Cell<WindowAppearance>,
    /// The last thing copied here, with what GPUI attached to it. The system's clipboard keeps
    /// only its text.
    last_copied: RefCell<Option<ClipboardItem>>,
    cursor_style: Cell<CursorStyle>,
    quit: Slot<Box<dyn FnMut() -> bool>>,
}

impl NucleantPlatform {
    pub(crate) fn new(host: nzed_runtime_callbacks) -> Self {
        let dispatcher = Arc::new(AppleDispatcher::new());
        Self(Rc::new(PlatformState {
            background_executor: BackgroundExecutor::new(dispatcher.clone()),
            foreground_executor: ForegroundExecutor::new(dispatcher),
            text_system: Arc::new(AppleTextSystem::new()),
            renderer_context: RendererContext::default(),
            host,
            next_window: Cell::new(None),
            opened_window: RefCell::new(None),
            active_window: Cell::new(None),
            appearance: Cell::new(WindowAppearance::Dark),
            last_copied: RefCell::new(None),
            cursor_style: Cell::new(CursorStyle::Arrow),
            quit: Slot::default(),
        }))
    }
}

impl PlatformState {
    /// The window GPUI opens next starts out as `config`.
    pub(crate) fn prepare_window(&self, config: WindowConfig) {
        self.next_window.set(Some(config));
    }

    /// The state of the window GPUI is opening: for its root view, which is built before the
    /// one who asked for the window can collect it.
    pub(crate) fn opened_window(&self) -> Option<Rc<WindowState>> {
        self.opened_window.borrow().clone()
    }

    /// The state of the window GPUI opened since `prepare_window`.
    pub(crate) fn take_opened_window(&self) -> Option<Rc<WindowState>> {
        self.opened_window.borrow_mut().take()
    }

    pub(crate) fn set_active_window(&self, window: Option<AnyWindowHandle>) {
        self.active_window.set(window);
    }

    pub(crate) fn window_closed(&self, window: AnyWindowHandle) {
        if self.active_window.get() == Some(window) {
            self.active_window.set(None);
        }
    }

    pub(crate) fn set_appearance(&self, appearance: WindowAppearance) {
        self.appearance.set(appearance);
    }

    pub(crate) fn appearance(&self) -> WindowAppearance {
        self.appearance.get()
    }

    /// The host is quitting: GPUI's quit observers get their turn.
    pub(crate) fn host_will_quit(&self) {
        self.quit.with(|callback| callback());
    }
}

struct NucleantKeyboardLayout;

impl PlatformKeyboardLayout for NucleantKeyboardLayout {
    fn id(&self) -> &str {
        "nucleant"
    }

    fn name(&self) -> &str {
        "Host"
    }
}

impl Platform for NucleantPlatform {
    fn platform_info(&self) -> PlatformInfo {
        PlatformInfo {
            os: if cfg!(target_os = "ios") {
                OperatingSystem::Ios
            } else {
                OperatingSystem::Mac
            },
            target: PlatformTarget::Native,
        }
    }

    fn background_executor(&self) -> BackgroundExecutor {
        self.0.background_executor.clone()
    }

    fn foreground_executor(&self) -> ForegroundExecutor {
        self.0.foreground_executor.clone()
    }

    fn text_system(&self) -> Arc<dyn PlatformTextSystem> {
        self.0.text_system.clone()
    }

    fn run(&self, on_finish_launching: Box<dyn 'static + FnOnce()>) {
        // The run loop is the host's, and it is already running.
        on_finish_launching();
    }

    fn quit(&self) {
        // The host decides when it quits.
    }

    fn restart(&self, _binary_path: Option<PathBuf>, _arguments: Vec<OsString>) {}

    fn activate(&self, _ignoring_other_apps: bool) {}

    fn hide(&self) {}

    fn hide_other_apps(&self) {}

    fn unhide_other_apps(&self) {}

    fn displays(&self) -> Vec<Rc<dyn PlatformDisplay>> {
        vec![Rc::new(NucleantDisplay)]
    }

    fn primary_display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(Rc::new(NucleantDisplay))
    }

    fn on_displays_changed(&self, _callback: Box<dyn FnMut()>) {}

    fn active_window(&self) -> Option<AnyWindowHandle> {
        self.0.active_window.get()
    }

    fn open_window(
        &self,
        handle: AnyWindowHandle,
        options: WindowParams,
    ) -> anyhow::Result<Box<dyn PlatformWindow>> {
        let config = self.0.next_window.take().unwrap_or(WindowConfig {
            size: options.bounds.size,
            scale: 1.,
            appearance: self.0.appearance.get(),
            callbacks: crate::window::nzed_window_callbacks {
                userdata: std::ptr::null_mut(),
                frame_wanted: None,
                frame: None,
                document_changed: None,
                selection_changed: None,
                language_changed: None,
                request: None,
                request_cancelled: None,
            },
        });
        let state = WindowState::new(handle, config, self.0.renderer_context.clone())?;
        *self.0.opened_window.borrow_mut() = Some(state.clone());
        Ok(Box::new(NucleantWindow(state)))
    }

    fn window_appearance(&self) -> WindowAppearance {
        self.0.appearance.get()
    }

    fn open_url(&self, url: &str) {
        if let Some(open_url) = self.0.host.open_url
            && let Ok(url) = CString::new(url)
        {
            open_url(self.0.host.userdata, url.as_ptr());
        }
    }

    fn on_open_urls(&self, _callback: Box<dyn FnMut(Vec<String>)>) {}

    fn register_url_scheme(&self, _url: &str) -> Task<anyhow::Result<()>> {
        Task::ready(Ok(()))
    }

    fn prompt_for_paths(
        &self,
        _options: PathPromptOptions,
    ) -> oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
        let (sender, receiver) = oneshot::channel();
        sender
            .send(Err(anyhow!("a hosted editor has no file dialogs")))
            .ok();
        receiver
    }

    fn prompt_for_new_path(
        &self,
        _directory: &Path,
        _suggested_name: Option<&str>,
    ) -> oneshot::Receiver<anyhow::Result<Option<PathBuf>>> {
        let (sender, receiver) = oneshot::channel();
        sender
            .send(Err(anyhow!("a hosted editor has no file dialogs")))
            .ok();
        receiver
    }

    fn can_select_mixed_files_and_dirs(&self) -> bool {
        false
    }

    fn reveal_path(&self, _path: &Path) {}

    fn open_with_system(&self, _path: &Path) {}

    fn on_quit(&self, callback: Box<dyn FnMut() -> bool>) {
        self.0.quit.set(callback);
    }

    fn on_reopen(&self, _callback: Box<dyn FnMut()>) {}

    fn on_system_sleep(&self, _callback: Box<dyn FnMut()>) {}

    fn on_system_wake(&self, _callback: Box<dyn FnMut()>) {}

    fn set_menus(&self, _menus: Vec<Menu>, _keymap: &Keymap) {}

    fn set_dock_menu(&self, _menu: Vec<MenuItem>, _keymap: &Keymap) {}

    fn on_app_menu_action(&self, _callback: Box<dyn FnMut(&dyn Action)>) {}

    fn on_will_open_app_menu(&self, _callback: Box<dyn FnMut()>) {}

    fn on_validate_app_menu_command(&self, _callback: Box<dyn FnMut(&dyn Action) -> bool>) {}

    fn thermal_state(&self) -> ThermalState {
        process_info::thermal_state()
    }

    fn on_thermal_state_change(&self, _callback: Box<dyn FnMut()>) {}

    fn prevent_idle_sleep(&self, _reason: &str) -> Task<anyhow::Result<ActivityGuard>> {
        Task::ready(Err(anyhow!(
            "a hosted editor does not keep the system awake"
        )))
    }

    fn power_mode(&self) -> PowerMode {
        process_info::power_mode()
    }

    fn app_path(&self) -> anyhow::Result<PathBuf> {
        Ok(std::env::current_exe()?)
    }

    fn path_for_auxiliary_executable(&self, name: &str) -> anyhow::Result<PathBuf> {
        Err(anyhow!("a hosted editor has no executable named {name}"))
    }

    fn set_cursor_style(&self, style: CursorStyle) {
        if self.0.cursor_style.replace(style) == style {
            return;
        }
        if let Some(set_cursor) = self.0.host.set_cursor {
            set_cursor(self.0.host.userdata, cursor_style_code(style));
        }
    }

    fn hide_cursor_until_mouse_moves(&self) {}

    fn is_cursor_visible(&self) -> bool {
        true
    }

    fn should_auto_hide_scrollbars(&self) -> bool {
        true
    }

    fn read_from_clipboard(&self) -> Option<ClipboardItem> {
        let read_clipboard = self.0.host.read_clipboard?;
        let pointer = read_clipboard(self.0.host.userdata);
        if pointer.is_null() {
            return None;
        }
        // SAFETY: the host returns a NUL-terminated string it made with `malloc` and gives up.
        let text = unsafe {
            let text = CStr::from_ptr(pointer).to_string_lossy().into_owned();
            free(pointer.cast());
            text
        };
        // What was copied here comes back with everything GPUI attached to it, as long as the
        // clipboard still holds it.
        if let Some(copied) = self.0.last_copied.borrow().as_ref()
            && copied.text().as_deref() == Some(text.as_str())
        {
            return Some(copied.clone());
        }
        Some(ClipboardItem::new_string(text))
    }

    fn write_to_clipboard(&self, item: ClipboardItem) {
        if let Some(write_clipboard) = self.0.host.write_clipboard
            && let Some(text) = item.text()
            && let Ok(text) = CString::new(text)
        {
            write_clipboard(self.0.host.userdata, text.as_ptr());
        }
        *self.0.last_copied.borrow_mut() = Some(item);
    }

    #[cfg(target_os = "macos")]
    fn read_from_find_pasteboard(&self) -> Option<ClipboardItem> {
        None
    }

    #[cfg(target_os = "macos")]
    fn write_to_find_pasteboard(&self, _item: ClipboardItem) {}

    fn write_credentials(
        &self,
        _url: &str,
        _username: &str,
        _password: &[u8],
    ) -> Task<anyhow::Result<()>> {
        Task::ready(Err(anyhow!("a hosted editor keeps no credentials")))
    }

    fn read_credentials(&self, _url: &str) -> Task<anyhow::Result<Option<(String, Vec<u8>)>>> {
        Task::ready(Ok(None))
    }

    fn delete_credentials(&self, _url: &str) -> Task<anyhow::Result<()>> {
        Task::ready(Ok(()))
    }

    fn keyboard_layout(&self) -> Box<dyn PlatformKeyboardLayout> {
        Box::new(NucleantKeyboardLayout)
    }

    fn keyboard_mapper(&self) -> Rc<dyn PlatformKeyboardMapper> {
        Rc::new(DummyKeyboardMapper)
    }

    fn on_keyboard_layout_change(&self, _callback: Box<dyn FnMut()>) {}
}

unsafe extern "C" {
    fn free(pointer: *mut c_void);
}

/// `nzed_cursor_style`, as `nzed.h` has it.
fn cursor_style_code(style: CursorStyle) -> i32 {
    match style {
        CursorStyle::Arrow => 0,
        CursorStyle::IBeam | CursorStyle::IBeamCursorForVerticalLayout => 1,
        CursorStyle::Crosshair => 2,
        CursorStyle::ClosedHand => 3,
        CursorStyle::OpenHand => 4,
        CursorStyle::PointingHand => 5,
        CursorStyle::ResizeLeft => 6,
        CursorStyle::ResizeRight => 7,
        CursorStyle::ResizeLeftRight | CursorStyle::ResizeColumn => 8,
        CursorStyle::ResizeUp => 9,
        CursorStyle::ResizeDown => 10,
        CursorStyle::ResizeUpDown | CursorStyle::ResizeRow => 11,
        CursorStyle::OperationNotAllowed => 12,
        _ => 0,
    }
}
