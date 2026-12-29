//! Smooth text, rendered by FreeType from system fonts and those of themes.
//!
//! Strings are rasterized here rather than by egui, to use any font file at
//! the exact pixel sizes of the layout, and cached as textures.

use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;

use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use freetype::face::{LoadFlag, StyleFlag};
use freetype::{RenderMode, Vector};

use crate::theme::{Face, Font, FontSpec, FontSpecs, Fonts};

/// Rendered strings kept before the cache is flushed.
const CACHE_LIMIT: usize = 512;

struct Rendered {
    texture: Option<TextureHandle>,
    /// Bitmap offset from the pen position on the baseline, in physical pixels.
    offset: Vec2,
    size: Vec2,
    advance: f32,
}

/// Font file supplied with a theme.
struct FontFile {
    path: PathBuf,
    family: String,
    bold: bool,
    italic: bool,
}

fn font_files(library: &freetype::Library, directory: &Path) -> Vec<FontFile> {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| {
            let path = file.path();
            let face = library.new_face(&path, 0).ok()?;
            Some(FontFile {
                family: face.family_name()?,
                bold: face.style_flags().contains(StyleFlag::BOLD),
                italic: face.style_flags().contains(StyleFlag::ITALIC),
                path,
            })
        })
        .collect()
}

struct ThemeFace {
    family: String,
    bold: bool,
    italic: bool,
    /// File of the theme, or `None` for a font of the system.
    file: Option<PathBuf>,
    face: freetype::Face,
    /// Thickens a regular face standing for a missing bold one.
    embolden: bool,
}

pub struct TextRenderer {
    library: freetype::Library,
    faces: HashMap<Face, freetype::Face>,
    theme_faces: RefCell<Vec<ThemeFace>>,
    cache: RefCell<HashMap<(String, Font, u32), Rendered>>,
}

/// Asks fontconfig for the installed font closest to a Windows one. Fontconfig
/// always answers with some font, so missing families degrade gracefully.
fn system_font(face: Face) -> Result<(String, isize), Box<dyn Error + Send + Sync>> {
    match_font(match face {
        Face::Sans | Face::Theme(_) => "Liberation Sans,Arimo,Arial,Nimbus Sans,sans-serif",
        Face::SansBold => "Liberation Sans,Arimo,Arial,Nimbus Sans,sans-serif:bold",
        Face::CondensedBold => "Tahoma,DejaVu Sans Condensed,DejaVu Sans,Verdana,sans-serif:bold",
        Face::Serif => "Liberation Serif,Tinos,Times New Roman,serif",
        Face::SerifBold => "Liberation Serif,Tinos,Times New Roman,serif:bold",
    })
}

fn match_font(pattern: &str) -> Result<(String, isize), Box<dyn Error + Send + Sync>> {
    let pattern = format!("{pattern}:scalable=true");
    let output = Command::new("fc-match")
        .args(["--format", "%{index}\n%{file}", &pattern])
        .output()
        .map_err(|error| format!("cannot run fc-match (fontconfig): {error}"))?;
    let answer = String::from_utf8(output.stdout)?;
    let (index, file) = answer
        .split_once('\n')
        .ok_or("fontconfig found no usable font")?;
    // The high bits select a named instance of a variable font.
    Ok((file.to_owned(), index.parse()?))
}

impl TextRenderer {
    pub fn new() -> Result<Self, Box<dyn Error + Send + Sync>> {
        let library = freetype::Library::init()?;
        let mut faces = HashMap::new();
        for face in [
            Face::Sans,
            Face::SansBold,
            Face::CondensedBold,
            Face::Serif,
            Face::SerifBold,
        ] {
            let (file, index) = system_font(face)?;
            let loaded = library
                .new_face(&file, index)
                .map_err(|error| format!("cannot load {file}: {error}"))?;
            faces.insert(face, loaded);
        }
        Ok(Self {
            library,
            theme_faces: RefCell::default(),
            faces,
            cache: RefCell::default(),
        })
    }

