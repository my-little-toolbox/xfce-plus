//! "Organic Art": copies of one or two small objects make shapes that never stop
//! moving in front of a picture.
//!
//! X goes to the right, y to the top and z away from the eye. Points are rows,
//! that matrices multiply from the right.

use std::collections::HashMap;

use image::RgbImage;
use image::imageops::{FilterType, resize};

use super::{Random, Rect};

/// Time between two pictures, in milliseconds.
const PERIOD: u32 = 33;
/// Steps of time in a second, before the speed of the scene.
const RATE: f64 = 20.0;
/// The scene starts at one of these steps, and the textures at one of those.
const STARTS: u32 = 1_000_000;
const TEXTURE_STARTS: u32 = 0x8000;

/// Distance of the eye, and of the nearest thing it sees.
const EYE: f32 = 3.0;
const NEAR: f32 = 1.0;
/// Shape of the screens that these scenes were made for.
const ASPECT: f32 = 4.0 / 3.0;

/// The largest side of an object, before the scale of the scene.
const SIDE: f32 = 3.0;

/// The light comes from everywhere, from the top right behind the eye, and in some
/// scenes from a lamp.
const AMBIENT: f32 = 0.2;
const TO_LIGHT: Point = [0.577_350_3, 0.577_350_3, -0.577_350_3];
const LAMP: Point = [-1.0, 0.0, -2.0];
const LAMP_LIGHT: f32 = 0.5;
const SHININESS: i32 = 18;

/// Where the light throws the shadow of a point.
const SHADOW: Matrix = [
    [1.0, 0.0, 0.0],
    [-10.0 / 13.0, 3.0 / 13.0, 10.0 / 13.0],
    [3.0 / 13.0, 3.0 / 13.0, 10.0 / 13.0],
    [-11.0 / 13.0, -11.0 / 13.0, 11.0 / 13.0],
];

/// No scene comes close to these.
const MAX_COUNT: f64 = 100.0;
const MAX_POINTS: usize = 100_000;
const MAX_TEXTURE: u32 = 1024;

type Point = [f32; 3];
/// Three rows for the axes, then one for the place.
type Matrix = [Point; 4];

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|axis| a[axis] + b[axis])
}

fn subtract(a: Point, b: Point) -> Point {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

fn times(a: Point, factor: f32) -> Point {
    a.map(|value| value * factor)
}

fn unit(a: Point) -> Point {
    let length = dot(a, a).sqrt();
    if length > 0.0 {
        times(a, 1.0 / length)
    } else {
        a
    }
}

/// Turns a vector, without moving it.
fn turn(vector: Point, matrix: &Matrix) -> Point {
    std::array::from_fn(|axis| (0..3).map(|row| vector[row] * matrix[row][axis]).sum())
}

fn place(point: Point, matrix: &Matrix) -> Point {
    add(turn(point, matrix), matrix[3])
}

/// Applies the first matrix, then the second.
fn then(first: &Matrix, second: &Matrix) -> Matrix {
    [
        turn(first[0], second),
        turn(first[1], second),
        turn(first[2], second),
        place(first[3], second),
    ]
}

fn chain(matrices: &[Matrix]) -> Matrix {
    let still = scaling(1.0);
    matrices.iter().fold(still, |all, next| then(&all, next))
}

fn scaling(scale: f64) -> Matrix {
    let scale = scale as f32;
    [
        [scale, 0.0, 0.0],
        [0.0, scale, 0.0],
        [0.0, 0.0, scale],
        [0.0; 3],
    ]
}

fn lift(y: f64) -> Matrix {
    let mut matrix = scaling(1.0);
    matrix[3][1] = y as f32;
    matrix
}

fn turn_x(degrees: f64) -> Matrix {
    let (sin, cos) = sin_cos(degrees);
    [[1.0, 0.0, 0.0], [0.0, cos, sin], [0.0, -sin, cos], [0.0; 3]]
}

fn turn_y(degrees: f64) -> Matrix {
    let (sin, cos) = sin_cos(degrees);
    [[cos, 0.0, -sin], [0.0, 1.0, 0.0], [sin, 0.0, cos], [0.0; 3]]
}

fn turn_z(degrees: f64) -> Matrix {
    let (sin, cos) = sin_cos(degrees);
    [[cos, sin, 0.0], [-sin, cos, 0.0], [0.0, 0.0, 1.0], [0.0; 3]]
}

/// Turns around a vertical axis at a distance.
fn bend(degrees: f64, distance: f64) -> Matrix {
    let mut matrix = turn_y(degrees);
    let axis = [distance as f32, 0.0, 0.0];
    matrix[3] = subtract(turn(axis, &matrix), axis);
    matrix
}

fn sin_cos(degrees: f64) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (sin as f32, cos as f32)
}

fn sin(degrees: f64) -> f64 {
    degrees.to_radians().sin()
}

/// Oscillations of a scene, from the fastest to the slowest.
struct Waves([f64; 8]);

impl Waves {
    fn at(time: f64) -> Self {
        Self([1.0, 1.9, 3.1, 4.1, 5.1, 7.9, 12.0, 15.95].map(|slowness| sin(time / slowness)))
    }
}

/// How the objects are arranged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    /// Arms around the center, whose number changes for the first one.
    Horns,
    Arms,
    /// One or two spirals.
    Spirals,
    Helix,
}

