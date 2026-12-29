//! Drawn characters and pictures that move over a plain background: Cathy,
//! Doonesbury, FoxTrot, Garfield and PhotoDisc. All of them have the same clock,
//! and their pictures are never resized.

use std::f64::consts::PI;

use super::original::{Original, Picture, Resources};
use super::{Random, Rect};

/// Time of a step, in milliseconds.
const STEP_TIME: u32 = 75;
/// Steps that are caught up at once, after a pause.
const MAX_STEPS: u32 = 20;

struct Canvas {
    size: [i32; 2],
    pixels: Vec<u32>,
}

impl Canvas {
    fn new(size: [i32; 2], color: u32) -> Self {
        Self {
            size,
            pixels: vec![color; (size[0] * size[1]) as usize],
        }
    }

    /// Changes the pixels that a frame of a picture covers.
    fn blend(
        &mut self,
        picture: &Picture,
        frame: i32,
        [left, top]: [i32; 2],
        mix: impl Fn(u32, u32) -> u32,
    ) {
        let Some(area) = place(picture, [left, top]).intersect(Rect::of_size(self.size)) else {
            return;
        };
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                if let Some(color) = picture.pixel(frame, x - left, y - top) {
                    let pixel = &mut self.pixels[(y * self.size[0] + x) as usize];
                    *pixel = mix(*pixel, color);
                }
            }
        }
    }

    fn paint(&mut self, picture: &Picture, frame: i32, position: [i32; 2]) {
        self.blend(picture, frame, position, |_, color| color);
    }
}

fn place(picture: &Picture, [left, top]: [i32; 2]) -> Rect {
    Rect {
        left,
        top,
        right: left + picture.width,
        bottom: top + picture.height,
    }
}

trait Scene {
    /// Moves everything, draws it, and tells which parts are drawn.
    fn step(&mut self, canvas: &mut Canvas, random: &mut Random) -> Vec<Rect>;

    /// The sound that started since the previous call.
    fn take_sound(&mut self) -> Option<&[u8]> {
        None
    }
}

struct Heart {
    picture: usize,
    speed: [i32; 2],
    position: [i32; 2],
}

/// Hearts bounce on each other and on the borders.
struct Cathy {
    pictures: Vec<Picture>,
    hearts: Vec<Heart>,
    background: u32,
}

impl Cathy {
    /// Pairs of hearts.
    const PAIRS: usize = 5;

    fn new(resources: &Resources, size: [i32; 2], random: &mut Random) -> Result<Self, String> {
        let mut speed = || {
            let value = random.below(10) as i32 + 1;
            if random.below(2) == 0 { value } else { -value }
        };
        let speeds: Vec<_> = (0..=Self::PAIRS * 2).map(|_| [speed(), speed()]).collect();
        // Cathy herself is the last one, above the others.
        let pictures = (0..Self::PAIRS * 2).map(|index| index % 2).chain([2]);
        Ok(Self {
            pictures: vec![
                resources.masked(129, 125, 1)?,
                resources.masked(128, 124, 1)?,
                resources.masked(126, 127, 1)?,
            ],
            hearts: pictures
                .zip(speeds)
                .map(|(picture, speed)| Heart {
                    picture,
                    speed,
                    position: size
                        .map(|length| random.below((length - 20).max(1) as u32) as i32 + 10),
                })
                .collect(),
            background: resources.color(133, 0xcd)?,
        })
    }

    fn place(&self, index: usize) -> Rect {
        let heart = &self.hearts[index];
        place(&self.pictures[heart.picture], heart.position)
    }

    /// The direction (0 or 1) that must change, and its new sign.
    fn bounce(&self, index: usize, size: [i32; 2], random: &mut Random) -> Option<(usize, i32)> {
        let rect = self.place(index);
        let [vx, vy] = self.hearts[index].speed;
        let x = rect.left + (rect.right - rect.left) / 2 + vx;
        let y = rect.top + (rect.bottom - rect.top) / 2 + vy;
        let meets = (0..self.hearts.len()).any(|other| {
            let rect = self.place(other);
            other != index && rect.left < x && x < rect.right && rect.top < y && y < rect.bottom
        });
        if meets {
            return Some(if random.below(2) == 0 {
                (0, if vx > 0 { -1 } else { 1 })
            } else {
                (1, if vy >= 0 { -1 } else { 1 })
            });
        }
        if vy < 0 && rect.top + vy < 0 {
            Some((1, 1))
        } else if vy > 0 && rect.bottom + vy > size[1] {
            Some((1, -1))
        } else if vx < 0 && rect.left + vx < 0 {
            Some((0, 1))
        } else if vx > 0 && rect.right + vx > size[0] {
            Some((0, -1))
        } else {
            None
        }
    }
}

