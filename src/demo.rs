//! Generated content for what cannot be read yet.

use std::time::Duration;

use eframe::egui::{Color32, ColorImage};

use crate::art::{self, IconColors, mix, rgb};
use crate::theme::{
    Colors, DesktopIcon, FontSpec, FontSpecs, Frame, Metrics, POINTER_ROLES, Picture, Pointer,
    SOUND_EVENTS, Theme,
};
use crate::ui::preview;

const WIDTH: usize = preview::SIZE.0;
const HEIGHT: usize = preview::SIZE.1;

/// Windows 98 look, used for the current settings and the application itself.
pub const CLASSIC: Colors = Colors {
    background: rgb(0x1888D8),
    active_title: rgb(0x0C3C68),
    gradient_active_title: rgb(0x1C88D0),
    title_text: Color32::WHITE,
    inactive_title: rgb(0x085008),
    gradient_inactive_title: rgb(0x48B048),
    inactive_title_text: Color32::WHITE,
    menu: rgb(0xC0C0C0),
    menu_text: Color32::BLACK,
    window: Color32::WHITE,
    window_text: Color32::BLACK,
    hilight: rgb(0xE07C10),
    hilight_text: Color32::WHITE,
    gray_text: rgb(0x808080),
    button_face: rgb(0xC0C0C0),
    button_text: Color32::BLACK,
    button_hilight: Color32::WHITE,
    button_light: rgb(0xDFDFDF),
    button_shadow: rgb(0x808080),
    button_dk_shadow: Color32::BLACK,
    info_window: rgb(0xFFFFE1),
    info_text: Color32::BLACK,
};

const METRICS: Metrics = Metrics {
    caption_height: 18.0,
    caption_button_width: 16.0,
    menu_height: 17.0,
    scroll_width: 16.0,
};

fn fonts() -> FontSpecs {
    let text = FontSpec {
        family: "MS Sans Serif".to_owned(),
        height: 11,
        bold: false,
        italic: false,
    };
    FontSpecs {
        caption: FontSpec {
            family: "Tahoma".to_owned(),
            height: 12,
            bold: true,
            italic: false,
        },
        menu: text.clone(),
        message: text.clone(),
        icon: text,
    }
}

/// Placeholder for the current XFCE settings, until they can be read. Its
/// pictures also replace those that a theme does not provide.
pub fn current(name: &str) -> Theme {
    let icons = IconColors {
        body: rgb(0xC8C8C0),
        screen: rgb(0x008080),
        folder: rgb(0xF0D860),
        accent: rgb(0x4060D0),
    };
    Theme {
        name: name.to_owned(),
        colors: CLASSIC,
        metrics: METRICS,
        fonts: fonts(),
        font_directory: None,
        wallpaper: Picture {
            file: String::new(),
            image: render(tiles),
        },
        icons: DesktopIcon::ALL
            .into_iter()
            .map(|icon| Picture {
                file: String::new(),
                image: art::desktop_icon(icon, icons).to_image(),
            })
            .collect(),
        pointers: (0..POINTER_ROLES.len())
            .map(|index| Pointer {
                file: None,
                frames: vec![Frame {
                    image: art::pointer(index, Color32::WHITE, Color32::BLACK).to_image(),
                    hotspot: (0, 0),
                    duration: Duration::MAX,
                }],
            })
            .collect(),
        sounds: vec![None; SOUND_EVENTS.len()],
        screen_saver: None,
        warnings: Vec::new(),
    }
}

/// Evaluates a wallpaper and dithers it to 15 bits, for a "high color" grain.
fn render(color_at: fn(f32, f32) -> Color32) -> ColorImage {
    const BAYER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let mut pixels = Vec::with_capacity(WIDTH * HEIGHT);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let color = color_at(x as f32, y as f32);
            let threshold = BAYER[y % 4][x % 4] / 2;
            let channel = |value: u8| {
                let level = ((value as i32 + threshold) >> 3).min(31);
                (level * 255 / 31) as u8
            };
            pixels.push(Color32::from_rgb(
                channel(color.r()),
                channel(color.g()),
                channel(color.b()),
            ));
        }
    }
    ColorImage::new([WIDTH, HEIGHT], pixels)
}

/// Deterministic noise in 0..1.
pub fn noise(x: i32, y: i32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0
}

/// Blue desktop with slanted translucent tiles.
fn tiles(x: f32, y: f32) -> Color32 {
    let base = mix(rgb(0x4090D8), rgb(0x104880), (x * 0.4 + y) / 480.0);
    let (u, v) = ((x + y * 0.35) / 46.0, (y - x * 0.12) / 40.0);
    let tile = noise(u.floor() as i32, v.floor() as i32);
    let inside = (0.12..0.88).contains(&u.fract().abs()) && (0.12..0.88).contains(&v.fract().abs());
    let chance = 0.15 + 0.6 * x / WIDTH as f32;
    if inside && tile < chance {
        mix(base, Color32::WHITE, 0.08 + tile * 0.3)
    } else {
        base
    }
}