/// Which object is where.
type Piece = (usize, Matrix);

#[derive(Clone, Copy, Debug)]
struct Shape {
    form: Form,
    branches: f64,
    ribs: f64,
}

impl Shape {
    fn pieces(&self, time: f64) -> Vec<Piece> {
        let Waves([w0, w1, w2, w3, w4, w5, _, w7]) = Waves::at(time);
        let is_spiral = matches!(self.form, Form::Spirals | Form::Helix);
        let ribs = match self.form {
            Form::Horns | Form::Arms => self.ribs,
            Form::Spirals => 0.1 + 0.5 * (w0 + 1.0) * self.ribs,
            Form::Helix => 0.01 + 0.5 * (w0 + 1.0) * self.ribs,
        };
        // Where a piece is along its arm: one is the end.
        let along = |u: f64| match self.form {
            Form::Horns | Form::Arms => chain(&[
                scaling(0.5_f64.powf(u)),
                lift(0.6 * u),
                scaling((1.0 - 0.5 * w3).powf(u)),
                bend((420.0 + 90.0 * (w1 + w0)) * u, 0.2 * w0),
                turn_z(90.0 * w2 * u),
            ]),
            Form::Spirals => chain(&[
                lift((w2 + 1.2) * u),
                bend(1080.0 * (w2 + w1) * u, 0.5 * (w3 + w0)),
            ]),
            Form::Helix => chain(&[lift((w3 + 1.0) * u), bend(720.0 * w1 * u, 0.0)]),
        };
        let base = if is_spiral {
            chain(&[
                lift(-1.0),
                turn_y(180.0 * (w5 + w4)),
                turn_z(180.0 * (w5 + w3)),
                turn_x(180.0 * w4),
            ])
        } else {
            chain(&[lift(0.2 * w5), turn_y(90.0 * w7)])
        };
        let turned = |degrees: f64| then(&base, &turn_z(degrees));
        let arms: Vec<Matrix> = match self.form {
            Form::Helix => vec![base],
            Form::Spirals => vec![base, turned(180.0)],
            Form::Horns | Form::Arms => {
                let branches = if self.form == Form::Horns {
                    (w7 + w5 + 2.0) * 0.25 * self.branches
                } else {
                    self.branches
                };
                let step = 360.0 / (branches + 2.0);
                // The last one goes past the first.
                let count = (360.0 / step).ceil() as u32;
                (1..=count)
                    .map(|arm| turned(step * f64::from(arm)))
                    .collect()
            }
        };
        let mut pieces = Vec::new();
        for arm in &arms {
            let mut piece = |object, u| pieces.push((object, then(&along(u), arm)));
            for rib in 0..ribs.ceil() as u32 {
                piece(0, f64::from(rib) / ribs);
            }
            piece(0, 1.0);
            match self.form {
                Form::Horns | Form::Arms => piece(1, 1.0),
                Form::Spirals => {
                    let (place, length) = ((w1 + 1.0) * 0.5, (ribs + 2.0) / ribs);
                    piece(1, place * length);
                    piece(1, (1.0 - place) * length);
                }
                Form::Helix => {}
            }
        }
        pieces
    }
}

/// How a texture is laid on an object.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Wrap {
    /// Around a sphere, this number of times.
    Sphere(f32),
    /// As a reflection of what is around.
    Chrome,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shader {
    Flat,
    Smooth,
    Wires,
}

#[derive(Clone, Copy, Debug)]
struct Vertex {
    point: Point,
    normal: Point,
}

struct Mesh {
    vertices: Vec<Vertex>,
    triangles: Vec<[usize; 3]>,
}

/// Words of a text file of DirectX: names, texts, numbers and braces.
struct Words<'a>(std::iter::Peekable<std::vec::IntoIter<&'a str>>);

impl<'a> Words<'a> {
    fn new(text: &'a str) -> Self {
        let mut words = Vec::new();
        for line in text.lines() {
            let end = line.find("//").or_else(|| line.find('#'));
            let mut line = &line[..end.unwrap_or(line.len())];
            while let Some(start) =
                line.find(|c: char| !c.is_whitespace() && !matches!(c, ';' | ','))
            {
                line = &line[start..];
                let end = if line.starts_with(['{', '}']) {
                    1
                } else {
                    line.find(|c: char| c.is_whitespace() || matches!(c, ';' | ',' | '{' | '}'))
                        .unwrap_or(line.len())
                };
                words.push(&line[..end]);
                line = &line[end..];
            }
        }
        Self(words.into_iter().peekable())
    }

    /// Goes to the start of a block, and past its name.
    fn enter(&mut self, block: &str) -> Option<()> {
        let mut previous = "";
        loop {
            let word = self.0.next()?;
            if word == block && previous != "template" {
                // It may have a name.
                if self.0.next()? != "{" && self.0.next()? != "{" {
                    return None;
                }
                return Some(());
            }
            previous = word;
        }
    }

    fn count(&mut self) -> Option<usize> {
        self.0
            .next()?
            .parse()
            .ok()
            .filter(|&count| count <= MAX_POINTS)
    }

    fn points(&mut self) -> Option<Vec<Point>> {
        let mut number = || {
            let number: f32 = self.0.next()?.parse().ok()?;
            number.is_finite().then_some(number)
        };
        let count = number()? as usize;
        (0..count.min(MAX_POINTS))
            .map(|_| Some([number()?, number()?, number()?]))
            .collect()
    }

