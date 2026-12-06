//! The one GPUI app a process has, started on first use and entered from the host's run loop.

use std::{cell::RefCell, rc::Rc};

use gpui::{Application, ApplicationHandle, QuitMode};
use objc2::MainThreadMarker;

use crate::platform::{NucleantPlatform, PlatformState, nzed_runtime_callbacks};

/// GPUI, running. Held in a main-thread static from `start` to the end of the process.
pub(crate) struct Runtime {
    /// The way into GPUI. Entering it twice at once is a panic: see `nzed.h`.
    pub app: ApplicationHandle,
    pub platform: Rc<PlatformState>,
}

thread_local! {
    static RUNTIME: RefCell<Option<Rc<Runtime>>> = const { RefCell::new(None) };
}

/// Starts GPUI if it has not been started, and says whether it is running.
pub(crate) fn start(host: nzed_runtime_callbacks) -> bool {
    if MainThreadMarker::new().is_none() {
        log::error!("NucleantZed: the runtime starts on the main thread");
        return false;
    }
    if get().is_some() {
        return true;
    }
    let platform = NucleantPlatform::new(host);
    let state = platform.0.clone();
    let app = Application::with_platform(Rc::new(platform))
        .with_assets(assets::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run_embedded(crate::setup::init);
    RUNTIME.with(|runtime| {
        *runtime.borrow_mut() = Some(Rc::new(Runtime {
            app,
            platform: state,
        }));
    });
    true
}

/// The runtime, on the main thread, once started.
pub(crate) fn get() -> Option<Rc<Runtime>> {
    RUNTIME.with(|runtime| runtime.borrow().clone())
}
