//! "Blocks": cubes come from the edges of the screen and pile up in the corner of
//! an endless room. Their faces show parts of a picture.
//!
//! Corners of the cubes have three coordinates: along `u` (towards the lower
//! right of the screen), `v` (lower left) and `w` (up). Each point of the screen
//! shows a single corner of the pile, known by the sum of its coordinates.

use super::{Random, Rect};

/// Time of a step, in milliseconds. The original goes as fast as it can.
const STEP_TIME: u32 = 1;
/// Steps that are caught up at once, after a pause.
const MAX_STEPS: u32 = 500;
const FRAME: u32 = 16;
/// Of cubes in the width of the screen.
const HALF_CUBES: i32 = 16;
/// Pixel of a cube that shows what is behind.
const TRANSPARENT: u32 = 0xff00_0000;

/// Point of the screen where corners are seen: column and row, in half cubes.
type Point = [i32; 2];
/// `u`, `v` and `w` on the screen.
const AXES: [Point; 3] = [[1, 1], [-1, 1], [0, -2]];

struct Corner {
    point: Point,
    /// Sum of the coordinates.
    height: i32,
}

/// The cube that comes to its place.
struct Cube {
    /// Index of the corner it covers.
    corner: usize,
    /// Where its center goes.
    target: [i32; 2],
    /// Movement of a step.
    step: [i32; 2],
    /// Steps left.
    left: i32,
    pixels: Vec<u32>,
}

impl Cube {
    fn center(&self) -> [i32; 2] {
        [0, 1].map(|axis| self.target[axis] - self.step[axis] * self.left)
    }
}

pub struct Blocks {
    picture: Vec<u32>,
    screen: Vec<u32>,
    size: [i32; 2],
    /// Half the width of a cube.
    side: i32,
    /// Pixels of a step.
    step: i32,
    corners: Vec<Corner>,
    cube: Option<Cube>,
    steps: u32,
    random: Random,
}

fn first_height([column, row]: Point) -> i32 {
    let (u, v) = ((row + column) / 2, (row - column) / 2);
    // On the floor, or on a wall in front of it.
    u + v - 3 * u.min(v).min(0)
}

/// Coordinates of the corner seen at a point.
fn coordinates([column, row]: Point, height: i32) -> [i32; 3] {
    let w = (height - row) / 3;
    let u = (height - w + column) / 2;
    [u, height - w - u, w]
}

impl Blocks {
    /// The picture has the size of the screen.
    pub fn new(picture: Vec<u32>, size: [i32; 2], zoom: f64, seed: u32) -> Self {
        let side = size[0] / HALF_CUBES;
        let side = (side - side % 2).max(2);
        let mut blocks = Self {
            screen: vec![0; picture.len()],
            picture,
            size,
            side,
            // Even: cubes from the sides go up twice slower.
            step: 2 * zoom.round().max(1.0) as i32,
            corners: Vec::new(),
            cube: None,
            steps: 0,
            random: Random(seed),
        };
        let [columns, rows] = size.map(|length| length / side + 2);
        for row in -rows..=rows {
            for column in -columns..=columns {
                let point = [column, row];
                if (row + column) % 2 == 0 && blocks.is_visible(point) {
                    blocks.corners.push(Corner {
                        point,
                        height: first_height(point),
                    });
                }
            }
        }
        blocks.next_cube();
        blocks
    }

    fn position(&self, [column, row]: Point) -> [i32; 2] {
        [
            self.size[0] / 2 + column * self.side,
            self.size[1] / 2 + row * (self.side / 2),
        ]
    }

    fn area(&self, [x, y]: [i32; 2]) -> Rect {
        Rect {
            left: x - self.side,
            top: y - (self.side - 1),
            right: x + self.side,
            bottom: y + self.side,
        }
    }

    fn is_visible(&self, point: Point) -> bool {
        self.area(self.position(point))
            .intersect(Rect::of_size(self.size))
            .is_some()
    }

    /// Whether a cube fits there: the corner is hollow. Those out of the screen
    /// are never in the way.
    fn is_free(&self, corner: &Corner) -> bool {
        let differs = |sign: i32, axis: &Point, expected: i32| {
            let point = [0, 1].map(|index| corner.point[index] + sign * axis[index]);
            self.corners
                .iter()
                .find(|other| other.point == point)
                .is_some_and(|other| other.height != corner.height + expected)
        };
        !AXES
            .iter()
            .any(|axis| differs(1, axis, 1) || differs(-1, axis, 2))
    }

    fn next_cube(&mut self) {
        let free: Vec<usize> = (0..self.corners.len())
            .filter(|&index| self.is_free(&self.corners[index]))
            .collect();
        // The lowest corner always is.
        let Some(&corner) = free.get(self.random.below(free.len() as u32) as usize) else {
            return;
        };
        let target = self.position(self.corners[corner].point);
        let [width, height] = self.size;
        let (side, step) = (self.side, self.step);
        // Steps needed to come from outside.
        let from_bottom = ((side - 1 + height - target[1]) * 2 - 1) / step + 1;
        let (step, left) = match self.random.below(3) {
            0 => ([0, step], (target[1] + side - 1) / step + 1),
            1 => {
                let from_left = (target[0] + side - 1) / step + 1;
                ([step, -step / 2], from_left.min(from_bottom))
            }
            _ => {
                let from_right = (side + width - target[0] - 1) / step + 1;
                ([-step, -step / 2], from_right.min(from_bottom))
            }
        };
        self.cube = Some(Cube {
            corner,
            target,
            step,
            left,
            pixels: self.paint(&self.corners[corner]),
        });
    }