    /// Numbers of the corners of each face.
    fn faces(&mut self, limit: usize) -> Option<Vec<Vec<usize>>> {
        let count = self.count()?;
        (0..count)
            .map(|_| {
                let corners = self.count()?;
                (0..corners)
                    .map(|_| self.count().filter(|&corner| corner < limit))
                    .collect()
            })
            .collect()
    }
}

impl Mesh {
    /// Reads the first mesh of a file, scaled so that its largest side is known.
    fn read(file: &[u8], scale: f32) -> Option<Self> {
        let text = String::from_utf8_lossy(file);
        if !text.starts_with("xof ") {
            return None;
        }
        let mut words = Words::new(&text);
        words.enter("Mesh")?;
        let points = words.points()?;
        let faces = words.faces(points.len())?;
        words.enter("MeshNormals")?;
        let normals = words.points()?;
        let face_normals = words.faces(normals.len())?;
        if faces.len() != face_normals.len() {
            return None;
        }
        let side = (0..3)
            .map(|axis| {
                let values = points.iter().map(|point| point[axis]);
                values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min)
            })
            .fold(0.0, f32::max);
        if side <= 0.0 {
            return None;
        }
        let scale = SIDE / side * scale;
        let mut known = HashMap::new();
        let mut mesh = Self {
            vertices: Vec::new(),
            triangles: Vec::new(),
        };
        for (corners, normal_numbers) in faces.iter().zip(&face_normals) {
            if corners.len() != normal_numbers.len() {
                return None;
            }
            let corners: Vec<usize> = corners
                .iter()
                .zip(normal_numbers)
                .map(|corner| {
                    *known.entry(corner).or_insert_with(|| {
                        mesh.vertices.push(Vertex {
                            point: times(points[*corner.0], scale),
                            normal: unit(normals[*corner.1]),
                        });
                        mesh.vertices.len() - 1
                    })
                })
                .collect();
            for index in 2..corners.len() {
                mesh.triangles
                    .push([corners[0], corners[index - 1], corners[index]]);
            }
        }
        Some(mesh)
    }
}

/// A picture whose sides are powers of two.
struct Texture {
    size: [u32; 2],
    pixels: Vec<[f32; 3]>,
}

impl Texture {
    fn new(picture: &RgbImage) -> Self {
        let size = [picture.width(), picture.height()]
            .map(|side| side.clamp(1, MAX_TEXTURE).next_power_of_two());
        let picture = resize(picture, size[0], size[1], FilterType::Nearest);
        Self {
            size,
            pixels: picture.pixels().map(|p| p.0.map(f32::from)).collect(),
        }
    }

    /// The nearest pixel. The picture is repeated after its right and bottom.
    fn at(&self, [u, v]: [f32; 2]) -> [f32; 3] {
        let [width, height] = self.size;
        let x = (u * width as f32) as u32 & (width - 1);
        let y = (v * height as f32) as u32 & (height - 1);
        self.pixels[(y * width + x) as usize]
    }
}

struct Object {
    mesh: Mesh,
    texture: Option<Texture>,
    wrap: Wrap,
    shader: Shader,
    color: Point,
    /// How much the texture moves.
    change: f64,
    /// When it started.
    start: f64,
}

impl Object {
    /// Where each vertex is in the texture. The object is seen from the eye through
    /// the matrix.
    fn wrapped(&self, time: f64, view: &Matrix) -> Vec<[f32; 2]> {
        if self.texture.is_none() {
            return vec![[0.0; 2]; self.mesh.vertices.len()];
        }
        let time = self.start + time;
        let change = self.change;
        let around = |x: f32, y: f32| x.atan2(y) / std::f32::consts::TAU;
        let down = |z: f32| -z.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
        match self.wrap {
            Wrap::Sphere(times) => {
                let (mut origin, mut axis, mut times) = ([0.0; 3], [0.0, 1.0, 0.0], times);
                if change > 0.04 {
                    let size = 0.7 * change;
                    let turn = 4.0 * change * time;
                    let angle = size * 180.0 * 0.494_444_43 * sin(time);
                    origin =
                        [1.9, 3.0, 5.2].map(|slowness| (0.3 * size * sin(turn / slowness)) as f32);
                    let (sin, cos) = sin_cos(angle);
                    axis = [0.0, cos, sin];
                    times *= 2.0;
                }
                let back = [0.0, 0.0, -1.0];
                let up = unit(subtract(back, self::times(axis, dot(back, axis))));
                let right = cross(up, axis);
                let place = |vertex: &Vertex| {
                    let point = unit(subtract(vertex.point, origin));
                    [
                        around(dot(point, right), dot(point, up)) * times,
                        down(dot(point, axis)) * times,
                    ]
                };
                self.mesh.vertices.iter().map(place).collect()
            }
            Wrap::Chrome => {
                let turn = change * time;
                let origin = [3.1 * turn, 100.0 + 4.5 * turn, 200.0 + 6.1 * turn]
                    .map(|angle| (6.0 * change * sin(angle)) as f32);
                let place = |vertex: &Vertex| {
                    let point = unit(subtract(place(vertex.point, view), origin));
                    let normal = self::turn(vertex.normal, view);
                    let [x, y, z] = subtract(times(normal, 2.0 * dot(point, normal)), point);
                    [around(x, -z), down(y)]
                };
                self.mesh.vertices.iter().map(place).collect()
            }
        }
    }
}

