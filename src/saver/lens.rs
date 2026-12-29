//! "Lens": a glass sphere bounces in front of a picture.

use super::{Random, Rect};

/// Time of a step, in milliseconds. The original goes as fast as it can.
const STEP_TIME: u32 = 15;
/// Steps that are caught up at once, after a pause.
const MAX_STEPS: u32 = 20;

/// Width of the sphere, and distances from its center to the eye and to the plane
/// where it is drawn, on a screen as high as `super::ORIGINAL_HEIGHT`.
const WIDTH: f64 = 250.0;
const EYE: f64 = 2000.0;
const PLANE: f64 = 1800.0;
const GLASS_INDEX: f64 = 1.5;

type Vector = [f64; 3];

fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn times(a: Vector, factor: f64) -> Vector {
    a.map(|value| value * factor)
}

fn plus(a: Vector, b: Vector) -> Vector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn unit(a: Vector) -> Vector {
    times(a, 1.0 / dot(a, a).sqrt())
}

/// Bends a ray at the surface of the sphere, like the original: only the part
/// along the surface changes. Rays that go through the center are not.
fn refract(ray: Vector, surface: Vector, ratio: f64) -> Option<Vector> {
    let normal = unit(surface);
    let across = times(normal, dot(ray, normal));
    let along = plus(ray, times(across, -1.0));
    (dot(along, along) > f64::EPSILON).then(|| plus(times(along, ratio), across))
}

/// What a pixel of the sphere shows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Seen {
    /// The pixel of the picture at this distance.
    Picture([i32; 2]),
    Nothing,
}

/// The sphere touches the picture, and is centered at the origin.
fn look_through(x: i32, y: i32, width: i32, zoom: f64) -> Seen {
    const SAME: Seen = Seen::Picture([0, 0]);
    let radius = f64::from(width / 2);
    let (eye, plane) = (EYE * zoom, PLANE * zoom);
    let distance = eye - plane;
    let shown = 2.0 * distance * radius / (eye * eye - radius * radius).sqrt();
    let to_pixels = radius / (0.5 * shown * (eye + radius) / distance);
    let place = |value: i32| (f64::from(value - width / 2) + 0.5) * shown / f64::from(width);

    // Where the ray enters.
    let ray = [place(x), place(y), -distance];
    let a = dot(ray, ray);
    let delta = 4.0 * (distance * distance * eye * eye - a * (eye * eye - radius * radius));
    if delta < 0.0 {
        return SAME;
    }
    let length = (2.0 * eye * distance - delta.sqrt()) / (2.0 * a);
    let entry = plus(times(ray, length), [0.0, 0.0, eye]);
    let Some(inside) = refract(unit(ray), entry, 1.0 / GLASS_INDEX) else {
        return SAME;
    };
    // Where it goes out, then reaches the picture.
    let length = -2.0 * dot(inside, entry) / dot(inside, inside);
    let exit = plus(entry, times(inside, length));
    let Some(outside) = refract(unit(inside), exit, GLASS_INDEX) else {
        return SAME;
    };
    if outside[2] >= 0.0 {
        return Seen::Nothing;
    }
    let end = plus(exit, times(outside, -(radius + exit[2]) / outside[2]));
    let pixel = |value: f64| (value * to_pixels).floor() as i32 + width / 2;
    Seen::Picture([pixel(end[0]) - x, pixel(end[1]) - y])
}

pub struct Lens {
    picture: Vec<u32>,
    size: [i32; 2],
    width: i32,
    seen: Vec<Seen>,
    position: [i32; 2],
    speed: [i32; 2],
    steps: u32,
}

impl Lens {
    /// The picture has the size of the screen.
    pub fn new(picture: Vec<u32>, size: [i32; 2], zoom: f64, seed: u32) -> Self {
        let step = (2.0 * zoom).round().max(1.0) as i32;
        let width = ((WIDTH * zoom) as i32 + 3) / 4 * 4;
        let mut random = Random(seed);
        let seen = (0..width * width)
            .map(|index| look_through(index % width, index / width, width, zoom))
            .collect();
        let position = size.map(|length| {
            let room = (length - width - 2 * step).max(1);
            random.below(room as u32) as i32 + step
        });
        let speed = [0, 1].map(|_| if random.below(2) == 0 { step } else { -step });
        Self {
            picture,
            size,
            width,
            seen,
            position,
            speed,
            steps: 0,
        }
    }

    fn area(&self) -> Rect {
        let [left, top] = self.position;
        Rect {
            left,
            top,
            right: left + self.width,
            bottom: top + self.width,
        }
    }

    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        let due = now / STEP_TIME;
        let steps = due.saturating_sub(self.steps).min(MAX_STEPS);
        self.steps = due;
        let before = self.area();
        for _ in 0..steps {
            for axis in 0..2 {
                let next = self.position[axis] + self.speed[axis];
                if next < 0 || next + self.width > self.size[axis] {
                    self.speed[axis] = -self.speed[axis];
                }
                self.position[axis] += self.speed[axis];
            }
        }
        if steps == 0 {
            return Vec::new();
        }
        vec![before.union(self.area())]
    }

    pub fn idle_time(&self) -> u32 {
        STEP_TIME
    }

    pub fn draw(&self, area: Rect) -> Vec<u32> {
        let mut pixels = area.copy(&self.picture, self.size[0]);
        let place = self.area();
        let Some(common) = place.intersect(area) else {
            return pixels;
        };
        let [width, height] = self.size;
        for y in common.top..common.bottom {
            for x in common.left..common.right {
                let index = (y - place.top) * self.width + x - place.left;
                let color = match self.seen[index as usize] {
                    Seen::Picture([dx, dy])
                        if (0..width).contains(&(x + dx)) && (0..height).contains(&(y + dy)) =>
                    {
                        self.picture[((y + dy) * width + x + dx) as usize]
                    }
                    _ => 0,
                };
                let to = (y - area.top) * (area.right - area.left) + x - area.left;
                pixels[to as usize] = color;
            }
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Places seen in the original program.
    #[test]
    fn the_sphere_enlarges_its_center() {
        let width = 252;
        let seen = |x, y| match look_through(x, y, width, 1.0) {
            Seen::Picture([dx, dy]) => [x + dx, y + dy],
            Seen::Nothing => panic!("nothing is seen"),
        };
        // Out of the sphere.
        assert_eq!(seen(0, 0), [0, 0]);
        let line: Vec<i32> = (0..width)
            .step_by(25)
            .map(|x| seen(x, width / 2)[0])
            .collect();
        assert_eq!(line, [11, 68, 90, 105, 116, 125, 135, 146, 160, 182, 232]);
    }

    #[test]
    fn the_sphere_stays_on_the_screen() {
        let size = [400, 300];
        let mut lens = Lens::new(vec![1; 400 * 300], size, 0.5, 3);
        for frame in 1..2000 {
            assert_eq!(lens.update(frame * STEP_TIME).len(), 1);
            let area = lens.area();
            assert_eq!(area.intersect(Rect::of_size(size)), Some(area));
        }
    }

    #[test]
    fn tiny_screens_are_accepted() {
        let mut lens = Lens::new(vec![1; 12], [4, 3], 0.005, 3);
        lens.update(1000);
        assert_eq!(lens.draw(Rect::of_size([4, 3])).len(), 12);
    }
}