    /// Each face shows the part of the picture that is in front of it: cubes side
    /// by side continue it.
    fn paint(&self, corner: &Corner) -> Vec<u32> {
        let side = self.side;
        let [columns, rows] = self.size.map(|length| (length / side).max(1));
        let [u, v, w] = coordinates(corner.point, corner.height);
        let (column, row) = (columns / 2, rows / 2);
        // Where a part of the picture starts.
        let part = |column: i32, row: i32| {
            [
                column.rem_euclid(columns) * side,
                row.rem_euclid(rows) * side,
            ]
        };
        let pixel = |x: i32, y: i32| {
            let x = x.rem_euclid(columns * side).min(self.size[0] - 1);
            let y = y.min(self.size[1] - 1);
            self.picture[(y * self.size[0] + x) as usize]
        };
        let mut pixels = vec![TRANSPARENT; (2 * side * (2 * side - 1)) as usize];
        let mut set = |x: i32, y: i32, color: u32| pixels[(y * 2 * side + x) as usize] = color;

        let right = part(column - v, row - w);
        let left = part(column - 1 + u, row - w);
        for x in 0..side {
            for y in 0..side {
                let top = side - 1 - x / 2;
                set(side + x, top + y, pixel(right[0] + x, right[1] + y));
                let top = side / 2 + x / 2;
                set(x, top + y, pixel(left[0] + x, left[1] + y));
            }
        }
        let top = part(column - v, row - 1 + u);
        for line in (0..side).step_by(2) {
            let y = side / 2 - 1 + line / 2;
            for x in 0..side {
                let color = pixel(top[0] + x - 1, top[1] + line);
                set(line + x, y - x / 2, color);
            }
            for x in 0..side {
                let color = pixel(top[0] + x, top[1] + line + 1);
                set(line + x + 2, y - x / 2, color);
            }
        }
        pixels
    }

    /// Copies the part of the cube that is in an area of the screen, whose lines
    /// follow each other in `target`.
    fn draw_cube(&self, cube: &Cube, area: Rect, target: &mut [u32]) {
        let place = self.area(cube.center());
        let Some(common) = place.intersect(area) else {
            return;
        };
        for y in common.top..common.bottom {
            for x in common.left..common.right {
                let from = (y - place.top) * (place.right - place.left) + x - place.left;
                let color = cube.pixels[from as usize];
                if color != TRANSPARENT {
                    let to = (y - area.top) * (area.right - area.left) + x - area.left;
                    target[to as usize] = color;
                }
            }
        }
    }

    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        let due = now / STEP_TIME;
        let mut steps = due.saturating_sub(self.steps).min(MAX_STEPS) as i32;
        self.steps = due;
        let mut changes = Vec::new();
        while steps > 0 {
            let Some(mut cube) = self.cube.take() else {
                break;
            };
            let before = self.area(cube.center());
            let done = steps.min(cube.left);
            steps -= done;
            cube.left -= done;
            changes.push(before.union(self.area(cube.center())));
            if cube.left > 0 {
                self.cube = Some(cube);
            } else {
                let mut screen = std::mem::take(&mut self.screen);
                self.draw_cube(&cube, Rect::of_size(self.size), &mut screen);
                self.screen = screen;
                self.corners[cube.corner].height += 3;
                self.next_cube();
            }
        }
        changes
    }

    pub fn idle_time(&self) -> u32 {
        FRAME
    }

    pub fn draw(&self, area: Rect) -> Vec<u32> {
        let mut pixels = area.copy(&self.screen, self.size[0]);
        if let Some(cube) = &self.cube {
            self.draw_cube(cube, area, &mut pixels);
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [i32; 2] = [320, 240];

    fn blocks() -> Blocks {
        let picture = vec![0xffffff; (SIZE[0] * SIZE[1]) as usize];
        Blocks::new(picture, SIZE, 1.0, 7)
    }

    #[test]
    fn coordinates_give_back_the_corner() {
        for corner in &blocks().corners {
            let [u, v, w] = coordinates(corner.point, corner.height);
            assert_eq!([u - v, u + v - 2 * w], corner.point);
            assert_eq!(u + v + w, corner.height);
            assert_eq!(u.min(v).min(w), 0);
        }
    }

    #[test]
    fn the_first_cube_goes_to_the_center() {
        let blocks = blocks();
        let free: Vec<Point> = blocks
            .corners
            .iter()
            .filter(|corner| blocks.is_free(corner))
            .map(|corner| corner.point)
            .collect();
        assert_eq!(free, [[0, 0]]);
    }

    #[test]
    fn cubes_end_up_covering_the_screen() {
        let mut blocks = blocks();
        let mut now = 0;
        while blocks.screen.contains(&0) {
            now += MAX_STEPS * STEP_TIME;
            assert!(!blocks.update(now).is_empty());
            assert!(now < 3_600_000, "holes are left");
        }
    }
}
