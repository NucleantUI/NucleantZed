//! NucleantZed's Rust side: Zed's editor, hosted in a NucleantUI view.
//!
//! GPUI runs here as an app inside another app (`runtime`), on a platform of its own
//! (`platform`) whose windows are on no screen (`window`): each frame comes out as an IOSurface
//! for the host to copy into a texture. The host reaches all of it through the C API (`ffi`,
//! `include/nzed.h`).

mod display;
pub mod ffi;
mod outbox;
pub mod platform;
mod providers;
pub mod root;
mod runtime;
mod setup;
mod slot;
pub mod window;
