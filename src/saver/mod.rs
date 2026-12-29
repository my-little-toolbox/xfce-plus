//! Screen savers of the Plus! themes. Nothing of the original programs is run.

mod blocks;
mod dll;
mod engine;
mod explode;
mod lens;
mod original;
mod shapes;
mod slides;
mod sprites;
mod tiles;
mod waves;

use image::imageops::FilterType;

use blocks::Blocks;
use dll::Scene;
use engine::Engine;
use lens::Lens;
use original::{Original, Resources};
use shapes::Shapes;
use slides::Slides;
use sprites::Sprites;
use tiles::Tiles;
use waves::Waves;

/// Picture of the program of "Water Waves".
const WATER: u32 = 131;

const FILTER: FilterType = FilterType::Triangle;

/// Height of the screens these screen savers were made for.
const ORIGINAL_HEIGHT: u32 = 600;
const ORIGINAL_WIDTH: u32 = 800;
/// Shapes take too long to draw above this.
const MAX_SHAPES_HEIGHT: u32 = 1080;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn of_size([right, bottom]: [i32; 2]) -> Self {
        Self {
            left: 0,
            top: 0,
            right,
            bottom,
        }
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let rect = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (rect.left < rect.right && rect.top < rect.bottom).then_some(rect)
    }

    fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// The pixels of this part of a picture.
    fn copy(self, picture: &[u32], width: i32) -> Vec<u32> {
        (self.top..self.bottom)
            .flat_map(|y| {
                let start = y * width;
                &picture[(start + self.left) as usize..(start + self.right) as usize]
            })
            .copied()
            .collect()
    }
}

struct Random(u32);

impl Random {
    /// A number below the limit, or zero.
    fn below(&mut self, limit: u32) -> u32 {
        // SplitMix32.
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        let mut value = self.0;
        value = (value ^ (value >> 16)).wrapping_mul(0x21f0_aaad);
        value = (value ^ (value >> 15)).wrapping_mul(0x735a_2d97);
        (value ^ (value >> 15)) % limit.max(1)
    }
}

fn color(pixel: image::Rgb<u8>) -> u32 {
    let [red, green, blue] = pixel.0;
    u32::from_be_bytes([0, red, green, blue])
}

/// Fills a screen like the wallpaper: the picture is cut if needed.
fn fill(picture: &image::DynamicImage, size: [i32; 2]) -> Vec<u32> {
    let [width, height] = size.map(|length| length as u32);
    picture
        .resize_to_fill(width, height, FILTER)
        .into_rgb8()
        .pixels()
        .map(|&pixel| color(pixel))
        .collect()
}

/// What a screen saver does with its files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The file is a library that holds pictures and their movements.
    Scene,
    /// The file is a picture, shown by cubes.
    Blocks,
    /// The file is a picture, seen through a glass sphere.
    Lens,
    /// The file is a picture, whose pieces move.
    Tiles,
    /// The files are pictures, shown one after the other.
    Slides,
    /// The first file is a scene, that refers to the others.
    Shapes,
    /// The file is the original program, that holds its own pictures.
    Original,
}

/// A screen saver and its files: a single one, except for `Kind::Slides` and
/// `Kind::Shapes`.
#[derive(Clone)]
pub struct Program {
    pub kind: Kind,
    pub files: Vec<Vec<u8>>,
}

impl Program {
    /// Tells which effect a program is, from its description.
    pub fn effect(program: &[u8]) -> Option<Kind> {
        let holds = |text: &str| {
            let text: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            program.windows(text.len()).any(|part| part == text)
        };
        if holds("Blocks Screen Saver") {
            Some(Kind::Blocks)
        } else if holds("Lens Screen Saver") {
            Some(Kind::Lens)
        } else if holds("Screen Saver.Walkabout") {
            Some(Kind::Tiles)
        } else if holds("Screen Saver using DirectAnimation") {
            Some(Kind::Slides)
        } else if holds("Organic Art") {
            Some(Kind::Shapes)
        } else {
            Resources::read(program).map(|_| Kind::Original)
        }
    }