/// What changes along a triangle: the inverse of the depth, the place in the
/// texture over the depth, the color and the reflection of the light.
type Values = [f32; 7];

#[derive(Clone, Copy)]
struct Corner {
    point: Point,
    texture: [f32; 2],
    color: Point,
    shine: f32,
}

impl Corner {
    fn between(self, other: Self, part: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * part;
        Self {
            point: std::array::from_fn(|axis| mix(self.point[axis], other.point[axis])),
            texture: std::array::from_fn(|axis| mix(self.texture[axis], other.texture[axis])),
            color: std::array::from_fn(|part| mix(self.color[part], other.color[part])),
            shine: mix(self.shine, other.shine),
        }
    }
}

/// A corner on the screen.
#[derive(Clone, Copy)]
struct Dot {
    x: f32,
    y: f32,
    values: Values,
}

/// What pixels are filled with.
#[derive(Clone, Copy)]
enum Paint<'a> {
    Color(Option<&'a Texture>),
    Shadow,
}

struct Canvas {
    width: usize,
    height: usize,
    /// Where the eye looks: pixels are around whole numbers in the original.
    center: [f32; 2],
    /// Pixels for one unit at a distance of one.
    zoom: f32,
    /// Behind everything.
    backdrop: Vec<u32>,
    pixels: Vec<u32>,
    /// Inverses.
    depths: Vec<f32>,
    /// What changed since the last time.
    changed: Option<Rect>,
}

impl Canvas {
    fn new(backdrop: Vec<u32>, size: [i32; 2]) -> Self {
        let [width, height] = size.map(|length| length as usize);
        Self {
            width,
            height,
            center: size.map(|length| (length as f32 + 1.0) / 2.0),
            zoom: (width as f32).min(height as f32 * ASPECT),
            pixels: backdrop.clone(),
            depths: vec![0.0; backdrop.len()],
            backdrop,
            changed: None,
        }
    }

    /// Puts the backdrop where something was drawn.
    fn clear(&mut self) -> Option<Rect> {
        let changed = self.changed.take()?;
        for y in changed.top..changed.bottom {
            let start = y as usize * self.width;
            let row = start + changed.left as usize..start + changed.right as usize;
            self.pixels[row.clone()].copy_from_slice(&self.backdrop[row.clone()]);
            self.depths[row].fill(0.0);
        }
        Some(changed)
    }

    fn project(&self, corner: &Corner) -> Dot {
        let [x, y, z] = corner.point;
        let near = 1.0 / z;
        let ([u, v], [r, g, b], s) = (corner.texture, corner.color, corner.shine);
        Dot {
            x: self.center[0] + x * near * self.zoom,
            y: self.center[1] - y * near * self.zoom,
            values: [near, u * near, v * near, r, g, b, s],
        }
    }

    fn change(&mut self, dots: &[Dot], margin: f32) -> Option<Rect> {
        let low = |of: fn(&Dot) -> f32| dots.iter().map(of).fold(f32::MAX, f32::min);
        let high = |of: fn(&Dot) -> f32| dots.iter().map(of).fold(f32::MIN, f32::max);
        let area = Rect {
            left: (low(|dot| dot.x) - margin).floor() as i32,
            top: (low(|dot| dot.y) - margin).floor() as i32,
            right: (high(|dot| dot.x) + margin).ceil() as i32,
            bottom: (high(|dot| dot.y) + margin).ceil() as i32,
        };
        let screen = Rect::of_size([self.width as i32, self.height as i32]);
        let area = area.intersect(screen)?;
        self.changed = Some(self.changed.map_or(area, |changed| changed.union(area)));
        Some(area)
    }

    fn fill(&mut self, dots: &[Dot; 3], paint: Paint) {
        let [a, b, c] = dots;
        let surface = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if surface.abs() < 1e-6 {
            return;
        }
        let Some(area) = self.change(dots, 0.0) else {
            return;
        };
        let slope = |along: fn(&Dot) -> f32, sign: f32| -> Values {
            std::array::from_fn(|value| {
                let ab = b.values[value] - a.values[value];
                let ac = c.values[value] - a.values[value];
                sign * (ab * (along(c) - along(a)) - ac * (along(b) - along(a))) / surface
            })
        };
        let across = slope(|dot| dot.y, 1.0);
        let down = slope(|dot| dot.x, -1.0);
        for y in area.top..area.bottom {
            let middle = y as f32 + 0.5;
            let (mut from, mut to) = (f32::MAX, f32::MIN);
            for (one, other) in [(a, b), (b, c), (c, a)] {
                if (one.y <= middle) != (other.y <= middle) {
                    let part = (middle - one.y) / (other.y - one.y);
                    let x = one.x + (other.x - one.x) * part;
                    from = from.min(x);
                    to = to.max(x);
                }
            }
            let from = ((from - 0.5).ceil() as i32).max(area.left);
            let to = ((to - 0.5).ceil() as i32).min(area.right);
            if from >= to {
                continue;
            }
            let shift = [from as f32 + 0.5 - a.x, middle - a.y];
            let mut values: Values = std::array::from_fn(|value| {
                a.values[value] + shift[0] * across[value] + shift[1] * down[value]
            });
            let start = y as usize * self.width;
            let row = start + from as usize..start + to as usize;
            let pixels = self.pixels[row.clone()].iter_mut();
            for (pixel, depth) in pixels.zip(&mut self.depths[row]) {
                put(pixel, depth, &values, paint);
                for (value, step) in values.iter_mut().zip(&across) {
                    *value += step;
                }
            }
        }
    }

