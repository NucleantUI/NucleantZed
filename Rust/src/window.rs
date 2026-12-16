//! A GPUI window that is on no screen: its frames come out as IOSurfaces, and its size, input
//! and life are whatever the host says.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    ffi::{c_char, c_void},
    rc::Rc,
    sync::Arc,
};

use futures::channel::oneshot;
use gpui::{
    AnyWindowHandle, Bounds, Capslock, DevicePixels, DispatchEventResult, GpuSpecs, KeyDownEvent,
    Modifiers, Pixels, PlatformAtlas, PlatformDisplay, PlatformInput, PlatformInputHandler,
    PlatformWindow, Point, PromptButton, PromptLevel, RequestFrameOptions, Scene, Size,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowControlArea,
    WindowVisibility, point, px,
};
use gpui_apple::metal_renderer::{Context as RendererContext, MetalRenderer};
use objc2::{
    Message,
    rc::{Retained, autoreleasepool},
};
use objc2_metal::MTLTexture;
use objc2_quartz_core::CAMetalDrawable;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

use crate::{display::NucleantDisplay, providers::Requests, slot::Slot};

/// What a window tells its host. Every function is called on the main thread.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct nzed_window_callbacks {
    /// Passed back as every callback's first argument.
    pub userdata: *mut c_void,
    /// The window has something new to show. Call `nzed_window_frame` at the next turn of the
    /// run loop. May arrive while GPUI is in the middle of an update: do nothing here but
    /// schedule that call.
    pub frame_wanted: Option<extern "C" fn(userdata: *mut c_void)>,
    /// A frame, as an `IOSurfaceRef` of `width` by `height` pixels (BGRA8). Called from inside
    /// `nzed_window_frame`. The surface is the window's again once this returns: copy it now.
    pub frame:
        Option<extern "C" fn(userdata: *mut c_void, surface: *mut c_void, width: u32, height: u32)>,
    /// A document's text changed. `version` counts its edits. Never from inside a call into
    /// the library: this and the callbacks below may call back in.
    pub document_changed: Option<extern "C" fn(userdata: *mut c_void, document: u64, version: u64)>,
    /// A document's caret moved or its selection changed: where the caret is, and where the
    /// selection it ends started. Lines and columns from 1, columns in UTF-16 units.
    pub selection_changed: Option<
        extern "C" fn(
            userdata: *mut c_void,
            document: u64,
            line: u32,
            column: u32,
            anchor_line: u32,
            anchor_column: u32,
        ),
    >,
    /// A document has a language, or another one: its name, or "" for none.
    pub language_changed:
        Option<extern "C" fn(userdata: *mut c_void, document: u64, language: *const c_char)>,
    /// The editor asks something about a range of a document: an `nzed_request`. `text` is the
    /// character that was typed, for completions one brought up, and null otherwise. Answer
    /// with `nzed_window_answer` and the same `request`, now or later.
    pub request: Option<
        extern "C" fn(
            userdata: *mut c_void,
            request: u64,
            kind: i32,
            document: u64,
            line: u32,
            column: u32,
            end_line: u32,
            end_column: u32,
            text: *const c_char,
        ),
    >,
    /// The editor stopped waiting for the answer to `request`. One that still comes is
    /// dropped.
    pub request_cancelled: Option<extern "C" fn(userdata: *mut c_void, request: u64)>,
}

/// How a window starts out.
#[derive(Clone, Copy)]
pub(crate) struct WindowConfig {
    pub size: Size<Pixels>,
    pub scale: f32,
    pub appearance: WindowAppearance,
    pub callbacks: nzed_window_callbacks,
}