    /// The pictures that a program of the last kind shows, in order: their folder,
    /// then their names.
    pub fn slides(program: &[u8]) -> Option<(String, Vec<String>)> {
        let texts = || {
            program
                .split(|byte| !(b' '..=b'~').contains(byte))
                .filter_map(|text| std::str::from_utf8(text).ok())
        };
        let folder = texts()
            .find_map(|text| text.split_once(r"\Themes\")?.1.strip_suffix('\\'))?
            .to_owned();
        let mut names: Vec<String> = texts()
            .filter(|text| text.ends_with(".jpg"))
            .map(str::to_owned)
            .collect();
        names.sort();
        Some((folder, names)).filter(|(_, names)| !names.is_empty())
    }

    /// Names of the files that follow a scene.
    pub fn scene_files(scene: &[u8]) -> Vec<String> {
        shapes::references(scene)
    }

    fn resources(&self) -> Result<Resources<'_>, String> {
        Resources::read(self.file()).ok_or_else(|| "unknown program".to_owned())
    }

    fn file(&self) -> &[u8] {
        self.files.first().map_or(&[], Vec::as_slice)
    }

    /// Fails if it cannot be played.
    pub fn check(&self) -> Result<(), String> {
        match self.kind {
            Kind::Scene => Scene::read(self.file()).map(drop).map_err(str::to_owned),
            Kind::Blocks | Kind::Lens | Kind::Tiles => self.picture().map(drop),
            Kind::Original => self.resources().map(drop),
            Kind::Shapes => shapes::check(&self.files),
            // Decoding all of them would be slow.
            Kind::Slides if self.files.is_empty() => Err("no picture".to_owned()),
            Kind::Slides => self
                .files
                .iter()
                .try_for_each(|file| image::guess_format(file).map(drop))
                .map_err(|error| error.to_string()),
        }
    }

    fn picture(&self) -> Result<image::DynamicImage, String> {
        image::load_from_memory(self.file()).map_err(|error| error.to_string())
    }

    /// How many times pixels are enlarged on a screen of this height. Pictures
    /// that fill the screen do not need it.
    pub fn scale(&self, height: u32) -> u32 {
        let enlarged = || ((height + ORIGINAL_HEIGHT / 2) / ORIGINAL_HEIGHT).max(1);
        match self.kind {
            Kind::Scene => enlarged(),
            Kind::Original => match self.resources().map(|resources| resources.original) {
                Ok(Original::Peanuts | Original::WaterWaves) | Err(_) => 1,
                Ok(_) => enlarged(),
            },
            Kind::Shapes => height.div_ceil(MAX_SHAPES_HEIGHT).max(1),
            Kind::Blocks | Kind::Lens | Kind::Tiles | Kind::Slides => 1,
        }
    }

    pub fn start(&self, size: [i32; 2], seed: u32) -> Result<Player, String> {
        if self.kind == Kind::Scene {
            let scene = Scene::read(self.file())?;
            return Ok(Player::Scene(Engine::new(scene, size, seed)));
        }
        let size = size.map(|length| length.max(1));
        if self.kind == Kind::Original {
            let resources = self.resources()?;
            return match resources.original {
                Original::Peanuts => Slides::peanuts(&resources, size).map(Player::Slides),
                Original::WaterWaves => {
                    let picture = resources.image(WATER)?;
                    if picture.width().min(picture.height()) < Waves::MIN_SIDE {
                        return Err("the picture is too small".to_owned());
                    }
                    Ok(Player::Waves(Waves::new(&picture, size)))
                }
                _ => Sprites::new(&resources, size, seed).map(Player::Sprites),
            };
        }
        if self.kind == Kind::Slides {
            self.check()?;
            return Ok(Player::Slides(Slides::new(self.files.clone(), size)));
        }
        if self.kind == Kind::Shapes {
            return Shapes::new(&self.files, size, seed).map(Player::Shapes);
        }
        let picture = fill(&self.picture()?, size);
        let [width, height] = size.map(f64::from);
        let zoom = (width / f64::from(ORIGINAL_WIDTH)).min(height / f64::from(ORIGINAL_HEIGHT));
        Ok(match self.kind {
            Kind::Blocks => Player::Blocks(Blocks::new(picture, size, zoom, seed)),
            Kind::Tiles => Player::Tiles(Tiles::new(picture, size, seed)),
            _ => Player::Lens(Lens::new(picture, size, zoom, seed)),
        })
    }
}

/// A screen saver being played.
pub enum Player {
    Scene(Engine),
    Blocks(Blocks),
    Lens(Lens),
    Shapes(Shapes),
    Slides(Slides),
    Sprites(Sprites),
    Tiles(Tiles),
    Waves(Waves),
}

impl Player {
    /// Goes on until this time, in milliseconds. Returns the parts that changed,
    /// which may go out of the screen.
    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        match self {
            Self::Scene(engine) => engine.update(now),
            Self::Blocks(blocks) => blocks.update(now),
            Self::Lens(lens) => lens.update(now),
            Self::Shapes(shapes) => shapes.update(now),
            Self::Slides(slides) => slides.update(now),
            Self::Sprites(sprites) => sprites.update(now),
            Self::Tiles(tiles) => tiles.update(now),
            Self::Waves(waves) => waves.update(now),
        }
    }