impl Scene for Cathy {
    fn step(&mut self, canvas: &mut Canvas, random: &mut Random) -> Vec<Rect> {
        let mut changes = Vec::new();
        for index in 0..self.hearts.len() {
            let before = self.place(index);
            if let Some((direction, sign)) = self.bounce(index, canvas.size, random) {
                self.hearts[index].speed[direction] = sign * (random.below(10) as i32 + 1);
            }
            let heart = &mut self.hearts[index];
            for (position, speed) in heart.position.iter_mut().zip(heart.speed) {
                *position += speed;
            }
            changes.push(before.union(self.place(index)));
        }
        canvas.pixels.fill(self.background);
        for heart in &self.hearts {
            canvas.paint(&self.pictures[heart.picture], 0, heart.position);
        }
        changes
    }
}

/// A picture at a time, somewhere over a pattern.
struct Doonesbury {
    pictures: Vec<Picture>,
    pattern: Picture,
    steps: usize,
    current: usize,
    shown: Option<Rect>,
}

impl Doonesbury {
    /// Steps between two pictures.
    const PERIOD: usize = 60;

    fn new(resources: &Resources) -> Result<Self, String> {
        let opaque = |name| Ok(Picture::new(&resources.image(name)?, 1, |_, _| false));
        Ok(Self {
            pictures: (158..=163).map(opaque).collect::<Result<_, String>>()?,
            pattern: opaque(173)?,
            steps: 0,
            current: 0,
            shown: None,
        })
    }
}

impl Scene for Doonesbury {
    fn step(&mut self, canvas: &mut Canvas, random: &mut Random) -> Vec<Rect> {
        let is_due = self.steps.is_multiple_of(Self::PERIOD);
        self.steps += 1;
        if !is_due {
            return Vec::new();
        }
        // The first one is the second picture, as in the original.
        self.current = (self.current + 1) % self.pictures.len();
        let picture = &self.pictures[self.current];
        let [width, height] = canvas.size;
        for y in (0..height).step_by(self.pattern.height as usize) {
            for x in (0..width).step_by(self.pattern.width as usize) {
                canvas.paint(&self.pattern, 0, [x, y]);
            }
        }
        let position = [width - picture.width, height - picture.height]
            .map(|room| random.below(room.max(0) as u32) as i32);
        canvas.paint(picture, 0, position);
        let place = place(picture, position);
        match self.shown.replace(place) {
            Some(before) => vec![before, place],
            None => vec![Rect::of_size(canvas.size)],
        }
    }
}

/// A plane crosses the sky again and again, and leaves clouds behind it.
struct FoxTrot {
    plane: Picture,
    cloud: Picture,
    sky: Canvas,
    background: u32,
    position: [i32; 2],
    to_right: bool,
    shown: Option<Rect>,
    /// Since the sky was last cleared.
    steps: i32,
}

impl FoxTrot {
    /// Steps between two clouds, and size of a step.
    const CLOUD_PERIOD: i32 = 7;
    const SPEED: i32 = 12;
    /// The sky is cleared when the plane leaves, after so many steps.
    const CLEAR_PERIOD: i32 = 3200;
    /// Pictures of the plane in each direction, and of clouds.
    const PLANES: i32 = 3;
    const CLOUDS: i32 = 3;

    fn new(resources: &Resources, size: [i32; 2]) -> Result<Self, String> {
        let background = resources.color(124, 0x87)?;
        Ok(Self {
            plane: resources.masked(119, 121, Self::PLANES * 2)?,
            cloud: resources.masked(118, 120, Self::CLOUDS)?,
            sky: Canvas::new(size, background),
            background,
            position: [0, size[1] / 3],
            to_right: true,
            shown: None,
            steps: 0,
        })
    }
}