/// The state a window shares between GPUI, which owns the [`NucleantWindow`], and the host,
/// which holds this through the C API.
pub(crate) struct WindowState {
    pub handle: AnyWindowHandle,
    size: Cell<Size<Pixels>>,
    scale: Cell<f32>,
    appearance: Cell<WindowAppearance>,
    /// Whether a view shows the window. While none does GPUI still lays the window out when
    /// it changes, so keys and the pointer find what is in it, but no pixel is drawn.
    shown: Cell<bool>,
    /// Whether the window has the keys.
    active: Cell<bool>,
    hovered: Cell<bool>,
    mouse_position: Cell<Point<Pixels>>,
    modifiers: Cell<Modifiers>,
    title: RefCell<String>,
    renderer: RefCell<MetalRenderer>,
    /// Makes the next frame draw even if GPUI thinks nothing changed: the host has a texture
    /// with nothing in it yet.
    force_next_frame: Cell<bool>,
    /// A frame was asked for and has not been drawn yet, so the host need not be told again.
    frame_wanted: Cell<bool>,
    /// `None` once the host has let the window go.
    host: Cell<Option<nzed_window_callbacks>>,
    /// The questions the host has not answered yet.
    pub requests: Requests,
    /// What the host answers: `NZED_PROVIDER_*`.
    providers: Cell<u32>,
    /// The characters that ask for completions when typed, besides those of a word.
    completion_triggers: RefCell<BTreeSet<String>>,

    input_handler: Slot<PlatformInputHandler>,
    request_frame: Slot<Box<dyn FnMut(RequestFrameOptions)>>,
    input: Slot<Box<dyn FnMut(PlatformInput) -> DispatchEventResult>>,
    active_status_change: Slot<Box<dyn FnMut(bool)>>,
    visibility_change: Slot<Box<dyn FnMut(WindowVisibility)>>,
    hover_status_change: Slot<Box<dyn FnMut(bool)>>,
    resize: Slot<Box<dyn FnMut(Size<Pixels>, f32)>>,
    moved: Slot<Box<dyn FnMut()>>,
    display_changed: Slot<Box<dyn FnMut()>>,
    should_close: Slot<Box<dyn FnMut() -> bool>>,
    hit_test_window_control: Slot<Box<dyn FnMut() -> Option<WindowControlArea>>>,
    close: Slot<Box<dyn FnOnce()>>,
    appearance_changed: Slot<Box<dyn FnMut()>>,
}

impl WindowState {
    pub(crate) fn new(
        handle: AnyWindowHandle,
        config: WindowConfig,
        renderer_context: RendererContext,
    ) -> anyhow::Result<Rc<Self>> {
        let mut renderer = MetalRenderer::new(renderer_context, false, false)?;
        // The window hands the renderer each frame's drawable itself, and keeps hold of it to
        // read its surface afterwards.
        renderer.set_display_link_attached(true);
        // Commit, wait until the frame's commands are scheduled, then present: the point at
        // which a drawable is normally the window server's to read is the point at which it is
        // the host's.
        renderer.set_presents_with_transaction(true);
        if let Some(layer) = renderer.layer() {
            // The host reads the drawable's surface.
            layer.setFramebufferOnly(false);
        }
        renderer.update_drawable_size(device_size(config.size, config.scale));

        Ok(Rc::new(Self {
            handle,
            size: Cell::new(config.size),
            scale: Cell::new(config.scale),
            appearance: Cell::new(config.appearance),
            shown: Cell::new(true),
            active: Cell::new(false),
            hovered: Cell::new(false),
            mouse_position: Cell::new(Point::default()),
            modifiers: Cell::new(Modifiers::default()),
            title: RefCell::new(String::new()),
            renderer: RefCell::new(renderer),
            force_next_frame: Cell::new(true),
            frame_wanted: Cell::new(false),
            host: Cell::new(Some(config.callbacks)),
            requests: Requests::default(),
            providers: Cell::new(0),
            completion_triggers: RefCell::default(),
            input_handler: Slot::default(),
            request_frame: Slot::default(),
            input: Slot::default(),
            active_status_change: Slot::default(),
            visibility_change: Slot::default(),
            hover_status_change: Slot::default(),
            resize: Slot::default(),
            moved: Slot::default(),
            display_changed: Slot::default(),
            should_close: Slot::default(),
            hit_test_window_control: Slot::default(),
            close: Slot::default(),
            appearance_changed: Slot::default(),
        }))
    }

