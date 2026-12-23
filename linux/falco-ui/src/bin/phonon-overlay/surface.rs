//! What the overlay asks of a display server.
use crate::paint::Canvas;

/// The overlay's size on screen, before scaling: room for a draft of two
/// lines, the capsule and their shadows.
pub const WIDTH: f32 = 408.;
pub const HEIGHT: f32 = 128.;
/// From the bottom of the capsule to the bottom of the screen.
pub const MARGIN: f32 = 40.;
/// Room under the capsule for its shadow, inside the overlay.
pub const FOOT: f32 = 14.;

pub trait Surface {
    /// Pixels to a unit of the design.
    fn scale(&self) -> f32;
    /// Put the overlay on the screen, empty until something is presented.
    fn show(&mut self) -> anyhow::Result<()>;
    fn hide(&mut self) -> anyhow::Result<()>;
    fn present(&mut self, canvas: &Canvas) -> anyhow::Result<()>;
}

/// The size in pixels at *scale*.
pub fn pixels(scale: f32) -> (usize, usize) {
    (
        (WIDTH * scale).round() as usize,
        (HEIGHT * scale).round() as usize,
    )
}