impl Scene for FoxTrot {
    fn step(&mut self, canvas: &mut Canvas, random: &mut Random) -> Vec<Rect> {
        let size @ [width, height] = canvas.size;
        let [x, y] = self.position;
        let mut changes = Vec::from_iter(self.shown);
        let is_gone = y + self.plane.height < 0
            || (self.to_right && x > width)
            || (!self.to_right && x + self.plane.width < 0);
        if is_gone {
            self.to_right = !self.to_right;
            let mut along = |length: i32| random.below((length - 30).max(1) as u32) as i32 + 15;
            let [from_side, from_bottom] = [along(height), along(width)];
            self.position = if (random.below((width + height) as u32) as i32) < width {
                [from_bottom, height]
            } else {
                [if self.to_right { 0 } else { width }, from_side]
            };
        }
        let [x, y] = self.position;
        let is_cleared = is_gone && self.steps >= Self::CLEAR_PERIOD;
        if is_cleared {
            self.sky.pixels.fill(self.background);
            changes.push(Rect::of_size(size));
        }
        if self.steps % Self::CLOUD_PERIOD == 0 {
            let left = if self.to_right {
                x - self.cloud.width
            } else {
                x + self.plane.width
            };
            let position = [left, y + self.plane.height];
            let frame = random.below(Self::CLOUDS as u32) as i32;
            self.sky.paint(&self.cloud, frame, position);
            changes.push(place(&self.cloud, position));
        }
        canvas.pixels.copy_from_slice(&self.sky.pixels);
        let side = if self.to_right { 0 } else { Self::PLANES };
        let frame = self.steps % Self::PLANES + side;
        canvas.paint(&self.plane, frame, self.position);
        let place = place(&self.plane, self.position);
        self.shown = Some(place);
        changes.push(place);

        self.steps = if is_cleared { 0 } else { self.steps + 1 };
        let speed = if self.to_right {
            Self::SPEED
        } else {
            -Self::SPEED
        };
        self.position = [x + speed, y - Self::SPEED];
        changes
    }
}

/// How high a character jumps, and from where.
#[derive(Clone, Copy)]
struct Jump {
    ground: i32,
    height: i32,
    period: i32,
}

impl Jump {
    fn at(self, step: i32) -> i32 {
        let angle = f64::from(step) * PI / f64::from(self.period);
        self.ground - ((angle.sin() * f64::from(self.height)) as i32).abs()
    }
}

/// Garfield, then Odie, cross the screen on pogo sticks.
struct Garfield {
    /// Each one has a picture in the air, and one on the ground.
    pictures: [Picture; 2],
    background: u32,
    lefts: [i32; 2],
    jumps: [Jump; 2],
    places: [Option<Rect>; 2],
    steps: i32,
    /// Played when one of them touches the ground.
    sound: Option<Vec<u8>>,
    landed: bool,
}

impl Garfield {
    const SPEED: i32 = 5;
    /// Steps between Garfield and Odie.
    const DELAY: i32 = 80;

    fn new(resources: &Resources, size: [i32; 2]) -> Result<Self, String> {
        let jump = Jump {
            ground: 200,
            height: 200,
            period: 30,
        };
        Ok(Self {
            pictures: [
                resources.masked(123, 124, 2)?,
                resources.masked(125, 126, 2)?,
            ],
            background: resources.color(133, 0x27)?,
            lefts: [size[0]; 2],
            jumps: [jump; 2],
            places: [None; 2],
            steps: 0,
            sound: resources.sound(131),
            landed: false,
        })
    }
}

impl Scene for Garfield {
    fn step(&mut self, canvas: &mut Canvas, random: &mut Random) -> Vec<Rect> {
        let [width, height] = canvas.size;
        // The width of Garfield is used for both.
        let is_gone = |left| left + self.pictures[0].width - Self::SPEED <= 0;
        let [first, second] = self.lefts.map(is_gone);
        if first {
            let room = (f64::from(height) * 0.75) as u32;
            self.lefts[0] = width;
            self.jumps[0] = Jump {
                ground: random.below(room) as i32 + 30,
                height: random.below(room) as i32 + 30,
                period: random.below(40) as i32 + 10,
            };
        }
        if second {
            self.lefts[1] = width;
            self.jumps[1] = self.jumps[0];
        }
        canvas.pixels.fill(self.background);
        let mut changes = Vec::new();
        for (index, step) in [self.steps, self.steps - Self::DELAY]
            .into_iter()
            .enumerate()
        {
            if index == 1 && step <= 0 {
                continue;
            }
            self.lefts[index] -= Self::SPEED;
            let jump = self.jumps[index];
            let position = [self.lefts[index], jump.at(step)];
            let lands = step % jump.period == 0;
            self.landed |= lands;
            let frame = i32::from(lands);
            canvas.paint(&self.pictures[index], frame, position);
            let place = place(&self.pictures[index], position);
            changes.extend(self.places[index].replace(place));
            changes.push(place);
        }
        self.steps += 1;
        changes
    }

