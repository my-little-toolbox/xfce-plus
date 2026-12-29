//! "Water Waves": something turns in the water in front of a small picture.

use image::RgbImage;

use super::Rect;

/// Time of a step, in milliseconds.
const STEP_TIME: u32 = 50;
/// Steps that are caught up at once, after a pause.
const MAX_STEPS: u32 = 20;

/// Water pushed at each point of the path. Zeros change nothing.
const DROP: [[i16; 5]; 5] = [
    [0, 48, 67, 70, 0],
    [48, 106, 127, 106, 48],
    [67, 127, 150, 127, 67],
    [48, 106, 127, 106, 70],
    [0, 48, 67, 48, 0],
];
const DROPS: usize = 2;

struct Water {
    width: usize,
    height: usize,
    levels: Vec<i16>,
    previous: Vec<i16>,
    /// Where the path is.
    angle: f32,
}

impl Water {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            levels: vec![0; width * height],
            previous: vec![0; width * height],
            angle: 0.0,
        }
    }

    fn spread(&mut self) {
        let width = self.width;
        for y in 1..self.height - 1 {
            for x in 1..width - 1 {
                let index = y * width + x;
                let around = [
                    index - width - 1,
                    index - width,
                    index - width + 1,
                    index - 1,
                    index + 1,
                    index + width - 1,
                    index + width,
                    index + width + 1,
                ];
                let sum = around
                    .iter()
                    .fold(0_i16, |sum, &index| sum.wrapping_add(self.levels[index]));
                let level = (sum >> 2).wrapping_sub(self.previous[index]);
                self.previous[index] = level.wrapping_sub(level >> 4);
            }
        }
        std::mem::swap(&mut self.levels, &mut self.previous);
    }

    fn push(&mut self) {
        // Small circles along a large one.
        let place = |length: usize, turn: fn(f32) -> f32| {
            let length = length as i32;
            let small = length / 8;
            let large = (length - (small * 2 + 10)) / 2;
            let shift = small as f32 * turn(self.angle * 10.0) + large as f32 * turn(self.angle);
            ((length / 2) as f32 - shift) as usize
        };
        let left = place(self.width, f32::sin) - 2;
        let top = place(self.height, f32::cos) - 2;
        for (y, row) in DROP.iter().enumerate() {
            for (x, &level) in row.iter().enumerate() {
                if level != 0 {
                    self.levels[(top + y) * self.width + left + x] = level;
                }
            }
        }
        self.angle -= 0.01;
        if self.angle < -1000.0 {
            self.angle = 0.0;
        }
    }

    /// The pixel of the picture seen through each pixel of the water.
    fn seen(&self, x: usize, y: usize) -> usize {
        if y == 0 {
            return x;
        }
        let index = y * self.width + x;
        let slope =
            |other: usize| (i32::from(self.levels[index]) - i32::from(self.levels[other])) >> 1;
        let x = (x as i32 - slope(index - 1)).clamp(0, self.width as i32 - 1);
        let y = (y as i32 - slope(index - self.width)).clamp(0, self.height as i32 - 1);
        y as usize * self.width + x as usize
    }
}

pub struct Waves {
    water: Water,
    picture: Vec<u32>,
    shown: Vec<u32>,
    /// Column and row shown at each one of the screen.
    columns: Vec<Option<usize>>,
    rows: Vec<Option<usize>>,
    steps: u32,
    now: u32,
}

/// Enlarges a side to a length, and centers it.
fn enlarge(side: usize, length: usize, screen: i32) -> Vec<Option<usize>> {
    let margin = (screen as usize - length) / 2;
    (0..screen as usize)
        .map(|at| Some(at.checked_sub(margin)? * side / length).filter(|&at| at < side))
        .collect()
}

impl Waves {
    pub const MIN_SIDE: u32 = 70;

