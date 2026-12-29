//! Screen savers whose program holds its own pictures. It is only read as data.

use image::{DynamicImage, RgbImage};

use super::dll::{Library, SOUND};

/// Resource type of texts.
const TEXTS: u32 = 6;
const PALETTE: u32 = 10;
const BITMAP: u32 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Original {
    Cathy,
    Doonesbury,
    FoxTrot,
    Garfield,
    Peanuts,
    PhotoDisc,
    WaterWaves,
}

impl Original {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "Cathy" => Self::Cathy,
            "Doonesbury" => Self::Doonesbury,
            "FoxTrot" => Self::FoxTrot,
            "Garfield" => Self::Garfield,
            "Peanuts" => Self::Peanuts,
            "PhotoDisc" => Self::PhotoDisc,
            "Water Wave" | "Water Waves" => Self::WaterWaves,
            _ => return None,
        })
    }
}

/// A picture, or several ones of the same size side by side.
pub struct Picture {
    pub width: i32,
    pub height: i32,
    stride: i32,
    /// `0xRRGGBB`, or `None` where transparent.
    pixels: Vec<Option<u32>>,
}

impl Picture {
    pub fn new(image: &RgbImage, frames: i32, is_transparent: impl Fn(usize, u32) -> bool) -> Self {
        let stride = image.width() as i32;
        Self {
            width: stride / frames,
            height: image.height() as i32,
            stride,
            pixels: image
                .pixels()
                .map(|&pixel| super::color(pixel))
                .enumerate()
                .map(|(index, color)| (!is_transparent(index, color)).then_some(color))
                .collect(),
        }
    }

    pub fn pixel(&self, frame: i32, x: i32, y: i32) -> Option<u32> {
        self.pixels[(y * self.stride + frame * self.width + x) as usize]
    }
}

pub struct Resources<'a> {
    library: Library<'a>,
    pub original: Original,
}

impl<'a> Resources<'a> {
    /// Nothing if this is not one of the known programs.
    pub fn read(program: &'a [u8]) -> Option<Self> {
        let library = Library::new(program)?;
        // The second text of the first table is the name of the program.
        let texts = library.resource(TEXTS, 1)?;
        let start = 2 + u32::from(texts.u16(0)?) * 2;
        let name: Vec<u16> = (1..=u32::from(texts.u16(start)?))
            .map(|index| texts.u16(start + index * 2))
            .collect::<Option<_>>()?;
        Some(Self {
            original: Original::named(&String::from_utf16_lossy(&name))?,
            library,
        })
    }

    pub fn image(&self, name: u32) -> Result<RgbImage, String> {
        const FILE_HEADER: u32 = 14;
        let missing = || format!("no picture {name}");
        let bitmap = self.library.resource(BITMAP, name).ok_or_else(missing)?;
        let start = || {
            let depth = bitmap.u16(14)?;
            let colors = match bitmap.u32(32)? {
                0 if depth <= 8 => 1 << depth,
                colors => colors,
            };
            bitmap
                .u32(0)?
                .checked_add(colors.checked_mul(4)?)?
                .checked_add(FILE_HEADER)
        };
        // Resources lack the header of files.
        let mut file = b"BM".to_vec();
        file.extend((FILE_HEADER + bitmap.0.len() as u32).to_le_bytes());
        file.extend([0; 4]);
        file.extend(start().ok_or_else(missing)?.to_le_bytes());
        file.extend(bitmap.0);
        image::load_from_memory(&file)
            .map(DynamicImage::into_rgb8)
            .map_err(|error| error.to_string())
    }

    /// A picture that is transparent where another one is white.
    pub fn masked(&self, name: u32, mask: u32, frames: i32) -> Result<Picture, String> {
        let (image, mask) = (self.image(name)?, self.image(mask)?);
        if image.dimensions() != mask.dimensions() || image.width() < frames as u32 {
            return Err(format!("picture {name} has the wrong size"));
        }
        let mask = mask.into_raw();
        Ok(Picture::new(&image, frames, |index, _| {
            mask[index * 3] != 0
        }))
    }

    /// A WAVE file.
    pub fn sound(&self, name: u32) -> Option<Vec<u8>> {
        self.library
            .resource(SOUND, name)
            .map(|sound| sound.0.to_vec())
    }

    /// A color of a palette.
    pub fn color(&self, palette: u32, index: u32) -> Result<u32, String> {
        const HEADER: u32 = 24;
        self.library
            .resource(PALETTE, palette)
            .and_then(|palette| palette.array(HEADER + index * 4))
            .map(|[red, green, blue, _]| u32::from_be_bytes([0, red, green, blue]))
            .ok_or_else(|| format!("no color {index}"))
    }
}
