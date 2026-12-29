//! Theme model. Names follow the sections of Windows `.theme` files.

use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{Color32, ColorImage};
use xfce_plus::saver::Program;

/// `[Control Panel\Colors]`
#[derive(Clone, Copy, PartialEq)]
pub struct Colors {
    pub background: Color32,
    pub active_title: Color32,
    pub gradient_active_title: Color32,
    pub title_text: Color32,
    pub inactive_title: Color32,
    pub gradient_inactive_title: Color32,
    pub inactive_title_text: Color32,
    pub menu: Color32,
    pub menu_text: Color32,
    pub window: Color32,
    pub window_text: Color32,
    pub hilight: Color32,
    pub hilight_text: Color32,
    pub gray_text: Color32,
    pub button_face: Color32,
    pub button_text: Color32,
    pub button_hilight: Color32,
    pub button_light: Color32,
    pub button_shadow: Color32,
    pub button_dk_shadow: Color32,
    pub info_window: Color32,
    pub info_text: Color32,
}

/// `[Metrics]`, in pixels.
#[derive(Clone, Copy)]
pub struct Metrics {
    pub caption_height: f32,
    pub caption_button_width: f32,
    pub menu_height: f32,
    pub scroll_width: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Sans,
    SansBold,
    CondensedBold,
    Serif,
    SerifBold,
    /// Font of a theme, numbered by the text renderer.
    Theme(usize),
}

/// Font named by a theme, which may not be installed.
#[derive(Clone, PartialEq)]
pub struct FontSpec {
    pub family: String,
    /// Height of the em square in pixels.
    pub height: u32,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Clone)]
pub struct FontSpecs {
    pub caption: FontSpec,
    pub menu: FontSpec,
    pub message: FontSpec,
    pub icon: FontSpec,
}

/// A face at a pixel size. Width and height differ to match the proportions of
/// the narrow Windows bitmap fonts.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font {
    pub face: Face,
    pub width: u32,
    pub height: u32,
}

impl Font {
    pub const fn new(face: Face, width: u32, height: u32) -> Self {
        Self {
            face,
            width,
            height,
        }
    }
}

/// Stand-in for "MS Sans Serif" 8 pt, slightly larger to stay readable on
/// modern screens.
pub const UI_FONT: Font = Font::new(Face::Sans, 13, 13);
/// Stand-in for "Tahoma" bold 8 pt.
pub const CAPTION_FONT: Font = Font::new(Face::CondensedBold, 13, 13);

/// Usable fonts closest to `FontSpecs`.
#[derive(Clone, Copy)]
pub struct Fonts {
    pub caption: Font,
    pub menu: Font,
    pub message: Font,
    pub icon: Font,
}

#[derive(Clone, Copy)]
pub enum DesktopIcon {
    Computer,
    Network,
    RecycleBin,
    Documents,
}

impl DesktopIcon {
    pub const ALL: [Self; 4] = [
        Self::Computer,
        Self::Network,
        Self::RecycleBin,
        Self::Documents,
    ];
}

/// Keys of `[Control Panel\Cursors]`.
pub const POINTER_ROLES: [&str; 14] = [
    "Arrow",
    "Help",
    "AppStarting",
    "Wait",
    "Crosshair",
    "IBeam",
    "NWPen",
    "No",
    "SizeNS",
    "SizeWE",
    "SizeNWSE",
    "SizeNESW",
    "SizeAll",
    "UpArrow",
];

/// Keys of `[AppEvents\Schemes\Apps\...]`, with their name in newer versions.
pub const SOUND_EVENTS: [&[&str]; 17] = [
    &[r".Default\SystemStart", r".Default\WindowsLogon"],
    &[r".Default\SystemExit"],
    &[r".Default\.Default"],
    &[r".Default\SystemAsterisk"],
    &[r".Default\SystemExclamation"],
    &[r".Default\SystemQuestion"],
    &[r".Default\SystemHand"],
    &[r".Default\AppGPFault"],
    &[r"Explorer\EmptyRecycleBin"],
    &[r".Default\Maximize"],
    &[r".Default\Minimize"],
    &[r".Default\RestoreUp"],
    &[r".Default\RestoreDown"],
    &[r".Default\MenuPopup"],
    &[r".Default\MenuCommand"],
    &[r".Default\Open"],
    &[r".Default\Close"],
];

/// An image and the name of the file it comes from, empty when generated.
pub struct Picture {
    pub file: String,
    pub image: ColorImage,
}

/// Step of an animation.
pub struct Frame {
    pub image: ColorImage,
    /// Pixel that points.
    pub hotspot: (u32, u32),
    pub duration: Duration,
}

pub struct Pointer {
    /// `None` when generated.
    pub file: Option<String>,
    /// At least one.
    pub frames: Vec<Frame>,
}

pub struct Theme {
    pub name: String,
    pub colors: Colors,
    pub metrics: Metrics,
    pub fonts: FontSpecs,
    /// Folder of the font files that come with the theme, if any.
    pub font_directory: Option<PathBuf>,
    pub wallpaper: Picture,
    /// In `DesktopIcon::ALL` order.
    pub icons: Vec<Picture>,
    /// In `POINTER_ROLES` order.
    pub pointers: Vec<Pointer>,
    /// Files inside the theme, in `SOUND_EVENTS` order. `None` when the event is silent.
    pub sounds: Vec<Option<String>>,
    /// If it is one that can be played.
    pub screen_saver: Option<Program>,
    /// Parts that could not be loaded.
    pub warnings: Vec<String>,
}