    pub fn new(picture: &RgbImage, size: [i32; 2]) -> Self {
        let [width, height] = [picture.width(), picture.height()].map(|side| side as usize);
        // The whole picture is shown, as large as possible.
        let zoom = (size[0] as f64 / width as f64).min(size[1] as f64 / height as f64);
        let length = |side: usize, limit: i32| {
            ((side as f64 * zoom).round() as usize).clamp(1, limit as usize)
        };
        let picture: Vec<u32> = picture.pixels().map(|&pixel| super::color(pixel)).collect();
        Self {
            water: Water::new(width, height),
            shown: picture.clone(),
            picture,
            columns: enlarge(width, length(width, size[0]), size[0]),
            rows: enlarge(height, length(height, size[1]), size[1]),
            steps: 0,
            now: 0,
        }
    }

    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        self.now = now;
        let steps = now / STEP_TIME;
        let late = steps.saturating_sub(self.steps).min(MAX_STEPS);
        self.steps = steps;
        let mut changes: Option<Rect> = None;
        for left in (0..late).rev() {
            self.water.spread();
            if left == 0 {
                changes = self.render();
            }
            for _ in 0..DROPS {
                self.water.push();
            }
        }
        changes
            .map(|area| self.on_screen(area))
            .into_iter()
            .collect()
    }

    /// Computes the picture, and tells which part of it changes.
    fn render(&mut self) -> Option<Rect> {
        let mut changes: Option<Rect> = None;
        let width = self.water.width;
        for (index, shown) in self.shown.iter_mut().enumerate() {
            let (x, y) = (index % width, index / width);
            let color = self.picture[self.water.seen(x, y)];
            if color != *shown {
                *shown = color;
                let pixel = Rect {
                    left: x as i32,
                    top: y as i32,
                    right: x as i32 + 1,
                    bottom: y as i32 + 1,
                };
                changes = Some(changes.map_or(pixel, |changes| changes.union(pixel)));
            }
        }
        changes
    }

    fn on_screen(&self, area: Rect) -> Rect {
        let range = |places: &[Option<usize>], start: i32, end: i32| {
            let is_in = |place: &Option<usize>| {
                place.is_some_and(|place| (start..end).contains(&(place as i32)))
            };
            let first = places.iter().position(is_in).unwrap_or(0);
            let last = places.iter().rposition(is_in).map_or(0, |last| last + 1);
            [first as i32, last as i32]
        };
        let [left, right] = range(&self.columns, area.left, area.right);
        let [top, bottom] = range(&self.rows, area.top, area.bottom);
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn idle_time(&self) -> u32 {
        STEP_TIME - self.now % STEP_TIME
    }

    pub fn draw(&self, area: Rect) -> Vec<u32> {
        let mut pixels = Vec::new();
        for row in &self.rows[area.top as usize..area.bottom as usize] {
            for column in &self.columns[area.left as usize..area.right as usize] {
                pixels.push(match (row, column) {
                    (Some(row), Some(column)) => self.shown[row * self.water.width + column],
                    _ => 0,
                });
            }
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    #[test]
    fn waves_change_what_they_tell() {
        let picture = RgbImage::from_fn(80, 70, |x, y| Rgb([x as u8 * 3, y as u8 * 3, 9]));
        let size = [200, 160];
        let mut waves = Waves::new(&picture, size);
        let whole = Rect::of_size(size);
        let mut shown = waves.draw(whole);
        let first = shown.clone();
        for step in 1..200 {
            for area in waves.update(step * STEP_TIME) {
                assert_eq!(area.intersect(whole), Some(area));
                let width = (area.right - area.left) as usize;
                for (y, row) in (area.top..).zip(waves.draw(area).chunks(width)) {
                    let start = (y * size[0] + area.left) as usize;
                    shown[start..start + width].copy_from_slice(row);
                }
            }
            assert!(shown == waves.draw(whole), "{step}");
        }
        assert!(shown != first);
    }
}