    /// The WAVE file of the last sound that started since the previous call. It
    /// replaces the one being played.
    pub fn take_sound(&mut self) -> Option<&[u8]> {
        match self {
            Self::Scene(engine) => engine.take_sound(),
            Self::Sprites(sprites) => sprites.take_sound(),
            _ => None,
        }
    }

    /// Time to wait before the next update, in milliseconds.
    pub fn idle_time(&self) -> u32 {
        match self {
            Self::Scene(engine) => engine.idle_time(),
            Self::Blocks(blocks) => blocks.idle_time(),
            Self::Lens(lens) => lens.idle_time(),
            Self::Shapes(shapes) => shapes.idle_time(),
            Self::Slides(slides) => slides.idle_time(),
            Self::Sprites(sprites) => sprites.idle_time(),
            Self::Tiles(tiles) => tiles.idle_time(),
            Self::Waves(waves) => waves.idle_time(),
        }
    }

    /// The pixels of a part of the screen, as `0xRRGGBB`.
    pub fn draw(&self, area: Rect) -> Vec<u32> {
        match self {
            Self::Scene(engine) => engine.draw(area),
            Self::Blocks(blocks) => blocks.draw(area),
            Self::Lens(lens) => lens.draw(area),
            Self::Shapes(shapes) => shapes.draw(area),
            Self::Slides(slides) => slides.draw(area),
            Self::Sprites(sprites) => sprites.draw(area),
            Self::Tiles(tiles) => tiles.draw(area),
            Self::Waves(waves) => waves.draw(area),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_are_known_by_their_description() {
        let program = |text: &str| -> Vec<u8> {
            let text = text.encode_utf16().flat_map(u16::to_le_bytes);
            b"MZ?".iter().copied().chain(text).collect()
        };
        let effect = |text: &str| Program::effect(&program(text));
        assert_eq!(effect("Blocks Screen Saver"), Some(Kind::Blocks));
        assert_eq!(effect("Lens Screen Saver"), Some(Kind::Lens));
        assert_eq!(effect("Screen Saver.Walkabout"), Some(Kind::Tiles));
        assert_eq!(
            effect("Fashion Screen Saver using DirectAnimation"),
            Some(Kind::Slides)
        );
        assert_eq!(effect("Another Screen Saver"), None);
    }

    #[test]
    fn slides_are_listed_in_order() {
        let program = b"MZ\0b_02.jpg\0\0b_01.jpg\0C:\\Plus!\\Themes\\Trip\\\0Config\0";
        let names = ["b_01.jpg", "b_02.jpg"].map(str::to_owned).to_vec();
        assert_eq!(Program::slides(program), Some(("Trip".to_owned(), names)));
        assert_eq!(Program::slides(b"b_01.jpg"), None);
    }

    #[test]
    fn a_broken_picture_is_refused() {
        let program = Program {
            kind: Kind::Lens,
            files: vec![b"not a picture".to_vec()],
        };
        assert!(program.check().is_err());
        assert!(program.start([800, 600], 1).is_err());
    }
}
