//! Builds the GTK and xfwm4 theme from a template and the colors of a theme.
//!
//! The template (`assets/gtk-theme`) has three folders:
//! - `fixed`: copied as is;
//! - `text`: `{{name}}` stands for a color of `COLORS`;
//! - `recolored`: PNG pictures whose pixels hold two indices in `PALETTE` (red
//!   and green), the share of the first one (blue) and the opacity (alpha).

use std::io::{self, Cursor};
use std::path::PathBuf;

use eframe::egui::Color32;
use image::{ImageFormat, RgbaImage};
use include_dir::{Dir, File, include_dir};

use crate::art;
use crate::theme::Colors;

static TEMPLATE: Dir = include_dir!("$CARGO_MANIFEST_DIR/assets/gtk-theme");

/// Colors that pictures refer to, followed by black and white.
const PALETTE: [&str; 14] = [
    "button_face",
    "button_text",
    "window",
    "window_text",
    "hilight",
    "hilight_text",
    "button_hilight",
    "button_shadow",
    "button_dk_shadow",
    "active_title",
    "gradient_active_title",
    "title_text",
    "inactive_title",
    "inactive_title_text",
];

/// Shape of the gradient of title bars. xfwm4 cannot stretch pictures to the
/// width of each window: it crops one as wide as the screen. Above 1, colors
/// change faster on the left, so that small windows show more of them.
const GRADIENT_EASE: f32 = 1.6;

/// Names used in the template and in `.theme` files.
pub fn named(c: &Colors) -> [(&'static str, &'static str, Color32); 22] {
    [
        ("background", "Background", c.background),
        ("active_title", "ActiveTitle", c.active_title),
        (
            "gradient_active_title",
            "GradientActiveTitle",
            c.gradient_active_title,
        ),
        ("title_text", "TitleText", c.title_text),
        ("inactive_title", "InactiveTitle", c.inactive_title),
        (
            "gradient_inactive_title",
            "GradientInactiveTitle",
            c.gradient_inactive_title,
        ),
        (
            "inactive_title_text",
            "InactiveTitleText",
            c.inactive_title_text,
        ),
        ("menu", "Menu", c.menu),
        ("menu_text", "MenuText", c.menu_text),
        ("window", "Window", c.window),
        ("window_text", "WindowText", c.window_text),
        ("hilight", "Hilight", c.hilight),
        ("hilight_text", "HilightText", c.hilight_text),
        ("gray_text", "GrayText", c.gray_text),
        ("button_face", "ButtonFace", c.button_face),
        ("button_text", "ButtonText", c.button_text),
        ("button_hilight", "ButtonHilight", c.button_hilight),
        ("button_light", "ButtonLight", c.button_light),
        ("button_shadow", "ButtonShadow", c.button_shadow),
        ("button_dk_shadow", "ButtonDkShadow", c.button_dk_shadow),
        ("info_window", "InfoWindow", c.info_window),
        ("info_text", "InfoText", c.info_text),
    ]
}

fn hex(color: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
}

/// Files of the theme, relative to its folder. `width` is that of the screen.
pub fn render(colors: &Colors, width: usize) -> io::Result<Vec<(PathBuf, Vec<u8>)>> {
    let mut colors = *colors;
    // Some themes hide disabled text, relying on the relief Windows adds.
    if colors.gray_text == colors.button_face {
        colors.gray_text = colors.button_shadow;
    }
    let named = named(&colors);
    let palette: Vec<Color32> = PALETTE
        .iter()
        .filter_map(|wanted| named.iter().find(|(name, ..)| name == wanted))
        .map(|(_, _, color)| *color)
        .chain([Color32::BLACK, Color32::WHITE])
        .collect();

    let mut files = Vec::new();
    let mut sources = Vec::new();
    collect(&TEMPLATE, &mut sources);
    for file in sources {
        let mut parts = file.path().components();
        let kind = parts.next().map(|part| part.as_os_str().to_owned());
        let bytes = match kind.as_ref().and_then(|kind| kind.to_str()) {
            Some("text") => fill(file.contents_utf8().unwrap_or_default(), &named).into_bytes(),
            Some("recolored") => recolor(file.contents(), &palette)?,
            _ => file.contents().to_vec(),
        };
        files.push((parts.as_path().to_owned(), bytes));
    }
    for (state, start, end) in [
        ("active", colors.active_title, colors.gradient_active_title),
        (
            "inactive",
            colors.inactive_title,
            colors.gradient_inactive_title,
        ),
    ] {
        if start != end {
            let picture = gradient(&colors, start, end, width);
            let path = format!("xfwm4/title-3-{state}.xpm");
            files.retain(|(existing, _)| existing.as_os_str() != path.as_str());
            files.push((path.into(), picture.into_bytes()));
        }
    }
    Ok(files)
}

