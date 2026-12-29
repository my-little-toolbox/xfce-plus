//! Reads `.themepack` and `.theme` files into a `Theme`. Everything happens in
//! memory: nothing is written to disk.

mod images;
mod ini;
mod metrics;
mod source;

use std::path::Path;
use std::time::Duration;

use eframe::egui::{Color32, ColorImage};
use image::RgbaImage;
use xfce_plus::saver::{Kind, Program};

use crate::art::{self, mix};
use crate::demo::{self, CLASSIC};
use crate::theme::{
    Colors, DesktopIcon, Frame, POINTER_ROLES, Picture, Pointer, SOUND_EVENTS, Theme,
};
use ini::Ini;
use source::Source;

/// Below this opacity, a Windows 7 tint is practically invisible.
const MIN_TINT_ALPHA: u32 = 0x30;

const ICON_SECTIONS: [(&str, &str); 4] = [
    (
        r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\DefaultIcon",
        "DefaultValue",
    ),
    (
        r"CLSID\{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}\DefaultIcon",
        "DefaultValue",
    ),
    (
        r"CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon",
        "Empty",
    ),
    (
        r"CLSID\{59031A47-3F72-44A7-89C5-5595FE6B30EE}\DefaultIcon",
        "DefaultValue",
    ),
];
/// Windows 95/98 names of the sections that differ from the list above.
const LEGACY_NETWORK: &str = r"CLSID\{208D2C60-3AEA-1069-A2D7-08002B30309D}\DefaultIcon";
const LEGACY_DOCUMENTS: &str = r"CLSID\{450D8FBA-AD25-11D0-98A8-0800361B1103}\DefaultIcon";

/// Loads a theme. Missing or broken parts are replaced by generated ones and
/// reported in `Theme::warnings`; only an unusable archive is an error.
pub fn load(path: &Path, name: &str) -> Result<Theme, String> {
    let mut files = Source::open(path).map_err(|error| error.to_string())?;
    let source = files.read_theme().map_err(|error| error.to_string())?;
    let ini = Ini::parse(&source);
    let mut theme = Theme {
        name: name.to_owned(),
        colors: colors(&ini),
        font_directory: path
            .parent()
            .filter(|_| files.is_folder())
            .map(|folder| folder.join("Fonts")),
        ..demo::current(name)
    };

    // The metrics of Windows 7 are meaningless here, like its colors.
    if !is_aero(&ini)
        && let Some((metrics, fonts)) = metrics::read(&ini)
    {
        theme.metrics = metrics;
        theme.fonts = fonts;
    }

    if let Some(file) = ini.file(r"Control Panel\Desktop", "Wallpaper") {
        match files
            .read(&wallpaper_image(&file))
            .and_then(|bytes| images::wallpaper(&bytes))
        {
            Ok(image) => {
                theme.wallpaper = Picture {
                    file: base_name(&file),
                    image,
                }
            }
            Err(error) => {
                theme.wallpaper = plain(theme.colors.background);
                theme
                    .warnings
                    .push(format!("{}: {error}", base_name(&file)));
            }
        }
    } else {
        theme.wallpaper = plain(theme.colors.background);
    }

    for (index, icon) in DesktopIcon::ALL.into_iter().enumerate() {
        let file = icon_file(&ini, icon);
        // Icons provided by Windows itself keep the generated picture.
        let Some(file) = file else { continue };
        match files.read(&file).and_then(|bytes| images::icon(&bytes)) {
            Ok(image) => {
                theme.icons[index] = Picture {
                    file: base_name(&file),
                    image,
                }
            }
            Err(error) => theme
                .warnings
                .push(format!("{}: {error}", base_name(&file))),
        }
    }

    for (index, role) in POINTER_ROLES.iter().enumerate() {
        let Some(file) = ini.file(r"Control Panel\Cursors", role) else {
            continue;
        };
        match files.read(&file).and_then(|bytes| images::pointer(&bytes)) {
            Ok(frames) => {
                theme.pointers[index] = Pointer {
                    file: Some(base_name(&file)),
                    frames,
                }
            }
            Err(error) => theme
                .warnings
                .push(format!("{}: {error}", base_name(&file))),
        }
    }

    theme.sounds = sound_files(&ini);
    theme.screen_saver = read_screen_saver(&mut files, &ini);
    Ok(theme)
}