    fn take_sound(&mut self) -> Option<&[u8]> {
        std::mem::take(&mut self.landed)
            .then_some(self.sound.as_deref())
            .flatten()
    }
}

struct Photo {
    picture: usize,
    position: [i32; 2],
    /// Steps left.
    life: i32,
    /// In percents.
    opacity: i32,
}

/// Photos appear and disappear over each other.
struct PhotoDisc {
    pictures: Vec<Picture>,
    photos: [Option<Photo>; 10],
    next: usize,
    steps: i32,
}

impl PhotoDisc {
    /// Steps between two photos.
    const PERIOD: i32 = 49;
    const LIFE: i32 = 148;
    /// A photo appears until this one, and starts to disappear at the second one.
    const SHOWN: i32 = 99;
    const HIDDEN: i32 = 50;
    const TRANSPARENT: u32 = 0xff_00ff;

    fn new(resources: &Resources) -> Result<Self, String> {
        let photo = |name| {
            let is_transparent = |_, color| color == Self::TRANSPARENT;
            Ok(Picture::new(&resources.image(name)?, 1, is_transparent))
        };
        Ok(Self {
            pictures: (161..=174).map(photo).collect::<Result<_, String>>()?,
            photos: std::array::from_fn(|_| None),
            next: 0,
            steps: 0,
        })
    }

    fn mix(below: u32, above: u32, opacity: i32) -> u32 {
        let part = |shift: u32| {
            let [below, above] = [below, above].map(|color| (color >> shift & 0xff) as i32);
            ((below * (100 - opacity) + above * opacity) / 100) as u32
        };
        part(16) << 16 | part(8) << 8 | part(0)
    }
}

impl Scene for PhotoDisc {
    fn step(&mut self, canvas: &mut Canvas, random: &mut Random) -> Vec<Rect> {
        let mut changes = Vec::new();
        for slot in &mut self.photos {
            let Some(photo) = slot else { continue };
            photo.life -= 1;
            let speed = match photo.life {
                Self::SHOWN.. => 2,
                Self::HIDDEN.. => 0,
                _ => -2,
            };
            photo.opacity = (photo.opacity + speed).clamp(0, 100);
            if speed != 0 {
                changes.push(place(&self.pictures[photo.picture], photo.position));
            }
            if photo.life < 1 {
                *slot = None;
            }
        }
        if self.steps % Self::PERIOD == 0
            && let Some(slot) = self.photos.iter_mut().find(|slot| slot.is_none())
        {
            let picture = &self.pictures[self.next];
            let position = [
                canvas.size[0] - picture.width,
                canvas.size[1] - picture.height,
            ]
            .map(|room| random.below(room.max(1) as u32) as i32);
            changes.push(place(picture, position));
            *slot = Some(Photo {
                picture: self.next,
                position,
                life: Self::LIFE,
                opacity: 2,
            });
            self.next = (self.next + 1) % self.pictures.len();
        }
        self.steps += 1;
        if !changes.is_empty() {
            canvas.pixels.fill(0);
            for photo in self.photos.iter().flatten() {
                let picture = &self.pictures[photo.picture];
                canvas.blend(picture, 0, photo.position, |below, above| {
                    Self::mix(below, above, photo.opacity)
                });
            }
        }
        changes
    }
}

pub struct Sprites {
    scene: Box<dyn Scene>,
    canvas: Canvas,
    random: Random,
    steps: u32,
    now: u32,
}

impl Sprites {
    pub fn new(resources: &Resources, size: [i32; 2], seed: u32) -> Result<Self, String> {
        let mut random = Random(seed);
        let scene: Box<dyn Scene> = match resources.original {
            Original::Cathy => Box::new(Cathy::new(resources, size, &mut random)?),
            Original::Doonesbury => Box::new(Doonesbury::new(resources)?),
            Original::FoxTrot => Box::new(FoxTrot::new(resources, size)?),
            Original::Garfield => Box::new(Garfield::new(resources, size)?),
            Original::PhotoDisc => Box::new(PhotoDisc::new(resources)?),
            Original::Peanuts | Original::WaterWaves => return Err("no sprites".to_owned()),
        };
        let mut sprites = Self {
            scene,
            canvas: Canvas::new(size, 0),
            random,
            steps: 0,
            now: 0,
        };
        sprites.step();
        Ok(sprites)
    }

