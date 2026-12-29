//! Pictures shown one after the other, without any transition.

use super::Rect;

/// Time of a picture with the default speed, in milliseconds.
const PERIOD: u32 = 20_000;
/// Longest wait, so that a closed window is noticed.
const MAX_WAIT: u32 = 100;

pub struct Slides {
    files: Vec<Vec<u8>>,
    size: [u32; 2],
    /// The one shown, since the start.
    number: u32,
    now: u32,
    picture: Vec<u32>,
}

/// The whole picture, as large as possible. What is around stays black.
fn fit(file: &[u8], [width, height]: [u32; 2]) -> Vec<u32> {
    let mut screen = vec![0; (width * height) as usize];
    // Broken pictures are left black.
    if let Ok(picture) = image::load_from_memory(file) {
        let picture = picture.resize(width, height, super::FILTER).into_rgb8();
        let left = (width - picture.width()) / 2;
        let top = (height - picture.height()) / 2;
        for (x, y, pixel) in picture.enumerate_pixels() {
            screen[((top + y) * width + left + x) as usize] = super::color(*pixel);
        }
    }
    screen
}

impl Slides {
    pub fn new(files: Vec<Vec<u8>>, size: [i32; 2]) -> Self {
        let size = size.map(|length| length as u32);
        Self {
            picture: files.first().map_or_else(Vec::new, |file| fit(file, size)),
            files,
            size,
            number: 0,
            now: 0,
        }
    }

    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        self.now = now;
        let number = now / PERIOD;
        if number == self.number {
            return Vec::new();
        }
        self.number = number;
        self.picture = fit(&self.files[number as usize % self.files.len()], self.size);
        vec![Rect::of_size(self.size.map(|length| length as i32))]
    }

    pub fn idle_time(&self) -> u32 {
        (PERIOD - self.now % PERIOD).min(MAX_WAIT)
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