    // MARK: The host's side. None of these may be called from inside a GPUI update: the
    // callbacks GPUI registered enter the app themselves.

    /// Tells the host a frame is wanted, once until the next frame is drawn.
    pub(crate) fn want_frame(&self) {
        if self.frame_wanted.replace(true) {
            return;
        }
        if let Some(host) = self.host.get()
            && let Some(frame_wanted) = host.frame_wanted
        {
            frame_wanted(host.userdata);
        }
    }

    /// Lets GPUI draw a frame, if it has one. The host's `frame` callback runs inside this,
    /// when the window is shown.
    pub(crate) fn frame(&self) {
        self.frame_wanted.set(false);
        // A frame nobody sees is not forced: the one after the window is shown is.
        let force = self.shown.get() && self.force_next_frame.replace(false);
        self.request_frame.with(|callback| {
            callback(RequestFrameOptions {
                require_presentation: force,
                force_render: force,
                ..Default::default()
            });
        });
    }

    pub(crate) fn set_size(&self, new_size: Size<Pixels>, scale: f32) {
        if new_size == self.size.get() && scale == self.scale.get() {
            return;
        }
        self.size.set(new_size);
        self.scale.set(scale);
        self.renderer
            .borrow_mut()
            .update_drawable_size(device_size(new_size, scale));
        self.resize.with(|callback| callback(new_size, scale));
        self.redraw();
    }

    /// The host's texture is new or was let go.
    pub(crate) fn set_shown(&self, shown: bool) {
        if self.shown.replace(shown) == shown {
            return;
        }
        self.visibility_change.with(|callback| {
            callback(if shown {
                WindowVisibility::Visible
            } else {
                WindowVisibility::Hidden
            })
        });
        if shown {
            self.redraw();
        }
    }

    /// Draws the next frame whether or not anything changed.
    pub(crate) fn redraw(&self) {
        self.force_next_frame.set(true);
        self.want_frame();
    }

    pub(crate) fn set_active(&self, active: bool) {
        if self.active.replace(active) == active {
            return;
        }
        self.active_status_change.with(|callback| callback(active));
    }

    pub(crate) fn set_appearance(&self, appearance: WindowAppearance) {
        if self.appearance.replace(appearance) == appearance {
            return;
        }
        self.appearance_changed.with(|callback| callback());
    }

    pub(crate) fn set_hovered(&self, hovered: bool) {
        if self.hovered.replace(hovered) == hovered {
            return;
        }
        self.hover_status_change.with(|callback| callback(hovered));
    }

    /// Where the pointer was last.
    pub(crate) fn pointer(&self) -> Point<Pixels> {
        self.mouse_position.get()
    }

    pub(crate) fn note_pointer(&self, position: Point<Pixels>, modifiers: Modifiers) {
        self.mouse_position.set(position);
        self.modifiers.set(modifiers);
    }

    /// Sends `input` to GPUI, and says whether anything took it.
    ///
    /// A key that nothing was bound to and that types a character is given to the focused text
    /// input, which is how typing reaches an editor. Not with command or control held: those
    /// are commands, bound or not. With option held it is: that is how a keyboard types the
    /// characters it has no key of their own for.
    pub(crate) fn dispatch(&self, input: PlatformInput) -> bool {
        let typed = match &input {
            PlatformInput::KeyDown(KeyDownEvent { keystroke, .. })
                if !keystroke.modifiers.platform && !keystroke.modifiers.control =>
            {
                keystroke.key_char.clone()
            }
            _ => None,
        };
        let result = self.input.with(|callback| callback(input));
        if let Some(result) = result
            && !result.propagate
        {
            return true;
        }
        let Some(typed) = typed else {
            return false;
        };
        self.input_handler
            .with(|handler| handler.replace_text_in_range(None, &typed))
            .is_some()
    }

    /// The host is done with the window. No callback reaches it after this.
    pub(crate) fn detach_host(&self) {
        self.host.set(None);
        self.shown.set(false);
    }

    /// The host's callbacks, while it has the window.
    pub(crate) fn host(&self) -> Option<nzed_window_callbacks> {
        self.host.get()
    }