/// Screen saver of a theme, if it is one that can be played. The program itself is
/// the same in many themes: all the content is in a library of the same name.
/// Others change what is on the screen, and are given the wallpaper, or show the
/// pictures or the scene of the theme.
fn read_screen_saver(files: &mut Source, ini: &Ini) -> Option<Program> {
    let file = ini.file("boot", "SCRNSAVE.EXE")?;
    let (name, _) = file.rsplit_once('.')?;
    let program = match files.read(&format!("{name}.dll")) {
        Ok(data) => Program {
            kind: Kind::Scene,
            files: vec![data],
        },
        Err(_) => {
            let program = files.read(&file).ok()?;
            let kind = Program::effect(&program)?;
            if kind == Kind::Original {
                let files = vec![program];
                return Some(Program { kind, files });
            }
            let wallpaper = ini.file(r"Control Panel\Desktop", "Wallpaper");
            let names = match kind {
                Kind::Slides => {
                    let (folder, names) = Program::slides(&program)?;
                    let path = |name| format!("{folder}/{name}");
                    names.into_iter().map(path).collect()
                }
                Kind::Shapes => {
                    // The scene has the name of the folder.
                    let wallpaper = wallpaper?;
                    let (folder, _) = wallpaper.rsplit_once('/')?;
                    let name = base_name(folder);
                    let scene = format!("{folder}/{name}.scn");
                    let files = Program::scene_files(&files.read(&scene).ok()?);
                    let path = |name| format!("{folder}/{name}");
                    std::iter::once(scene)
                        .chain(files.into_iter().map(path))
                        .collect()
                }
                _ => vec![wallpaper_image(&wallpaper?)],
            };
            Program {
                kind,
                files: names
                    .iter()
                    .map(|name| files.read(name).ok())
                    .collect::<Option<_>>()?,
            }
        }
    };
    program.check().is_ok().then_some(program)
}

pub fn screen_saver(theme: &Path) -> Option<Program> {
    let mut files = Source::open(theme).ok()?;
    let ini = Ini::parse(&files.read_theme().ok()?);
    read_screen_saver(&mut files, &ini)
}

fn sound_files(ini: &Ini) -> Vec<Option<String>> {
    SOUND_EVENTS
        .iter()
        .map(|names| {
            names.iter().find_map(|name| {
                ini.file(&format!(r"AppEvents\Schemes\Apps\{name}"), "DefaultValue")
            })
        })
        .collect()
}

fn icon_file(ini: &Ini, icon: DesktopIcon) -> Option<String> {
    let (section, key) = ICON_SECTIONS[icon as usize];
    let legacy = match icon {
        DesktopIcon::Network => Some(LEGACY_NETWORK),
        DesktopIcon::Documents => Some(LEGACY_DOCUMENTS),
        _ => None,
    };
    ini.file(section, key)
        .or_else(|| ini.file(legacy?, "DefaultValue"))
}

/// Reads a file of a theme.
pub fn file(theme: &Path, file: &str) -> std::io::Result<Vec<u8>> {
    Source::open(theme)?.read(file)
}

/// Frame of a pointer, for desktops.
pub struct PointerImage {
    pub image: RgbaImage,
    pub hotspot: (u32, u32),
    /// Zero for still pointers.
    pub milliseconds: u32,
}

/// Contents of a theme at full quality, to apply it.
pub struct Assets {
    /// Extension and contents of the wallpaper file.
    pub wallpaper: Option<(String, Vec<u8>)>,
    pub tiled: bool,
    /// In `DesktopIcon::ALL` order, then the full recycle bin. Each has several
    /// sizes, or none if the theme does not change it.
    pub icons: Vec<Vec<RgbaImage>>,
    /// In `POINTER_ROLES` order, empty if the theme does not change it.
    pub pointers: Vec<Vec<PointerImage>>,
    /// WAVE files in `SOUND_EVENTS` order.
    pub sounds: Vec<Option<Vec<u8>>>,
}