    fn line(&mut self, one: Dot, other: Dot) {
        let thickness = (self.zoom / 800.0).round().max(1.0) as i32;
        let dots = [one, other];
        if self.change(&dots, thickness as f32 + 1.0).is_none() {
            return;
        }
        let is_wide = (other.x - one.x).abs() >= (other.y - one.y).abs();
        let places = |dot: &Dot| {
            if is_wide {
                [dot.x, dot.y]
            } else {
                [dot.y, dot.x]
            }
        };
        let [mut start, mut end] = dots;
        if places(&start)[0] > places(&end)[0] {
            std::mem::swap(&mut start, &mut end);
        }
        let (from, to) = (places(&start), places(&end));
        let (length, limits) = if is_wide {
            (to[0] - from[0], [self.width as i32, self.height as i32])
        } else {
            (to[0] - from[0], [self.height as i32, self.width as i32])
        };
        let first = (from[0].floor() as i32).max(0);
        let last = (to[0].floor() as i32).min(limits[0] - 1);
        for along in first..=last {
            let part = ((along as f32 + 0.5 - from[0]) / length.max(1e-6)).clamp(0.0, 1.0);
            let middle = (from[1] + (to[1] - from[1]) * part).floor() as i32;
            let values = std::array::from_fn(|value| {
                start.values[value] + (end.values[value] - start.values[value]) * part
            });
            let side = middle - (thickness - 1) / 2;
            for beside in side.max(0)..(side + thickness).min(limits[1]) {
                let (x, y) = if is_wide {
                    (along, beside)
                } else {
                    (beside, along)
                };
                let index = y as usize * self.width + x as usize;
                put(
                    &mut self.pixels[index],
                    &mut self.depths[index],
                    &values,
                    Paint::Color(None),
                );
            }
        }
    }
}

fn put(pixel: &mut u32, depth: &mut f32, values: &Values, paint: Paint) {
    let [near, u, v, red, green, blue, shine] = *values;
    if near < *depth {
        return;
    }
    match paint {
        Paint::Shadow => {
            // Shadows do not add up.
            *depth = f32::INFINITY;
            *pixel = (*pixel >> 1) & 0x7f_7f7f;
        }
        Paint::Color(texture) => {
            *depth = near;
            let texel = texture.map_or([255.0; 3], |texture| texture.at([u / near, v / near]));
            let part = |texel: f32, light: f32| ((texel * light + shine) as u32).min(255);
            *pixel = part(texel[0], red) << 16 | part(texel[1], green) << 8 | part(texel[2], blue);
        }
    }
}

pub struct Shapes {
    shape: Shape,
    objects: Vec<Object>,
    /// Steps in a millisecond.
    speed: f64,
    start: f64,
    has_shadows: bool,
    has_lamp: bool,
    canvas: Canvas,
}

/// Settings of a scene.
struct Settings(HashMap<String, String>);

impl Settings {
    fn read(file: &[u8]) -> Self {
        let text = String::from_utf8_lossy(file);
        Self(
            text.lines()
                .filter_map(|line| line.split_once('='))
                .map(|(key, value)| (key.trim().to_lowercase(), value.trim().to_owned()))
                .collect(),
        )
    }

    /// The value, unless it is empty.
    fn text(&self, key: &str) -> Option<&str> {
        self.0
            .get(key)
            .map(String::as_str)
            .filter(|text| !text.is_empty())
    }

    fn number(&self, key: &str) -> f64 {
        self.text(key)
            .and_then(|text| text.parse().ok())
            .filter(|number: &f64| (0.0..=MAX_COUNT).contains(number))
            .unwrap_or_default()
    }

    fn color(&self, key: &str) -> Point {
        ["r", "g", "b"].map(|part| self.number(&format!("{key}_{part}")) as f32)
    }
}

/// Files that a scene refers to, in the order in which they are given to it.
struct References {
    names: Vec<String>,
    /// Places in the list, of the mesh and texture of each object.
    objects: Vec<(usize, Option<usize>)>,
    backdrop: Option<usize>,
}

impl References {
    fn of(settings: &Settings) -> Self {
        let mut names = Vec::new();
        let mut refer = |key: &str, extension: &str| {
            let name = settings.text(key)?;
            names.push(format!("{name}{extension}"));
            Some(names.len() - 1)
        };
        Self {
            objects: (0..2)
                .filter_map(|object| {
                    Some((
                        refer(&format!("inform{object}"), ".x")?,
                        refer(&format!("texture{object}"), ".gif"),
                    ))
                })
                .collect(),
            backdrop: refer("backdrop", ""),
            names,
        }
    }
}

/// Names of the files that a scene needs.
pub fn references(scene: &[u8]) -> Vec<String> {
    References::of(&Settings::read(scene)).names
}

/// The scene and the files that it refers to.
struct Files<'a> {
    settings: Settings,
    references: References,
    files: &'a [Vec<u8>],
}

