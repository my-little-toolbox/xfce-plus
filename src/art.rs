//! Generated pixel art: application icon, and placeholder theme icons and
//! pointers. No Microsoft artwork is distributed with the application.

use eframe::egui::{Color32, ColorImage};

use crate::theme::DesktopIcon;

const BLACK: Color32 = Color32::BLACK;
const WHITE: Color32 = Color32::WHITE;

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Linear interpolation between two opaque colors.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

/// Perceived brightness, from 0 to 255.
pub fn luminance(color: Color32) -> u32 {
    let [r, g, b, _] = color.to_array().map(u32::from);
    (r * 299 + g * 587 + b * 114) / 1000
}

pub struct Canvas {
    size: usize,
    pixels: Vec<Color32>,
}

impl Canvas {
    fn new(size: usize) -> Self {
        Self {
            size,
            pixels: vec![Color32::TRANSPARENT; size * size],
        }
    }

    fn set(&mut self, x: i32, y: i32, color: Color32) {
        let size = self.size as i32;
        if (0..size).contains(&x) && (0..size).contains(&y) {
            self.pixels[(y * size + x) as usize] = color;
        }
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color32) {
        for py in y..y + h {
            for px in x..x + w {
                self.set(px, py, color);
            }
        }
    }

    /// Outlined box with a light top left and a dark bottom right.
    fn bevel(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color32) {
        self.rect(x, y, w, h, BLACK);
        self.rect(x, y, w - 1, h - 1, mix(color, WHITE, 0.7));
        self.rect(x + 1, y + 1, w - 2, h - 2, mix(color, BLACK, 0.35));
        self.rect(x + 1, y + 1, w - 3, h - 3, color);
    }

    fn line(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), color: Color32) {
        let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            let x = x0 as f32 + (x1 - x0) as f32 * t;
            let y = y0 as f32 + (y1 - y0) as f32 * t;
            self.set(x.round() as i32, y.round() as i32, color);
        }
    }

    /// Filled polygon with an outline.
    fn polygon(&mut self, points: &[(i32, i32)], color: Color32, outline: Color32) {
        for y in 0..self.size as i32 {
            for x in 0..self.size as i32 {
                let mut inside = false;
                for (index, &(ax, ay)) in points.iter().enumerate() {
                    let (bx, by) = points[(index + 1) % points.len()];
                    if (ay > y) != (by > y) {
                        let cross = (bx - ax) as f32 * (y - ay) as f32 / (by - ay) as f32;
                        inside ^= (x as f32) < ax as f32 + cross;
                    }
                }
                if inside {
                    self.set(x, y, color);
                }
            }
        }
        for (index, &point) in points.iter().enumerate() {
            self.line(point, points[(index + 1) % points.len()], outline);
        }
    }

    pub fn to_rgba(&self) -> Vec<u8> {
        self.pixels.iter().flat_map(Color32::to_array).collect()
    }

    pub fn to_image(&self) -> ColorImage {
        ColorImage::new([self.size, self.size], self.pixels.clone())
    }
}

/// A window, a paint palette and a red "A".
pub fn app_icon() -> Canvas {
    let mut c = Canvas::new(16);
    c.rect(3, 2, 11, 12, BLACK);
    c.rect(3, 2, 10, 11, rgb(0xDFDFDF));
    c.rect(4, 5, 9, 8, WHITE);
    c.rect(4, 3, 8, 2, rgb(0x5060C0));
    c.polygon(
        &[(8, 1), (11, 0), (15, 3), (15, 6), (12, 7), (11, 4)],
        rgb(0xFFE060),
        rgb(0x908020),
    );
    c.set(11, 2, rgb(0xD02020));
    c.set(13, 3, rgb(0x2040D0));
    c.set(13, 5, rgb(0x209040));
    for shift in 0..2 {
        c.line((1 + shift, 15), (4 + shift, 7), rgb(0xC02020));
        c.line((4 + shift, 7), (7 + shift, 15), rgb(0x901010));
    }
    c.rect(3, 12, 4, 1, rgb(0xC02020));
    c
}