/// Reads what `load` reduces for the preview. Broken parts were reported by it:
/// they are left out here.
pub fn assets(path: &Path) -> Result<Assets, String> {
    let mut files = Source::open(path).map_err(|error| error.to_string())?;
    let source = files.read_theme().map_err(|error| error.to_string())?;
    let ini = Ini::parse(&source);

    let wallpaper = ini.file(r"Control Panel\Desktop", "Wallpaper");
    let is_page = wallpaper
        .as_ref()
        .is_some_and(|file| wallpaper_image(file) != *file);
    let wallpaper = wallpaper.and_then(|file| {
        let file = wallpaper_image(&file);
        let bytes = files.read(&file).ok()?;
        let format = image::guess_format(&bytes).ok()?;
        Some(((*format.extensions_str().first()?).to_owned(), bytes))
    });
    let full_bin = ini.file(ICON_SECTIONS[DesktopIcon::RecycleBin as usize].0, "Full");
    let icons = DesktopIcon::ALL
        .into_iter()
        .map(|icon| icon_file(&ini, icon))
        .chain([full_bin])
        .map(|file| {
            file.and_then(|file| files.read(&file).ok())
                .and_then(|bytes| images::icon_sizes(&bytes).ok())
                .unwrap_or_default()
        })
        .collect();
    let pointers = POINTER_ROLES
        .iter()
        .map(|role| {
            ini.file(r"Control Panel\Cursors", role)
                .and_then(|file| files.read(&file).ok())
                .and_then(|bytes| images::pointer(&bytes).ok())
                .unwrap_or_default()
                .into_iter()
                .filter_map(pointer_image)
                .collect()
        })
        .collect();
    let sounds = sound_files(&ini)
        .into_iter()
        .map(|file| files.read(&file?).ok())
        .collect();
    Ok(Assets {
        wallpaper,
        // Web pages repeat their own background: their picture is complete.
        tiled: ini.get(r"Control Panel\Desktop", "TileWallpaper") == Some("1") && !is_page,
        icons,
        pointers,
        sounds,
    })
}

fn pointer_image(frame: Frame) -> Option<PointerImage> {
    let [width, height] = frame.image.resolution().map(|size| size as u32);
    let pixels = frame
        .image
        .pixels()
        .iter()
        .flat_map(Color32::to_srgba_unmultiplied)
        .collect();
    Some(PointerImage {
        image: RgbaImage::from_raw(width, height, pixels)?,
        hotspot: frame.hotspot,
        milliseconds: match frame.duration {
            Duration::MAX => 0,
            duration => duration.as_millis() as u32,
        },
    })
}

/// Reads only the colors of a `.theme` file.
pub fn colors_of(path: &Path) -> Option<Colors> {
    let source = std::fs::read(path).ok()?;
    Some(colors(&Ini::parse(&source)))
}

/// Web pages used as wallpapers cannot be rendered here: a picture of the page
/// is expected next to it.
fn wallpaper_image(file: &str) -> String {
    match file.rsplit_once('.') {
        Some((stem, "htm" | "html" | "HTM" | "HTML")) => format!("{stem}.png"),
        _ => file.to_owned(),
    }
}

/// True for packs made for Windows 7.
fn is_aero(ini: &Ini) -> bool {
    ini.get("VisualStyles", "Path")
        .is_some_and(|path| path.to_lowercase().ends_with(".msstyles"))
}

pub fn base_name(file: &str) -> String {
    file.rsplit('/').next().unwrap_or(file).to_owned()
}

fn plain(color: Color32) -> Picture {
    Picture {
        file: String::new(),
        image: ColorImage::filled([1, 1], color),
    }
}

fn colors(ini: &Ini) -> Colors {
    // Packs made for Windows 7 carry the default Aero colors, the same in all
    // of them. Their only specific color is the tint of the window frames.
    if is_aero(ini) {
        return ini
            .get("VisualStyles", "ColorizationColor")
            .and_then(parse_tint)
            .map_or(CLASSIC, tinted);
    }

    let color = |key: &str, default: Color32| {
        ini.get(r"Control Panel\Colors", key)
            .and_then(parse_rgb)
            .unwrap_or(default)
    };
    let c = CLASSIC;
    let active_title = color("ActiveTitle", c.active_title);
    let inactive_title = color("InactiveTitle", c.inactive_title);
    // Windows 95 themes have no gradients: use a flat title bar.
    let end = |key: &str, title_key: &str, title: Color32, default: Color32| {
        let flat = ini.get(r"Control Panel\Colors", title_key).is_some();
        color(key, if flat { title } else { default })
    };
    Colors {
        background: color("Background", c.background),
        active_title,
        gradient_active_title: end(
            "GradientActiveTitle",
            "ActiveTitle",
            active_title,
            c.gradient_active_title,
        ),
        title_text: color("TitleText", c.title_text),
        inactive_title,
        gradient_inactive_title: end(
            "GradientInactiveTitle",
            "InactiveTitle",
            inactive_title,
            c.gradient_inactive_title,
        ),
        inactive_title_text: color("InactiveTitleText", c.inactive_title_text),
        menu: color("Menu", c.menu),
        menu_text: color("MenuText", c.menu_text),
        window: color("Window", c.window),
        window_text: color("WindowText", c.window_text),
        hilight: color("Hilight", c.hilight),
        hilight_text: color("HilightText", c.hilight_text),
        gray_text: color("GrayText", c.gray_text),
        button_face: color("ButtonFace", c.button_face),
        button_text: color("ButtonText", c.button_text),
        button_hilight: color("ButtonHilight", c.button_hilight),
        button_light: color("ButtonLight", c.button_light),
        button_shadow: color("ButtonShadow", c.button_shadow),
        button_dk_shadow: color("ButtonDkShadow", c.button_dk_shadow),
        info_window: color("InfoWindow", c.info_window),
        info_text: color("InfoText", c.info_text),
    }
}