    pub(crate) fn title(&self) -> String {
        self.title.borrow().clone()
    }

    /// Whether the host answers questions of this kind: one of `NZED_PROVIDER_*`.
    pub(crate) fn provides(&self, provider: u32) -> bool {
        self.providers.get() & provider != 0
    }

    pub(crate) fn set_providers(&self, providers: u32, completion_triggers: &str) {
        self.providers.set(providers);
        *self.completion_triggers.borrow_mut() = completion_triggers
            .chars()
            .map(|character| character.to_string())
            .collect();
    }

    /// The characters that ask for completions when typed, besides those of a word: each a
    /// string, as a buffer keeps them.
    pub(crate) fn completion_triggers(&self) -> BTreeSet<String> {
        self.completion_triggers.borrow().clone()
    }

    // MARK: GPUI's side.

    fn draw(&self, scene: &Scene) {
        let Some(host) = self.host.get() else {
            return;
        };
        if !self.shown.get() {
            return;
        }
        let mut renderer = self.renderer.borrow_mut();
        autoreleasepool(|_| {
            let Some(layer) = renderer.layer().map(|layer| layer.retain()) else {
                return;
            };
            let Some(drawable) = layer.nextDrawable() else {
                log::error!(
                    "NucleantZed: no drawable for a frame of {:?}",
                    layer.drawableSize()
                );
                return;
            };
            let texture = drawable.texture();
            drop(renderer.set_frame_drawable(Some(drawable)));
            renderer.draw(scene);
            if renderer.set_frame_drawable(None).is_some() {
                // The renderer left the drawable where it was: nothing was drawn.
                return;
            }
            let Some(surface) = texture.iosurface() else {
                log::error!("NucleantZed: a drawable's texture has no IOSurface");
                return;
            };
            if let Some(frame) = host.frame {
                frame(
                    host.userdata,
                    Retained::as_ptr(&surface).cast_mut().cast(),
                    texture.width() as u32,
                    texture.height() as u32,
                );
            }
        });
    }
}

fn device_size(size: Size<Pixels>, scale: f32) -> Size<DevicePixels> {
    Size {
        width: DevicePixels((f32::from(size.width) * scale).ceil().max(1.) as i32),
        height: DevicePixels((f32::from(size.height) * scale).ceil().max(1.) as i32),
    }
}

/// The window as GPUI holds it.
pub(crate) struct NucleantWindow(pub Rc<WindowState>);

impl HasWindowHandle for NucleantWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // There is no native window: nothing of the system's shows this one.
        Err(HandleError::Unavailable)
    }
}

impl HasDisplayHandle for NucleantWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