impl<'a> Files<'a> {
    fn new(files: &'a [Vec<u8>]) -> Result<Self, String> {
        let (scene, files) = files.split_first().ok_or("no scene")?;
        let settings = Settings::read(scene);
        let references = References::of(&settings);
        if references.names.len() != files.len() || references.objects.is_empty() {
            return Err("files are missing".to_owned());
        }
        Ok(Self {
            settings,
            references,
            files,
        })
    }

    fn picture(&self, index: usize) -> Result<image::DynamicImage, String> {
        image::load_from_memory(&self.files[index])
            .map_err(|error| format!("{}: {error}", self.references.names[index]))
    }

    fn shape(&self) -> Result<Shape, String> {
        let form = match self.settings.text("form").unwrap_or_default() {
            "Small HOB Upright" => Form::Horns,
            "Karl0" => Form::Arms,
            "CatRib2" => Form::Spirals,
            "DNA" => Form::Helix,
            form => return Err(format!("unknown form {form:?}")),
        };
        Ok(Shape {
            form,
            branches: self.settings.number("branches"),
            ribs: self.settings.number("ribs"),
        })
    }

    fn objects(&self, random: &mut Random) -> Result<Vec<Object>, String> {
        let settings = &self.settings;
        let object = |(index, &(mesh, texture)): (usize, &(usize, Option<usize>))| {
            let key = |name: &str| format!("{name}{index}");
            let scale = settings.number(&key("scale")) as f32;
            let texture = texture
                .map(|texture| Ok::<_, String>(Texture::new(&self.picture(texture)?.into_rgb8())))
                .transpose()?;
            let text = |name| settings.text(&key(name)).unwrap_or_default().to_lowercase();
            Ok(Object {
                mesh: Mesh::read(&self.files[mesh], scale)
                    .ok_or_else(|| format!("{}: not a mesh", self.references.names[mesh]))?,
                wrap: match text("wraptype").as_str() {
                    "chromewrap" => Wrap::Chrome,
                    "doublespherewrap" => Wrap::Sphere(2.0),
                    _ => Wrap::Sphere(1.0),
                },
                shader: match text("shader").as_str() {
                    "flat" => Shader::Flat,
                    "wireframe" => Shader::Wires,
                    _ => Shader::Smooth,
                },
                // Textures have their own colors.
                color: if texture.is_some() {
                    [1.0; 3]
                } else {
                    settings.color(&key("colour"))
                },
                texture,
                change: settings.number(&key("texmut")),
                start: f64::from(random.below(TEXTURE_STARTS)),
            })
        };
        let objects = self.references.objects.iter();
        objects.enumerate().map(object).collect()
    }
}

/// Fails if the scene cannot be played.
pub fn check(files: &[Vec<u8>]) -> Result<(), String> {
    let files = Files::new(files)?;
    files.shape()?;
    files.objects(&mut Random(0))?;
    files
        .references
        .backdrop
        .map_or(Ok(()), |backdrop| files.picture(backdrop).map(drop))
}

impl Shapes {
    pub fn new(files: &[Vec<u8>], size: [i32; 2], seed: u32) -> Result<Self, String> {
        let files = Files::new(files)?;
        let mut random = Random(seed);
        let backdrop = match files.references.backdrop {
            Some(backdrop) => super::fill(&files.picture(backdrop)?, size),
            None => {
                let color = files.settings.color("bgcolour");
                let color = super::color(image::Rgb(color.map(|part| (part * 255.0) as u8)));
                vec![color; (size[0] * size[1]) as usize]
            }
        };
        let mut shapes = Self {
            shape: files.shape()?,
            objects: files.objects(&mut random)?,
            speed: files.settings.number("speed") * RATE / 1000.0,
            start: f64::from(random.below(STARTS)),
            has_shadows: files.settings.number("shadows") != 0.0,
            has_lamp: files.settings.text("environment") == Some("DirDown"),
            canvas: Canvas::new(backdrop, size),
        };
        shapes.paint(0);
        Ok(shapes)
    }

    fn paint(&mut self, now: u32) {
        let now = f64::from(now);
        let pieces = self.shape.pieces(self.start + now * self.speed);
        let Some((_, last)) = pieces.last() else {
            return;
        };
        // Reflections are those of the last piece.
        let mut view = *last;
        view[3][2] += EYE;
        let places: Vec<_> = self
            .objects
            .iter()
            .map(|object| object.wrapped(now * RATE / 1000.0, &view))
            .collect();
        for (object, matrix) in &pieces {
            if let (Some(object), Some(places)) = (self.objects.get(*object), places.get(*object)) {
                let corners: Vec<Corner> = object
                    .mesh
                    .vertices
                    .iter()
                    .zip(places)
                    .map(|(vertex, &texture)| lit(vertex, texture, matrix, object, self.has_lamp))
                    .collect();
                draw(&mut self.canvas, object, &corners, false);
            }
        }
        if !self.has_shadows {
            return;
        }
        for (object, matrix) in &pieces {
            if let Some(object) = self.objects.get(*object) {
                let matrix = then(matrix, &SHADOW);
                let corner = |vertex: &Vertex| {
                    let mut point = place(vertex.point, &matrix);
                    point[2] += EYE;
                    Corner {
                        point,
                        texture: [0.0; 2],
                        color: [0.0; 3],
                        shine: 0.0,
                    }
                };
                let corners: Vec<_> = object.mesh.vertices.iter().map(corner).collect();
                draw(&mut self.canvas, object, &corners, true);
            }
        }
    }

    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        let before = self.canvas.clear();
        self.paint(now);
        match (before, self.canvas.changed) {
            (Some(before), Some(after)) => vec![before.union(after)],
            (before, after) => before.or(after).into_iter().collect(),
        }
    }

    pub fn idle_time(&self) -> u32 {
        PERIOD
    }

    pub fn draw(&self, area: Rect) -> Vec<u32> {
        area.copy(&self.canvas.pixels, self.canvas.width as i32)
    }
}