fn collect<'a>(directory: &'a Dir<'a>, files: &mut Vec<&'a File<'a>>) {
    files.extend(directory.files());
    for child in directory.dirs() {
        collect(child, files);
    }
}

fn fill(text: &str, named: &[(&str, &str, Color32)]) -> String {
    let mut text = text.to_owned();
    for (name, _, color) in named {
        text = text.replace(&format!("{{{{{name}}}}}"), &hex(*color));
    }
    text
}

fn recolor(template: &[u8], palette: &[Color32]) -> io::Result<Vec<u8>> {
    let mut picture: RgbaImage = image::load_from_memory_with_format(template, ImageFormat::Png)
        .map_err(io::Error::other)?
        .into_rgba8();
    for pixel in picture.pixels_mut() {
        let [first, second, share, opacity] = pixel.0;
        if opacity == 0 {
            continue;
        }
        let color = |index: u8| palette.get(index as usize).copied().unwrap_or_default();
        let mixed = art::mix(color(second), color(first), f32::from(share) / 255.0);
        pixel.0 = [mixed.r(), mixed.g(), mixed.b(), opacity];
    }
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(bytes.into_inner())
}

/// Title bar, 24 pixels high.
fn gradient(colors: &Colors, start: Color32, end: Color32, width: usize) -> String {
    use std::fmt::Write;

    const STEPS: usize = 256;
    // Two letters: "aa" to "pp".
    let key = |step: usize| {
        [step / 16, step % 16]
            .map(|digit| char::from(b'a' + digit as u8))
            .iter()
            .collect::<String>()
    };
    let mut picture = format!(
        "/* XPM */\nstatic char * title_xpm[] = {{\n\"{width} 24 {} 2\",\n",
        STEPS + 2
    );
    let _ = writeln!(picture, "\"++ c {}\",", hex(colors.button_hilight));
    let _ = writeln!(picture, "\"@@ c {}\",", hex(colors.button_face));
    for step in 0..STEPS {
        let color = art::mix(start, end, step as f32 / (STEPS - 1) as f32);
        let _ = writeln!(picture, "\"{} c {}\",", key(step), hex(color));
    }
    let row: String = (0..width)
        .map(|x| {
            let left = 1.0 - x as f32 / width as f32;
            key(((1.0 - left.powf(GRADIENT_EASE)) * (STEPS - 1) as f32).round() as usize)
        })
        .collect();
    let rows: Vec<String> = (0..24)
        .map(|y| match y {
            1 => "++".repeat(width),
            0 | 2 | 3 | 22 | 23 => "@@".repeat(width),
            _ => row.clone(),
        })
        .map(|row| format!("\"{row}\""))
        .collect();
    picture + &rows.join(",\n") + "};\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::CLASSIC;

    #[test]
    fn every_placeholder_is_replaced() {
        let files = render(&CLASSIC, 1920).unwrap();
        assert!(files.len() > 250);
        for (path, bytes) in files {
            if let Ok(text) = std::str::from_utf8(&bytes) {
                assert!(!text.contains("{{"), "{}", path.display());
            }
        }
    }

    #[test]
    fn pictures_use_the_theme_colors() {
        let colors = Colors {
            button_face: Color32::from_rgb(1, 2, 3),
            ..CLASSIC
        };
        let files = render(&colors, 1920).unwrap();
        let (_, bytes) = files
            .iter()
            .find(|(path, _)| path.ends_with("gtk-3.0/assets/scrollbar_button.png"))
            .unwrap();
        let picture = image::load_from_memory(bytes).unwrap().into_rgba8();
        assert!(picture.pixels().any(|pixel| pixel.0 == [1, 2, 3, 255]));
    }

    #[test]
    fn template_indices_are_valid() {
        let mut files = Vec::new();
        collect(TEMPLATE.get_dir("recolored").unwrap(), &mut files);
        assert!(!files.is_empty());
        for file in files {
            let picture = image::load_from_memory(file.contents()).unwrap();
            for pixel in picture.into_rgba8().pixels().filter(|pixel| pixel.0[3] > 0) {
                assert!((pixel.0[0] as usize) < PALETTE.len() + 2);
                assert!((pixel.0[1] as usize) < PALETTE.len() + 2);
            }
        }
    }
}
