//! What a window shows.

use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div, rgb};

/// What a window is made to show: an `nzed_content`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Content {
    /// The editor.
    Editor,
    /// Four quarters of known colours: red and green over blue and white. For checking that a
    /// frame arrives whole and the right way up.
    Quarters,
    /// One colour over the whole window, a different one each frame. For checking that no
    /// frame arrives half drawn.
    Cycle,
}

impl Content {
    pub(crate) fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Editor),
            1 => Some(Self::Quarters),
            2 => Some(Self::Cycle),
            _ => None,
        }
    }
}

/// The colours `Content::Cycle` goes through, as 0xRRGGBB.
pub const CYCLE_COLORS: [u32; 3] = [0xff0000, 0x00ff00, 0x0000ff];

/// A window's root view.
pub(crate) struct Root {
    content: Content,
    /// Frames drawn so far.
    frame: usize,
}

impl Root {
    pub(crate) fn new(content: Content) -> Self {
        Self { content, frame: 0 }
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.frame += 1;
        match self.content {
            Content::Editor => div().size_full().bg(rgb(0x1e1e1e)),
            Content::Quarters => div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .child(div().flex_1().bg(rgb(0xff0000)))
                        .child(div().flex_1().bg(rgb(0x00ff00))),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .child(div().flex_1().bg(rgb(0x0000ff)))
                        .child(div().flex_1().bg(rgb(0xffffff))),
                ),
            Content::Cycle => {
                window.request_animation_frame();
                div()
                    .size_full()
                    .bg(rgb(CYCLE_COLORS[self.frame % CYCLE_COLORS.len()]))
            }
        }
    }
}