impl PlatformWindow for NucleantWindow {
    fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(0.)), self.0.size.get())
    }

    fn is_maximized(&self) -> bool {
        false
    }

    fn window_bounds(&self) -> WindowBounds {
        WindowBounds::Windowed(self.bounds())
    }

    fn content_size(&self) -> Size<Pixels> {
        self.0.size.get()
    }

    fn resize(&mut self, _size: Size<Pixels>) {
        // The view that shows the window sizes it.
    }

    fn scale_factor(&self) -> f32 {
        self.0.scale.get()
    }

    fn appearance(&self) -> WindowAppearance {
        self.0.appearance.get()
    }

    fn display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        Some(Rc::new(NucleantDisplay))
    }

    fn mouse_position(&self) -> Point<Pixels> {
        self.0.mouse_position.get()
    }

    fn modifiers(&self) -> Modifiers {
        self.0.modifiers.get()
    }

    fn capslock(&self) -> Capslock {
        Capslock { on: false }
    }

    fn set_input_handler(&mut self, input_handler: PlatformInputHandler) {
        self.0.input_handler.set(input_handler);
    }

    fn take_input_handler(&mut self) -> Option<PlatformInputHandler> {
        self.0.input_handler.take()
    }

    fn prompt(
        &self,
        _level: PromptLevel,
        _msg: &str,
        _detail: Option<&str>,
        _answers: &[PromptButton],
    ) -> Option<oneshot::Receiver<usize>> {
        // None has GPUI draw the prompt itself, inside the window.
        None
    }

    fn activate(&self) {}

    fn is_active(&self) -> bool {
        self.0.active.get()
    }

    fn visibility(&self) -> WindowVisibility {
        if self.0.shown.get() {
            WindowVisibility::Visible
        } else {
            WindowVisibility::Hidden
        }
    }

    fn is_hovered(&self) -> bool {
        self.0.hovered.get()
    }

    fn background_appearance(&self) -> WindowBackgroundAppearance {
        WindowBackgroundAppearance::Opaque
    }

    fn set_title(&mut self, title: &str) {
        *self.0.title.borrow_mut() = title.to_owned();
    }

    fn get_title(&self) -> String {
        self.0.title()
    }

    fn set_background_appearance(&self, _background_appearance: WindowBackgroundAppearance) {}

    fn minimize(&self) {}

    fn zoom(&self) {}

    fn toggle_fullscreen(&self) {}

    fn is_fullscreen(&self) -> bool {
        false
    }

    fn frame_waker(&self) -> Option<Rc<dyn Fn()>> {
        // Weakly: GPUI keeps the waker in the window's invalidator, which the request-frame
        // callback held in this state also holds.
        let state = Rc::downgrade(&self.0);
        Some(Rc::new(move || {
            if let Some(state) = state.upgrade() {
                state.want_frame();
            }
        }))
    }

    fn schedule_frame(&self) {
        self.0.want_frame();
    }

    fn on_request_frame(&self, callback: Box<dyn FnMut(RequestFrameOptions)>) {
        self.0.request_frame.set(callback);
    }

    fn on_input(&self, callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>) {
        self.0.input.set(callback);
    }

    fn on_active_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.0.active_status_change.set(callback);
    }

    fn on_visibility_change(&self, callback: Box<dyn FnMut(WindowVisibility)>) {
        self.0.visibility_change.set(callback);
    }

    fn on_hover_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.0.hover_status_change.set(callback);
    }

    fn on_resize(&self, callback: Box<dyn FnMut(Size<Pixels>, f32)>) {
        self.0.resize.set(callback);
    }

    fn on_moved(&self, callback: Box<dyn FnMut()>) {
        self.0.moved.set(callback);
    }

    fn on_display_changed(&self, callback: Box<dyn FnMut()>) {
        self.0.display_changed.set(callback);
    }

    fn on_should_close(&self, callback: Box<dyn FnMut() -> bool>) {
        self.0.should_close.set(callback);
    }

    fn on_hit_test_window_control(&self, callback: Box<dyn FnMut() -> Option<WindowControlArea>>) {
        self.0.hit_test_window_control.set(callback);
    }

    fn on_close(&self, callback: Box<dyn FnOnce()>) {
        self.0.close.set(callback);
    }

    fn on_appearance_changed(&self, callback: Box<dyn FnMut()>) {
        self.0.appearance_changed.set(callback);
    }

    fn draw(&self, scene: &Scene) {
        self.0.draw(scene);
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.0.renderer.borrow().sprite_atlas().clone()
    }

    fn is_subpixel_rendering_supported(&self) -> bool {
        false
    }

    fn gpu_specs(&self) -> Option<GpuSpecs> {
        None
    }

    fn update_ime_position(&self, _bounds: Bounds<Pixels>) {}
}

impl Drop for NucleantWindow {
    fn drop(&mut self) {
        // GPUI has removed the window. Its callbacks hold the app; let them go now, and not
        // when the host's handle is dropped.
        let state = &self.0;
        state.detach_host();
        state.input_handler.take();
        state.request_frame.take();
        state.input.take();
        state.active_status_change.take();
        state.visibility_change.take();
        state.hover_status_change.take();
        state.resize.take();
        state.moved.take();
        state.display_changed.take();
        state.should_close.take();
        state.hit_test_window_control.take();
        state.close.take();
        state.appearance_changed.take();
    }
}
