//! Screen savers of the Plus! 95 themes. Nothing of the original programs is run.

mod dll;
mod engine;
mod explode;

pub use dll::Scene;
pub use engine::{Engine, Rect};

/// How many times pictures are enlarged on a screen of this height, in pixels.
pub fn scale(height: u32) -> u32 {
    /// The screens these pictures were made for.
    const ORIGINAL_HEIGHT: u32 = 600;
    ((height + ORIGINAL_HEIGHT / 2) / ORIGINAL_HEIGHT).max(1)
}