/// A vertex seen from the eye, with the light it receives.
fn lit(
    vertex: &Vertex,
    texture: [f32; 2],
    matrix: &Matrix,
    object: &Object,
    has_lamp: bool,
) -> Corner {
    let world = place(vertex.point, matrix);
    let normal = unit(turn(vertex.normal, matrix));
    let mut point = world;
    point[2] += EYE;
    let to_eye = unit(times(point, -1.0));
    let (mut light, mut shine) = (AMBIENT, 0.0);
    let mut receive = |to_light: Point, power: f32| {
        let facing = dot(normal, to_light);
        if facing > 0.0 {
            light += facing * power;
            let middle = unit(add(to_light, to_eye));
            shine += dot(normal, middle).max(0.0).powi(SHININESS) * power;
        }
    };
    receive(TO_LIGHT, 1.0);
    if has_lamp {
        receive(unit(subtract(LAMP, world)), LAMP_LIGHT);
    }
    Corner {
        point,
        texture,
        color: object.color.map(|part| (part * light).min(1.0)),
        shine: shine.min(1.0) * 255.0,
    }
}

/// Draws the faces that are turned to the eye, or the shadow of all of them.
fn draw(canvas: &mut Canvas, object: &Object, corners: &[Corner], is_shadow: bool) {
    let paint = if is_shadow {
        Paint::Shadow
    } else {
        Paint::Color(object.texture.as_ref())
    };
    for triangle in &object.mesh.triangles {
        let mut corners = triangle.map(|corner| corners[corner]);
        let [a, b, c] = corners.map(|corner| corner.point);
        if !is_shadow {
            let normal = cross(subtract(b, a), subtract(c, a));
            if dot(normal, a) >= 0.0 {
                continue;
            }
            if object.texture.is_some() {
                join(&mut corners);
            }
            if object.shader == Shader::Flat {
                for corner in 1..3 {
                    corners[corner].color = corners[0].color;
                    corners[corner].shine = corners[0].shine;
                }
            }
        }
        if object.shader == Shader::Wires && !is_shadow {
            for (one, other) in [(0, 1), (1, 2), (2, 0)] {
                let (mut one, mut other) = (corners[one], corners[other]);
                if one.point[2] < NEAR {
                    std::mem::swap(&mut one, &mut other);
                }
                if one.point[2] < NEAR {
                    continue;
                }
                if other.point[2] < NEAR {
                    other = cut(one, other);
                }
                let (one, other) = (canvas.project(&one), canvas.project(&other));
                canvas.line(one, other);
            }
            continue;
        }
        // Without what is too near.
        let mut kept = Vec::with_capacity(4);
        for index in 0..3 {
            let (one, other) = (corners[index], corners[(index + 1) % 3]);
            let is_seen = [one, other].map(|corner| corner.point[2] >= NEAR);
            if is_seen[0] {
                kept.push(canvas.project(&one));
            }
            if is_seen[0] != is_seen[1] {
                kept.push(canvas.project(&cut(one, other)));
            }
        }
        for index in 2..kept.len() {
            canvas.fill(&[kept[0], kept[index - 1], kept[index]], paint);
        }
    }
}

/// Where a side meets the nearest plane that is seen.
fn cut(one: Corner, other: Corner) -> Corner {
    let part = (NEAR - one.point[2]) / (other.point[2] - one.point[2]);
    let mut corner = one.between(other, part);
    corner.point[2] = NEAR;
    corner
}