    /// Finds the fonts of a theme: among the files in `directory`, or the
    /// closest ones on the system.
    pub fn resolve(&self, specs: &FontSpecs, directory: Option<&Path>) -> Fonts {
        let files = directory
            .map(|directory| font_files(&self.library, directory))
            .unwrap_or_default();
        Fonts {
            caption: self.resolve_font(&specs.caption, &files),
            menu: self.resolve_font(&specs.menu, &files),
            message: self.resolve_font(&specs.message, &files),
            icon: self.resolve_font(&specs.icon, &files),
        }
    }

    fn resolve_font(&self, spec: &FontSpec, files: &[FontFile]) -> Font {
        // Bitmap fonts of Windows, which look larger than their nominal size.
        if matches!(spec.family.as_str(), "" | "MS Sans Serif" | "System") {
            return if spec.bold {
                Font::new(Face::SansBold, spec.height + 1, spec.height + 1)
            } else {
                Font::new(Face::Sans, spec.height + 1, spec.height + 1)
            };
        }
        let file = files
            .iter()
            .filter(|file| file.family.eq_ignore_ascii_case(&spec.family))
            .min_by_key(|file| (file.italic != spec.italic, file.bold != spec.bold))
            .map(|file| file.path.clone());
        if file.is_none() && spec.family == "Tahoma" && spec.bold {
            return Font::new(Face::CondensedBold, spec.height, spec.height);
        }
        let mut faces = self.theme_faces.borrow_mut();
        let known = faces.iter().position(|face| {
            (&face.family, face.bold, face.italic, &face.file)
                == (&spec.family, spec.bold, spec.italic, &file)
        });
        let index = known.or_else(|| {
            faces.push(self.load_theme_face(spec, file)?);
            Some(faces.len() - 1)
        });
        let face = index.map_or(Face::Sans, Face::Theme);
        Font::new(face, spec.height, spec.height)
    }

