//! Pictures shown one after the other, without any transition.

use image::RgbImage;
use image::imageops::{overlay, resize};

use super::Rect;
use super::original::Resources;

/// Time of a picture with the default speed, in milliseconds.
const PERIOD: u32 = 20_000;
/// The same, for Peanuts.
const PEANUTS_PERIOD: u32 = 4_500;
/// Longest wait, so that a closed window is noticed.
const MAX_WAIT: u32 = 100;

pub struct Slides {
    pictures: Pictures,
    period: u32,
    size: [u32; 2],
    /// The one shown, since the start.
    number: u32,
    now: u32,
    picture: Vec<u32>,
}

enum Pictures {
    /// Only decoded when they are shown.
    Files(Vec<Vec<u8>>),
    Decoded(Vec<RgbImage>),
}

impl Pictures {
    /// Broken pictures are left black.
    fn fit(&self, number: u32, size: [u32; 2]) -> Vec<u32> {
        match self {
            Self::Files(files) => files
                .get(number as usize % files.len().max(1))
                .and_then(|file| image::load_from_memory(file).ok())
                .map(|picture| fit(&picture.into_rgb8(), size)),
            Self::Decoded(pictures) => pictures
                .get(number as usize % pictures.len().max(1))
                .map(|picture| fit(picture, size)),
        }
        .unwrap_or_else(|| vec![0; (size[0] * size[1]) as usize])
    }
}

/// The scenes of Peanuts: characters in front of the same garden.
fn peanuts(resources: &Resources) -> Result<Vec<RgbImage>, String> {
    let garden = resources.image(145)?;
    // The first one is the second scene, as in the original.
    [1, 2, 3, 4, 0]
        .into_iter()
        .map(|index| {
            let characters = resources.masked(125 + index, 132 + index, 1)?;
            let mut scene = garden.clone();
            let left = (scene.width() as i32 - characters.width) / 2;
            let top = (scene.height() as i32 - characters.height) / 2;
            for (x, y, pixel) in scene.enumerate_pixels_mut() {
                let (x, y) = (x as i32 - left, y as i32 - top);
                if (0..characters.width).contains(&x)
                    && (0..characters.height).contains(&y)
                    && let Some(color) = characters.pixel(0, x, y)
                {
                    let [_, red, green, blue] = color.to_be_bytes();
                    pixel.0 = [red, green, blue];
                }
            }
            Ok(scene)
        })
        .collect()
}

/// The whole picture, as large as possible. What is around stays black.
fn fit(picture: &RgbImage, [width, height]: [u32; 2]) -> Vec<u32> {
    let zoom = (f64::from(width) / f64::from(picture.width()))
        .min(f64::from(height) / f64::from(picture.height()));
    let length = |side: u32, limit: u32| ((f64::from(side) * zoom).round() as u32).clamp(1, limit);
    let size = [
        length(picture.width(), width),
        length(picture.height(), height),
    ];
    let mut screen = RgbImage::new(width, height);
    let left = i64::from((width - size[0]) / 2);
    let top = i64::from((height - size[1]) / 2);
    let picture = resize(picture, size[0], size[1], super::FILTER);
    overlay(&mut screen, &picture, left, top);
    screen.pixels().map(|&pixel| super::color(pixel)).collect()
}

impl Slides {
    pub fn new(files: Vec<Vec<u8>>, size: [i32; 2]) -> Self {
        Self::start(Pictures::Files(files), PERIOD, size)
    }

    pub fn peanuts(resources: &Resources, size: [i32; 2]) -> Result<Self, String> {
        let pictures = Pictures::Decoded(peanuts(resources)?);
        Ok(Self::start(pictures, PEANUTS_PERIOD, size))
    }

    fn start(pictures: Pictures, period: u32, size: [i32; 2]) -> Self {
        let size = size.map(|length| length as u32);
        Self {
            picture: pictures.fit(0, size),
            pictures,
            period,
            size,
            number: 0,
            now: 0,
        }
    }

    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        self.now = now;
        let number = now / self.period;
        if number == self.number {
            return Vec::new();
        }
        self.number = number;
        self.picture = self.pictures.fit(number, self.size);
        vec![Rect::of_size(self.size.map(|length| length as i32))]
    }

    pub fn idle_time(&self) -> u32 {
        (self.period - self.now % self.period).min(MAX_WAIT)
    }

    pub fn draw(&self, area: Rect) -> Vec<u32> {
        area.copy(&self.picture, self.size[0] as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage};

    fn file(color: [u8; 3]) -> Vec<u8> {
        let mut file = std::io::Cursor::new(Vec::new());
        RgbImage::from_pixel(4, 3, Rgb(color))
            .write_to(&mut file, ImageFormat::Png)
            .unwrap();
        file.into_inner()
    }

    #[test]
    fn pictures_follow_each_other_forever() {
        let files = vec![file([1, 0, 0]), file([2, 0, 0]), b"broken".to_vec()];
        let mut slides = Slides::new(files, [16, 9]);
        let center = Rect {
            left: 8,
            top: 4,
            right: 9,
            bottom: 5,
        };
        assert_eq!(slides.draw(center), [0x01_0000]);
        assert!(slides.update(PERIOD - 1).is_empty());
        assert_eq!(slides.idle_time(), 1);
        for color in [0x02_0000, 0, 0x01_0000, 0x02_0000] {
            let now = (slides.number + 1) * PERIOD;
            assert_eq!(slides.update(now), [Rect::of_size([16, 9])]);
            assert_eq!(slides.draw(center), [color]);
        }
        // Nothing is cut.
        assert_eq!(slides.draw(Rect::of_size([1, 1])), [0]);
    }
}