/// Textures go the shortest way from a corner to the others, through their borders
/// if needed. Then no place is negative.
fn join(corners: &mut [Corner; 3]) {
    for axis in 0..2 {
        let first = corners[0].texture[axis];
        let places = corners.map(|corner| {
            let way = corner.texture[axis] - first;
            first + way - way.round()
        });
        let low = places.into_iter().fold(f32::MAX, f32::min).floor();
        for (corner, place) in corners.iter_mut().zip(places) {
            corner.texture[axis] = place - low;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb};

    const SIZE: [i32; 2] = [160, 120];

    const SCENE: &str = "[Description]\r\nName=Test\r\nBgColour_r=0.0\r\nBgColour_g=0.0\r\n\
        BgColour_b=1.0\r\nBackdrop=\r\nEnvironment=DirDown\r\nForm=Small HOB Upright\r\n\
        Branches=4.0\r\nRibs=2.0\r\nSpeed=5.0\r\nShadows=1\r\nInform0=box\r\nTexture0=Paper\r\n\
        WrapType0=ChromeWrap\r\nShader0=Gouraud\r\nScale0=0.2\r\nTexMut0=0.5\r\nInform1=box\r\n\
        Texture1=\r\nShader1=Wireframe\r\nScale1=0.3\r\nColour1_r=1.0\r\n";

    /// Four faces of a pyramid.
    const MESH: &str = "xof 0302txt 0032\ntemplate Mesh {\n <1>\n DWORD n;\n}\n\
        Mesh box { // name\n 4;\n 0.0;2.0;0.0;,\n 1.0;0.0;-1.0;,\n -1.0;0.0;-1.0;,\n \
        0.0;0.0;1.0;;\n 4;\n 3;0,1,2;,\n 3;0,3,1;,\n 3;0,2,3;,\n 3;1,3,2;;\n \
        MeshNormals {\n 4;\n 0.0;1.0;-2.0;,\n 2.0;1.0;1.0;,\n -2.0;1.0;1.0;,\n 0.0;-1.0;0.0;;\n \
        4;\n 3;0,0,0;,\n 3;1,1,1;,\n 3;2,2,2;,\n 3;3,3,3;;\n }\n}\n";

    fn files(scene: &str) -> Vec<Vec<u8>> {
        let mut picture = std::io::Cursor::new(Vec::new());
        RgbImage::from_pixel(3, 2, Rgb([255, 0, 0]))
            .write_to(&mut picture, ImageFormat::Png)
            .unwrap();
        let mesh = MESH.as_bytes().to_vec();
        vec![
            scene.as_bytes().to_vec(),
            mesh.clone(),
            picture.into_inner(),
            mesh,
        ]
    }

    #[test]
    fn scenes_refer_to_files() {
        assert_eq!(
            references(SCENE.as_bytes()),
            ["box.x", "Paper.gif", "box.x"]
        );
        let with_backdrop = SCENE.replace("Backdrop=", "Backdrop=sky.GIF");
        assert_eq!(
            references(with_backdrop.as_bytes()).last().unwrap(),
            "sky.GIF"
        );
        assert!(references(b"").is_empty());
    }

    #[test]
    fn meshes_are_scaled_and_keep_the_normals_of_their_faces() {
        let mesh = Mesh::read(MESH.as_bytes(), 0.5).unwrap();
        assert_eq!(mesh.triangles.len(), 4);
        // Corners are not shared between faces that are not turned the same way.
        assert_eq!(mesh.vertices.len(), 12);
        assert_eq!(mesh.vertices[0].point, [0.0, 1.5, 0.0]);
        for broken in ["3;0,1,2;,", "0.0;-1.0;0.0;;", "MeshNormals"] {
            assert!(Mesh::read(MESH.replace(broken, "9;").as_bytes(), 1.0).is_none());
        }
        assert!(Mesh::read(&MESH.as_bytes()[..200], 1.0).is_none());
    }

    #[test]
    fn broken_scenes_are_refused() {
        assert!(check(&files(SCENE)).is_ok());
        assert!(check(&[]).is_err());
        assert!(check(&files(SCENE)[..3]).is_err());
        assert!(check(&files(&SCENE.replace("Small HOB", "Other"))).is_err());
        let mut files = files(SCENE);
        files[2] = b"not a picture".to_vec();
        assert!(check(&files).is_err());
    }

    #[test]
    fn every_change_is_told() {
        for form in ["Small HOB Upright", "Karl0", "CatRib2", "DNA"] {
            let files = files(&SCENE.replace("Small HOB Upright", form));
            let mut shapes = Shapes::new(&files, SIZE, 7).unwrap();
            let screen = Rect::of_size(SIZE);
            let mut seen = 0;
            for step in 1..100 {
                let before = shapes.draw(screen);
                let changes = shapes.update(step * 200);
                let after = shapes.draw(screen);
                for (index, (old, new)) in before.iter().zip(&after).enumerate() {
                    let (x, y) = (index as i32 % SIZE[0], index as i32 / SIZE[0]);
                    let is_told = changes.iter().any(|area| {
                        (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
                    });
                    assert!(old == new || is_told, "{form}: {x} {y}");
                }
                seen += after.iter().filter(|&&pixel| pixel != 0xff).count();
            }
            assert!(seen > 0, "{form}");
        }
    }

    #[test]
    fn arms_go_around() {
        let shape = Shape {
            form: Form::Arms,
            branches: 2.5,
            ribs: 3.0,
        };
        let pieces = shape.pieces(1234.5);
        // Five arms, whose last one goes past the first, of four objects and an end.
        assert_eq!(pieces.len(), 5 * 5);
        assert_eq!(pieces.iter().filter(|(object, _)| *object == 1).count(), 5);
    }

    #[test]
    fn nothing_is_drawn_behind_the_eye() {
        let mut shapes = Shapes::new(&files(SCENE), SIZE, 7).unwrap();
        shapes.canvas.clear();
        let matrix = |z: f32| {
            let mut matrix = scaling(1.0);
            matrix[3][2] = z;
            matrix
        };
        let object = &shapes.objects[0];
        let paint = |canvas: &mut Canvas, z: f32| {
            let corners: Vec<Corner> = object
                .mesh
                .vertices
                .iter()
                .map(|vertex| lit(vertex, [0.0; 2], &matrix(z), object, false))
                .collect();
            draw(canvas, object, &corners, false);
        };
        paint(&mut shapes.canvas, -EYE - 1.0);
        assert!(shapes.canvas.changed.is_none());
        // Partly too near.
        paint(&mut shapes.canvas, NEAR - EYE + 0.25);
        assert!(shapes.canvas.changed.is_some());
    }
}