    fn load_theme_face(&self, spec: &FontSpec, file: Option<PathBuf>) -> Option<ThemeFace> {
        let face = match &file {
            Some(path) => self.library.new_face(path, 0).ok()?,
            None => {
                // Keep the punctuation of fontconfig patterns out of the name.
                let family: String = spec
                    .family
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == ' ')
                    .collect();
                let bold = if spec.bold { ":bold" } else { "" };
                let italic = if spec.italic { ":italic" } else { "" };
                let (path, index) = match_font(&format!("{family}{bold}{italic}")).ok()?;
                self.library.new_face(&path, index).ok()?
            }
        };
        Some(ThemeFace {
            family: spec.family.clone(),
            bold: spec.bold,
            italic: spec.italic,
            file,
            embolden: spec.bold && !face.style_flags().contains(StyleFlag::BOLD),
            face,
        })
    }

    fn with<R>(
        &self,
        ctx: &egui::Context,
        font: Font,
        text: &str,
        read: impl FnOnce(&Rendered) -> R,
    ) -> R {
        let scale = ctx.pixels_per_point();
        let mut cache = self.cache.borrow_mut();
        if cache.len() > CACHE_LIMIT {
            cache.clear();
        }
        let rendered = cache
            .entry((text.to_owned(), font, scale.to_bits()))
            .or_insert_with(|| self.render(ctx, font, text, scale));
        read(rendered)
    }

    fn render(&self, ctx: &egui::Context, font: Font, text: &str, scale: f32) -> Rendered {
        let theme_faces = self.theme_faces.borrow();
        let (face, embolden) = match font.face {
            Face::Theme(index) => (&theme_faces[index].face, theme_faces[index].embolden),
            face => (&self.faces[&face], false),
        };
        let pixels = |size: u32| (size as f32 * scale).round().max(1.0) as u32;
        // Covered pixels: position and opacity.
        let mut dots: Vec<(i32, i32, u8)> = Vec::new();
        // Pen position in 1/64 of a pixel. Glyphs are placed with that
        // precision, which keeps the spacing even at small sizes.
        let mut pen = 0;
        if face
            .set_pixel_sizes(pixels(font.width), pixels(font.height))
            .is_ok()
        {
            for character in text.chars() {
                // Light hinting only aligns glyphs vertically.
                let flags = LoadFlag::TARGET_LIGHT | LoadFlag::NO_BITMAP;
                if face.load_char(character as usize, flags).is_err() {
                    continue;
                }
                let slot = face.glyph();
                let origin = Vector { x: pen & 63, y: 0 };
                let rendered = slot
                    .get_glyph()
                    .and_then(|glyph| glyph.to_bitmap(RenderMode::Normal, Some(origin)));
                if let Ok(rendered) = rendered {
                    let bitmap = rendered.bitmap();
                    let pitch = bitmap.pitch().unsigned_abs() as usize;
                    for y in 0..bitmap.rows() {
                        for x in 0..bitmap.width() {
                            let opacity = bitmap.buffer()[y as usize * pitch + x as usize];
                            if opacity > 0 {
                                let x = (pen >> 6) as i32 + rendered.left() + x;
                                let y = y - rendered.top();
                                dots.push((x, y, opacity));
                                if embolden {
                                    dots.push((x + 1, y, opacity));
                                }
                            }
                        }
                    }
                }
                // 16.16 fixed point, not rounded to whole pixels.
                pen += (slot.linear_hori_advance() >> 10) + if embolden { 64 } else { 0 };
            }
        }

        let left = dots.iter().map(|dot| dot.0).min().unwrap_or(0);
        let top = dots.iter().map(|dot| dot.1).min().unwrap_or(0);
        let width = dots.iter().map(|dot| dot.0 - left + 1).max().unwrap_or(0) as usize;
        let height = dots.iter().map(|dot| dot.1 - top + 1).max().unwrap_or(0) as usize;
        let texture = (!dots.is_empty()).then(|| {
            let mut opacities = vec![0_u8; width * height];
            for (x, y, opacity) in dots {
                let pixel = &mut opacities[(y - top) as usize * width + (x - left) as usize];
                // Neighboring glyphs may share a pixel.
                *pixel = pixel.saturating_add(opacity);
            }
            let pixels = opacities.into_iter().map(Color32::from_white_alpha);
            let image = ColorImage::new([width, height], pixels.collect());
            ctx.load_texture("text", image, TextureOptions::NEAREST)
        });
        Rendered {
            texture,
            offset: Vec2::new(left as f32, top as f32),
            size: Vec2::new(width as f32, height as f32),
            advance: (pen as f32 / 64.0).ceil(),
        }
    }

    pub fn width(&self, ctx: &egui::Context, font: Font, text: &str) -> f32 {
        let scale = ctx.pixels_per_point();
        self.with(ctx, font, text, |rendered| rendered.advance / scale)
    }

    /// Draws text whose baseline starts at `pos`.
    pub fn draw(&self, painter: &egui::Painter, pos: Pos2, font: Font, color: Color32, text: &str) {
        let ctx = painter.ctx();
        let scale = ctx.pixels_per_point();
        let origin = (pos.to_vec2() * scale).round();
        self.with(ctx, font, text, |rendered| {
            if let Some(texture) = &rendered.texture {
                let min = ((origin + rendered.offset) / scale).to_pos2();
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                let rect = Rect::from_min_size(min, rendered.size / scale);
                painter.image(texture.id(), rect, uv, color);
            }
        });
    }
}

/// Baseline that centers capital letters in `rect`.
pub fn centered_baseline(rect: Rect, font: Font) -> f32 {
    let cap_height = (font.height as f32 * 0.73).round();
    rect.top() + ((rect.height() - cap_height) / 2.0).floor() + cap_height - 1.0
}