    fn step(&mut self) -> Vec<Rect> {
        self.scene.step(&mut self.canvas, &mut self.random)
    }

    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        self.now = now;
        let steps = now / STEP_TIME;
        let late = steps.saturating_sub(self.steps).min(MAX_STEPS);
        self.steps = steps;
        (0..late).flat_map(|_| self.step()).collect()
    }

    pub fn take_sound(&mut self) -> Option<&[u8]> {
        self.scene.take_sound()
    }

    pub fn idle_time(&self) -> u32 {
        STEP_TIME - self.now % STEP_TIME
    }

    pub fn draw(&self, area: Rect) -> Vec<u32> {
        area.copy(&self.canvas.pixels, self.canvas.size[0])
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};

    use super::*;

    const SIZE: [i32; 2] = [200, 150];

    /// Transparent on the left of each frame.
    fn picture(width: u32, height: u32, frames: i32) -> Picture {
        let image = RgbImage::from_fn(width, height, |x, y| Rgb([x as u8, y as u8, 200]));
        let side = width as usize / frames as usize;
        Picture::new(&image, frames, |index, _| index % side < 3)
    }

    /// The parts that are said to change must cover all what does.
    fn check(mut scene: impl Scene, steps: usize) {
        let mut random = Random(5);
        let mut canvas = Canvas::new(SIZE, 0);
        scene.step(&mut canvas, &mut random);
        for step in 0..steps {
            let before = canvas.pixels.clone();
            let changes = scene.step(&mut canvas, &mut random);
            for (index, (old, new)) in before.iter().zip(&canvas.pixels).enumerate() {
                let (x, y) = (index as i32 % SIZE[0], index as i32 / SIZE[0]);
                let is_told = changes.iter().any(|area| {
                    (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
                });
                assert!(old == new || is_told, "step {step}, at {x} {y}");
            }
        }
    }

    #[test]
    fn hearts_change_what_they_cover() {
        let hearts = (0..4).map(|index| Heart {
            picture: index as usize % 2,
            speed: [3 - index, 2 + index],
            position: [index * 30, 20],
        });
        check(
            Cathy {
                pictures: vec![picture(20, 15, 1), picture(30, 22, 1)],
                hearts: hearts.collect(),
                background: 7,
            },
            300,
        );
    }

    #[test]
    fn pictures_change_what_they_cover() {
        check(
            Doonesbury {
                pictures: vec![picture(60, 40, 1), picture(70, 30, 1)],
                pattern: picture(33, 33, 1),
                steps: 0,
                current: 0,
                shown: None,
            },
            200,
        );
    }

    #[test]
    fn the_plane_changes_what_it_covers() {
        check(
            FoxTrot {
                plane: picture(240, 30, FoxTrot::PLANES * 2),
                cloud: picture(45, 12, FoxTrot::CLOUDS),
                sky: Canvas::new(SIZE, 7),
                background: 7,
                position: [0, 50],
                to_right: true,
                shown: None,
                steps: FoxTrot::CLEAR_PERIOD - 100,
            },
            300,
        );
    }

    #[test]
    fn characters_change_what_they_cover() {
        let jump = Jump {
            ground: 90,
            height: 60,
            period: 30,
        };
        check(
            Garfield {
                pictures: [picture(60, 40, 2), picture(40, 40, 2)],
                background: 7,
                lefts: [SIZE[0]; 2],
                jumps: [jump; 2],
                places: [None; 2],
                steps: 0,
                sound: None,
                landed: false,
            },
            300,
        );
    }

    #[test]
    fn landings_are_heard() {
        let jump = Jump {
            ground: 90,
            height: 60,
            period: 30,
        };
        let mut scene = Garfield {
            pictures: [picture(60, 40, 2), picture(40, 40, 2)],
            background: 7,
            // Far enough to keep the same jumps.
            lefts: [10_000; 2],
            jumps: [jump; 2],
            places: [None; 2],
            steps: 0,
            sound: Some(vec![1]),
            landed: false,
        };
        let mut canvas = Canvas::new(SIZE, 0);
        let heard: Vec<i32> = (0..150)
            .filter(|_| {
                scene.step(&mut canvas, &mut Random(5));
                scene.take_sound().is_some()
            })
            .collect();
        // Garfield every 30 steps, then Odie too, 80 steps later.
        assert_eq!(heard, [0, 30, 60, 90, 110, 120, 140]);
        assert!(scene.take_sound().is_none());
    }

    #[test]
    fn photos_change_what_they_cover() {
        check(
            PhotoDisc {
                pictures: vec![picture(90, 70, 1), picture(250, 60, 1)],
                photos: std::array::from_fn(|_| None),
                next: 0,
                steps: 0,
            },
            400,
        );
    }
}