/// "255 128 0"
fn parse_rgb(value: &str) -> Option<Color32> {
    let mut channels = value.split_whitespace().map(|part| part.parse::<u8>().ok());
    Some(Color32::from_rgb(
        channels.next()??,
        channels.next()??,
        channels.next()??,
    ))
}

/// "0X87FF0004": alpha, red, green, blue. `None` when almost transparent.
fn parse_tint(value: &str) -> Option<Color32> {
    let digits = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))?;
    let argb = u32::from_str_radix(digits, 16).ok()?;
    (argb >> 24 >= MIN_TINT_ALPHA).then(|| art::rgb(argb & 0xFF_FFFF))
}

/// Classic palette whose title bars and selection follow `tint`.
fn tinted(tint: Color32) -> Colors {
    // Keep white titles readable at the bright end of the gradient.
    let mut bright = tint;
    while art::luminance(bright) > 150 {
        bright = mix(bright, Color32::BLACK, 0.1);
    }
    if art::luminance(bright) < 40 {
        bright = mix(bright, Color32::WHITE, 0.35);
    }
    let gray = art::rgb(0x808080);
    Colors {
        background: mix(bright, Color32::BLACK, 0.3),
        active_title: mix(bright, Color32::BLACK, 0.65),
        gradient_active_title: bright,
        inactive_title: mix(mix(bright, gray, 0.75), Color32::BLACK, 0.3),
        gradient_inactive_title: mix(mix(bright, gray, 0.75), Color32::WHITE, 0.25),
        hilight: mix(bright, Color32::BLACK, 0.2),
        ..CLASSIC
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_values() {
        assert_eq!(parse_rgb("255 128 0"), Some(art::rgb(0xFF8000)));
        assert_eq!(parse_rgb("255 128"), None);
        assert_eq!(parse_rgb("256 0 0"), None);
        assert_eq!(parse_tint("0X87FF0004"), Some(art::rgb(0xFF0004)));
        assert_eq!(parse_tint("0X1AEDF5F5"), None);
        assert_eq!(parse_tint("nope"), None);
    }

    #[test]
    fn genuine_colors_are_kept_and_aero_ones_replaced() {
        let section = "[Control Panel\\Colors]\nActiveTitle=1 2 3\nButtonFace=4 5 6\n";
        let genuine = colors(&Ini::parse(section.as_bytes()));
        assert_eq!(genuine.active_title, art::rgb(0x010203));
        assert_eq!(genuine.gradient_active_title, art::rgb(0x010203));
        assert_eq!(genuine.button_face, art::rgb(0x040506));

        let aero = format!("{section}[VisualStyles]\nPath=%SystemRoot%\\Aero.msstyles\n");
        assert_eq!(
            colors(&Ini::parse(aero.as_bytes())).button_face,
            CLASSIC.button_face
        );
    }

    #[test]
    fn unusable_files_are_errors() {
        let dir = std::env::temp_dir().join(format!("xfce-plus-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("broken.themepack");
        for bytes in [&b""[..], b"MSCF", b"not a cabinet at all, really not one"] {
            std::fs::write(&path, bytes).unwrap();
            assert!(load(&path, "broken").is_err());
        }
        assert!(load(&dir.join("missing.themepack"), "missing").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Checks every pack installed on this machine.
    /// Run with `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore = "depends on the themes installed by the user"]
    fn installed_packs() {
        let mut problems = 0;
        for entry in crate::library::scan(&crate::library::directory().unwrap()) {
            let start = std::time::Instant::now();
            let theme = load(&entry.path, &entry.name).expect("pack loads");
            let own_icons = theme
                .icons
                .iter()
                .filter(|icon| !icon.file.is_empty())
                .count();
            let own_pointers = theme.pointers.iter().filter(|p| p.file.is_some()).count();
            let sounds = theme.sounds.iter().flatten().count();
            println!(
                "{:22} {:4} ms, {own_icons} icons, {own_pointers} pointers, {sounds} sounds, {:?}",
                entry.name,
                start.elapsed().as_millis(),
                theme.warnings
            );
            problems += theme.warnings.len();
        }
        assert_eq!(problems, 0);
    }
}
