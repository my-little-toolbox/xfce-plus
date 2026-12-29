//! Screen savers of the Plus! 95 themes. Nothing of the original programs is run.

mod blocks;
mod dll;
mod engine;
mod explode;
mod lens;

use image::imageops::FilterType;

use blocks::Blocks;
use dll::Scene;
use engine::Engine;
use lens::Lens;

/// Height of the screens these screen savers were made for.
const ORIGINAL_HEIGHT: u32 = 600;
const ORIGINAL_WIDTH: u32 = 800;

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

/// What a screen saver does with its file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The file is a library that holds pictures and their movements.
    Scene,
    /// The file is a picture, shown by cubes.
    Blocks,
    /// The file is a picture, seen through a glass sphere.
    Lens,
}

/// A screen saver and its file.
#[derive(Clone)]
pub struct Program {
    pub kind: Kind,
    pub data: Vec<u8>,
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
        } else {
            None
        }
    }

    /// Fails if it cannot be played.
    pub fn check(&self) -> Result<(), String> {
        match self.kind {
            Kind::Scene => Scene::read(&self.data).map(drop).map_err(str::to_owned),
            Kind::Blocks | Kind::Lens => self.picture().map(drop),
        }
    }

    fn picture(&self) -> Result<image::DynamicImage, String> {
        image::load_from_memory(&self.data).map_err(|error| error.to_string())
    }

    /// How many times pixels are enlarged on a screen of this height. Pictures
    /// that fill the screen do not need it.
    pub fn scale(&self, height: u32) -> u32 {
        match self.kind {
            Kind::Scene => ((height + ORIGINAL_HEIGHT / 2) / ORIGINAL_HEIGHT).max(1),
            Kind::Blocks | Kind::Lens => 1,
        }
    }

    pub fn start(&self, size: [i32; 2], seed: u32) -> Result<Player, String> {
        if self.kind == Kind::Scene {
            let scene = Scene::read(&self.data)?;
            return Ok(Player::Scene(Engine::new(scene, size, seed)));
        }
        let size = size.map(|length| length.max(1));
        let [width, height] = size.map(|length| length as u32);
        // Like the wallpaper: fills the screen, and is cut if needed.
        let picture = self
            .picture()?
            .resize_to_fill(width, height, FilterType::Triangle)
            .into_rgb8()
            .pixels()
            .map(|pixel| u32::from_be_bytes([0, pixel[0], pixel[1], pixel[2]]))
            .collect();
        let zoom = (f64::from(width) / f64::from(ORIGINAL_WIDTH))
            .min(f64::from(height) / f64::from(ORIGINAL_HEIGHT));
        Ok(if self.kind == Kind::Blocks {
            Player::Blocks(Blocks::new(picture, size, zoom, seed))
        } else {
            Player::Lens(Lens::new(picture, size, zoom, seed))
        })
    }
}

/// A screen saver being played.
pub enum Player {
    Scene(Engine),
    Blocks(Blocks),
    Lens(Lens),
}

impl Player {
    /// Goes on until this time, in milliseconds. Returns the parts that changed,
    /// which may go out of the screen.
    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        match self {
            Self::Scene(engine) => engine.update(now),
            Self::Blocks(blocks) => blocks.update(now),
            Self::Lens(lens) => lens.update(now),
        }
    }

    /// Time to wait before the next update, in milliseconds.
    pub fn idle_time(&self) -> u32 {
        match self {
            Self::Scene(engine) => engine.idle_time(),
            Self::Blocks(blocks) => blocks.idle_time(),
            Self::Lens(lens) => lens.idle_time(),
        }
    }

    /// The pixels of a part of the screen, as `0xRRGGBB`.
    pub fn draw(&self, area: Rect) -> Vec<u32> {
        match self {
            Self::Scene(engine) => engine.draw(area),
            Self::Blocks(blocks) => blocks.draw(area),
            Self::Lens(lens) => lens.draw(area),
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
        assert_eq!(effect("Another Screen Saver"), None);
    }

    #[test]
    fn a_broken_picture_is_refused() {
        let program = Program {
            kind: Kind::Lens,
            data: b"not a picture".to_vec(),
        };
        assert!(program.check().is_err());
        assert!(program.start([800, 600], 1).is_err());
    }
}
