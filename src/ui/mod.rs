//! Windows 98 look and feel on top of egui.

pub mod dialogs;
pub mod preview;
pub mod text;
pub mod widgets;

use eframe::egui::{Pos2, Rect, Vec2};

/// Rectangle from a position relative to `origin` and a size.
pub fn rect_at(origin: Pos2, x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::from_min_size(origin + Vec2::new(x, y), Vec2::new(width, height))
}