/// Colors of a placeholder icon set.
#[derive(Clone, Copy)]
pub struct IconColors {
    pub body: Color32,
    pub screen: Color32,
    pub folder: Color32,
    pub accent: Color32,
}

fn monitor(c: &mut Canvas, x: i32, y: i32, colors: IconColors) {
    c.bevel(x, y, 17, 14, colors.body);
    c.rect(x + 2, y + 2, 12, 9, mix(colors.body, BLACK, 0.5));
    c.rect(x + 3, y + 3, 11, 8, colors.screen);
    c.line((x + 4, y + 4), (x + 7, y + 4), WHITE);
    c.line((x + 4, y + 5), (x + 4, y + 6), WHITE);
}

pub fn desktop_icon(icon: DesktopIcon, colors: IconColors) -> Canvas {
    let mut c = Canvas::new(32);
    match icon {
        DesktopIcon::Computer => {
            monitor(&mut c, 8, 1, colors);
            c.bevel(14, 6, 7, 5, colors.accent);
            c.bevel(5, 16, 23, 7, colors.body);
            c.rect(17, 19, 8, 1, BLACK);
            c.rect(8, 19, 2, 1, rgb(0x20D020));
            let keyboard = [(5, 24), (27, 24), (24, 30), (1, 30)];
            c.polygon(&keyboard, mix(colors.body, WHITE, 0.3), BLACK);
            for (row, y) in [26, 28].into_iter().enumerate() {
                for key in 0..9 {
                    c.set(6 - row as i32 * 2 + key * 2, y, BLACK);
                }
            }
        }
        DesktopIcon::Network => {
            monitor(&mut c, 1, 1, colors);
            c.bevel(1, 15, 17, 5, colors.body);
            c.rect(3, 17, 2, 1, rgb(0x20D020));
            c.line((6, 20), (6, 28), BLACK);
            c.line((1, 28), (13, 28), mix(colors.accent, BLACK, 0.4));
            c.bevel(4, 26, 5, 5, colors.accent);
            let mut other = colors;
            other.screen = mix(colors.screen, colors.accent, 0.5);
            monitor(&mut c, 13, 11, other);
            c.bevel(13, 25, 18, 6, colors.body);
            c.rect(15, 28, 2, 1, rgb(0x20D020));
            c.rect(22, 28, 6, 1, BLACK);
        }
        DesktopIcon::RecycleBin => {
            for (x, y) in [(8, 4), (14, 1), (19, 3)] {
                c.polygon(
                    &[(x, y), (x + 6, y + 2), (x + 3, y + 7)],
                    WHITE,
                    rgb(0x808080),
                );
            }
            let light = mix(colors.body, WHITE, 0.4);
            c.polygon(&[(4, 8), (27, 8), (23, 30), (8, 30)], light, BLACK);
            c.polygon(
                &[(19, 9), (26, 9), (22, 29), (18, 29)],
                mix(colors.body, BLACK, 0.25),
                mix(colors.body, BLACK, 0.45),
            );
            c.rect(3, 7, 26, 3, BLACK);
            c.rect(4, 8, 24, 1, WHITE);
            // Three arrows in a triangle.
            let green = rgb(0x108030);
            for shift in 0..2 {
                c.line((9, 22 + shift), (12, 16 + shift), green);
                c.line((13, 16 + shift), (16, 21 + shift), green);
                c.line((10, 24 + shift), (15, 24 + shift), green);
            }
            c.rect(15, 19, 3, 2, green);
            c.rect(8, 20, 3, 2, green);
        }
        DesktopIcon::Documents => {
            let dark = mix(colors.folder, BLACK, 0.5);
            c.polygon(
                &[(3, 6), (12, 6), (14, 9), (27, 9), (27, 27), (3, 27)],
                mix(colors.folder, BLACK, 0.15),
                dark,
            );
            c.polygon(
                &[(16, 1), (28, 11), (20, 22), (7, 12)],
                WHITE,
                rgb(0x606060),
            );
            for line in 0..4 {
                let (x, y) = (15 - line * 2, 5 + line * 2);
                c.line((x, y), (x + 8, y + 6), rgb(0x3050B0));
            }
            let front = [(1, 14), (24, 14), (29, 29), (4, 29)];
            c.polygon(&front, mix(colors.folder, WHITE, 0.35), dark);
            c.line((2, 15), (23, 15), WHITE);
            c.line((4, 30), (30, 30), BLACK);
        }
    }
    c
}

