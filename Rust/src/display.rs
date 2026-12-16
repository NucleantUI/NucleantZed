//! The one display a hosted GPUI app has.

use std::time::Duration;

use gpui::{Bounds, DisplayId, Pixels, PlatformDisplay, point, px, size};
use uuid::Uuid;

/// A display for windows that are on no screen.
///
/// GPUI reads a display to place a window and to pace its frames. A hosted window is placed by
/// the view that shows it and paced by the host, so this is one fixed display, big enough for any
/// view.
#[derive(Debug)]
pub(crate) struct NucleantDisplay;

impl PlatformDisplay for NucleantDisplay {
    fn id(&self) -> DisplayId {
        DisplayId::new(1)
    }

    fn uuid(&self) -> anyhow::Result<Uuid> {
        Ok(Uuid::from_u128(0x6e75_636c_6561_6e74_7a65_6400_0000_0001))
    }

    fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(0.)), size(px(16384.), px(16384.)))
    }

    fn refresh_interval(&self) -> Option<Duration> {
        gpui::refresh_interval_from_hz(60.0)
    }
}