/// Picture of the pointer at `index` in `theme::POINTER_ROLES`.
pub fn pointer(index: usize, fill: Color32, outline: Color32) -> Canvas {
    let mut c = Canvas::new(32);
    let arrow = [
        (1, 1),
        (1, 17),
        (5, 13),
        (8, 19),
        (10, 18),
        (7, 12),
        (12, 12),
    ];
    let glass = [
        (6, 4),
        (24, 4),
        (24, 7),
        (17, 15),
        (24, 23),
        (24, 26),
        (6, 26),
        (6, 23),
        (13, 15),
        (6, 7),
    ];
    match index {
        0 => c.polygon(&arrow, fill, outline),
        1 => {
            c.polygon(&arrow, fill, outline);
            for shift in 0..2 {
                c.line((17 + shift, 4), (19 + shift, 2), outline);
                c.line((19 + shift, 2), (22 + shift, 4), outline);
                c.line((22 + shift, 4), (19 + shift, 9), outline);
                c.rect(19, 12, 2, 2, outline);
            }
        }
        2 => {
            c.polygon(&arrow, fill, outline);
            let small = glass.map(|(x, y)| (14 + x / 2, 1 + y / 2));
            c.polygon(&small, fill, outline);
        }
        3 => {
            c.polygon(&glass, fill, outline);
            c.rect(9, 22, 13, 3, outline);
            c.rect(12, 10, 7, 2, outline);
        }
        4 => {
            c.rect(15, 4, 2, 23, outline);
            c.rect(4, 15, 23, 2, outline);
            c.rect(15, 15, 2, 2, fill);
        }
        5 => {
            c.rect(15, 6, 2, 19, outline);
            for y in [5, 25] {
                c.rect(11, y, 4, 1, outline);
                c.rect(17, y, 4, 1, outline);
            }
        }
        6 => c.polygon(&[(4, 4), (9, 6), (24, 21), (21, 24), (6, 9)], fill, outline),
        7 => {
            for y in 0..32 {
                for x in 0..32 {
                    let (dx, dy): (i32, i32) = (x - 15, y - 15);
                    let distance = ((dx * dx + dy * dy) as f32).sqrt();
                    let bar = (dx - dy).abs() <= 1 && distance < 10.0;
                    if (8.0..11.5).contains(&distance) || bar {
                        c.set(x, y, outline);
                    }
                }
            }
        }
        13 => c.polygon(
            &[
                (15, 3),
                (21, 10),
                (17, 10),
                (17, 26),
                (13, 26),
                (13, 10),
                (9, 10),
            ],
            fill,
            outline,
        ),
        _ => {
            // Double arrow pointing up and down, turned to each direction.
            let double = [
                (0, -12),
                (5, -7),
                (2, -7),
                (2, 7),
                (5, 7),
                (0, 12),
                (-5, 7),
                (-2, 7),
                (-2, -7),
                (-5, -7),
            ];
            let turns: &[f32] = match index {
                8 => &[0.0],
                9 => &[0.25],
                10 => &[-0.125],
                11 => &[0.125],
                _ => &[0.0, 0.25],
            };
            for turn in turns {
                let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
                let turned = double.map(|(x, y)| {
                    let (x, y) = (x as f32, y as f32);
                    (
                        15 + (x * cos - y * sin).round() as i32,
                        15 + (x * sin + y * cos).round() as i32,
                    )
                });
                c.polygon(&turned, fill, outline);
            }
            if index == 12 {
                c.rect(13, 13, 5, 5, fill);
            }
        }
    }
    c
}

/// Windows picks black or white icon labels depending on the desktop color.
pub fn contrast(background: Color32) -> Color32 {
    if luminance(background) > 105 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}
