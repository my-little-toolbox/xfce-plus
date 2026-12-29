//! "Walkabout": square pieces of a picture leave their places alone, or together
//! as tents, prisms and cubes, and lie down further.
//!
//! Lengths are in cells here: a piece has a side of 1. Movements happen above the
//! picture, that is in the plane where the depth is zero.

use super::{Random, Rect};

/// Time of a step, in milliseconds.
const STEP_TIME: u32 = 25;
/// Steps that are caught up at once, after a pause.
const MAX_STEPS: u32 = 20;
/// Pieces along the width of the screen.
const COLUMNS: i32 = 16;
/// Shapes that move at the same time, and chance that one more starts at a step.
const MAX_SHAPES: usize = 30;
const START_CHANCE: u32 = 100;
/// Attempts to start one.
const ATTEMPTS: usize = 14;
/// Steps of a shape, in degrees.
const SLOWEST: u32 = 5;
const FASTEST: u32 = 10;
/// How many times a shape turns around before it looks for a place to lie down.
const PATIENCE: u32 = 3;

/// The six faces of a cube, laid down one after the other: turn before each one.
const NETS: [[usize; 5]; 8] = [
    [0, 3, 0, 0, 1],
    [0, 3, 0, 1, 3],
    [0, 3, 1, 3, 1],
    [0, 3, 1, 0, 3],
    [0, 1, 3, 0, 1],
    [0, 1, 3, 1, 3],
    [0, 1, 0, 3, 1],
    [0, 1, 0, 0, 3],
];

type Point = [f64; 3];

fn dot(a: Point, b: Point) -> f64 {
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

/// One of the four directions, clockwise from the top.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Direction(usize);

impl Direction {
    fn turn(self, quarters: usize) -> Self {
        Self((self.0 + quarters) % 4)
    }

    fn back(self) -> Self {
        self.turn(2)
    }

    fn step(self) -> [i32; 2] {
        [[0, -1], [1, 0], [0, 1], [-1, 0]][self.0]
    }

    fn vector(self) -> Point {
        let [x, y] = self.step().map(f64::from);
        [x, y, 0.0]
    }

    fn random(random: &mut Random) -> Self {
        Self(random.below(4) as usize)
    }
}

/// A piece of the picture.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Piece {
    /// Its first place, where its part of the picture is.
    source: [i32; 2],
    /// Its top left corner, and its sides from there.
    origin: Point,
    right: Point,
    down: Point,
}

impl Piece {
    /// Changes the corner as a point, and the sides as vectors.
    fn moved(self, center: Point, change: impl Fn(Point) -> Point) -> Self {
        Self {
            origin: add(change(subtract(self.origin, center)), center),
            right: change(self.right),
            down: change(self.down),
            ..self
        }
    }

    /// Rolls it over an edge of a cell, that it leaves in this direction.
    fn rolled(self, edge: Point, direction: Direction, degrees: f64) -> Self {
        let ahead = direction.vector();
        let (sin, cos) = degrees.to_radians().sin_cos();
        self.moved(edge, |point| {
            let (along, depth) = (dot(point, ahead), point[2]);
            let new = along * cos + depth * sin;
            let mut moved: Point =
                std::array::from_fn(|axis| point[axis] + (new - along) * ahead[axis]);
            moved[2] = depth * cos - along * sin;
            moved
        })
    }

    /// Lays it in the grid exactly.
    fn flat(self) -> Self {
        Self {
            origin: self.origin.map(f64::round),
            right: self.right.map(f64::round),
            down: self.down.map(f64::round),
            ..self
        }
    }

    fn corners(&self) -> [Point; 4] {
        let next = add(self.origin, self.right);
        [
            self.origin,
            next,
            add(next, self.down),
            add(self.origin, self.down),
        ]
    }
}

#[derive(Clone, Debug)]
struct Cell {
    piece: Option<Piece>,
    /// The shape that is there, or that will come.
    owner: Option<u32>,
}

/// Which free cells are looked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wanted {
    Any,
    Empty,
    Full,
}

struct Grid {
    size: [i32; 2],
    cells: Vec<Cell>,
    random: Random,
    /// The shape that moves now.
    owner: u32,
    /// Cells that must be drawn again.
    changed: Vec<usize>,
}

impl Grid {
    fn new(size: [i32; 2], random: Random) -> Self {
        let cells = (0..size[0] * size[1])
            .map(|index| {
                let source = [index % size[0], index / size[0]];
                Cell {
                    piece: Some(Piece {
                        source,
                        origin: [f64::from(source[0]), f64::from(source[1]), 0.0],
                        right: [1.0, 0.0, 0.0],
                        down: [0.0, 1.0, 0.0],
                    }),
                    owner: None,
                }
            })
            .collect();
        Self {
            size,
            cells,
            random,
            owner: 0,
            changed: Vec::new(),
        }
    }

    fn position(&self, cell: usize) -> [i32; 2] {
        [cell as i32 % self.size[0], cell as i32 / self.size[0]]
    }

    fn next(&self, cell: usize, direction: Direction) -> Option<usize> {
        let ([x, y], [dx, dy]) = (self.position(cell), direction.step());
        let [x, y] = [x + dx, y + dy];
        let is_inside = (0..self.size[0]).contains(&x) && (0..self.size[1]).contains(&y);
        is_inside.then_some((y * self.size[0] + x) as usize)
    }

    /// A point of the edge of a cell in a direction.
    fn edge(&self, cell: usize, direction: Direction) -> Point {
        let [x, y] = self.position(cell);
        let [dx, dy] = direction.step();
        [f64::from(x + dx.max(0)), f64::from(y + dy.max(0)), 0.0]
    }

    fn is(&self, cell: usize, wanted: Wanted) -> bool {
        let Cell { piece, owner } = &self.cells[cell];
        owner.is_none()
            && match wanted {
                Wanted::Any => true,
                Wanted::Empty => piece.is_none(),
                Wanted::Full => piece.is_some(),
            }
    }

    fn next_if(&self, cell: usize, direction: Direction, wanted: Wanted) -> Option<usize> {
        self.next(cell, direction)
            .filter(|&next| self.is(next, wanted))
    }

    fn reserve(&mut self, cells: &[usize]) {
        for &cell in cells {
            self.cells[cell].owner = Some(self.owner);
        }
    }

    fn release(&mut self, cell: usize) {
        self.cells[cell].owner = None;
    }

    /// Releases all the cells of the shape that moves now.
    fn release_all(&mut self) {
        for cell in &mut self.cells {
            if cell.owner == Some(self.owner) {
                cell.owner = None;
            }
        }
    }

    fn is_empty(&self, cell: usize) -> bool {
        self.cells[cell].piece.is_none()
    }

    fn take(&mut self, cell: usize) -> Option<Piece> {
        self.changed.push(cell);
        self.cells[cell].piece.take()
    }

    fn put(&mut self, cell: usize, piece: Piece) {
        self.changed.push(cell);
        self.cells[cell].piece = Some(piece.flat());
    }

    /// A free cell with a piece, somewhere.
    fn start(&mut self) -> Option<usize> {
        const TRIES: usize = 20;
        let count = self.cells.len();
        let first = self.random.below(count as u32) as usize;
        let step = if self.random.below(2) == 0 {
            1
        } else {
            count - 1
        };
        (0..TRIES)
            .map(|index| (first + index * step) % count)
            .find(|&cell| self.is(cell, Wanted::Full))
    }

    /// A cell around another one. Going back is the last choice.
    fn around(
        &mut self,
        cell: usize,
        direction: Direction,
        wanted: Wanted,
    ) -> Option<(usize, Direction)> {
        let first = [3, 0, 1][self.random.below(3) as usize];
        (first..first + 4)
            .map(|turn| turn % 4)
            .filter(|&turn| turn != 2)
            .chain([2])
            .map(|turn| direction.turn(turn))
            .find_map(|direction| Some((self.next_if(cell, direction, wanted)?, direction)))
    }

    /// Reserves a cell and the two ones after it, in any direction.
    fn reserve_line(&mut self, cell: usize, wanted: Wanted) -> Option<Direction> {
        let first = Direction::random(&mut self.random);
        let (direction, cells) = (0..4).map(|turn| first.turn(turn)).find_map(|direction| {
            let second = self.next_if(cell, direction, wanted)?;
            let third = self.next_if(second, direction, wanted)?;
            Some((direction, [cell, second, third]))
        })?;
        self.reserve(&cells);
        Some(direction)
    }

    /// Reserves a cell and those where the other faces of a cube go.
    fn reserve_net(
        &mut self,
        cell: usize,
        direction: Direction,
        wanted: Wanted,
    ) -> Option<(usize, Direction)> {
        const TRIES: usize = 7;
        for _ in 0..TRIES {
            let (_, first) = self.around(cell, direction, wanted)?;
            let net = self.random.below(NETS.len() as u32) as usize;
            let mut cells = vec![cell];
            let mut direction = first;
            for turn in NETS[net] {
                direction = direction.turn(turn);
                let last = cells[cells.len() - 1];
                cells.extend(self.next_if(last, direction, wanted));
            }
            if cells.len() == NETS[net].len() + 1 {
                self.reserve(&cells);
                return Some((net, first));
            }
        }
        None
    }
}

/// A movement, between two angles in degrees.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Motion {
    angle: f64,
    end: f64,
    speed: u32,
}

impl Motion {
    fn new(angle: f64, end: f64, speed: u32) -> Self {
        Self { angle, end, speed }
    }

    fn advance(&mut self) {
        self.angle = (self.angle + f64::from(self.speed)).min(self.end);
    }

    fn is_over(self) -> bool {
        self.angle >= self.end
    }
}

trait Shape {
    /// Chooses the next movement. Nothing if there is no room: it is called again
    /// at the next step.
    fn plan(&mut self, grid: &mut Grid) -> Option<Motion>;

    /// Its pieces during a movement. The last one is above when they are at the
    /// same place.
    fn pieces(&self, grid: &Grid, angle: f64) -> Vec<Piece>;

    /// Its pieces while it waits. Nothing if they stay as they were drawn.
    fn at_rest(&self, grid: &Grid) -> Option<Vec<Piece>> {
        Some(self.pieces(grid, 0.0))
    }

    /// Called after a movement. True once all the pieces lie in the grid.
    fn finish(&mut self, grid: &mut Grid) -> bool;
}

/// A single piece that flips over the other ones, until an empty place.
struct Flipper {
    piece: Piece,
    cell: usize,
    target: usize,
    direction: Direction,
    speed: u32,
}

impl Flipper {
    fn start(grid: &mut Grid, speed: u32) -> Option<Self> {
        let cell = grid.start()?;
        let piece = grid.take(cell)?;
        grid.reserve(&[cell]);
        Some(Self {
            piece,
            cell,
            target: cell,
            direction: Direction::random(&mut grid.random),
            speed,
        })
    }
}

impl Shape for Flipper {
    fn plan(&mut self, grid: &mut Grid) -> Option<Motion> {
        (self.target, self.direction) = grid.around(self.cell, self.direction, Wanted::Any)?;
        grid.reserve(&[self.target]);
        Some(Motion::new(0.0, 180.0, self.speed))
    }

    fn pieces(&self, grid: &Grid, angle: f64) -> Vec<Piece> {
        let edge = grid.edge(self.cell, self.direction);
        vec![self.piece.rolled(edge, self.direction, angle)]
    }

    fn finish(&mut self, grid: &mut Grid) -> bool {
        let edge = grid.edge(self.cell, self.direction);
        self.piece = self.piece.rolled(edge, self.direction, 180.0).flat();
        grid.release(self.cell);
        self.cell = self.target;
        let is_home = grid.is_empty(self.cell);
        if is_home {
            grid.put(self.cell, self.piece);
        }
        is_home
    }
}

/// What two pieces do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pose {
    /// A tent whose back edge comes closer. It starts in the middle of a cell, or not.
    Gathers { is_half: bool },
    /// A tent whose front edge goes further.
    Stretches { is_half: bool },
    /// The same, until both pieces are flat.
    LiesDown,
    /// The back piece turns over the front one.
    Stacks,
    /// The upper one goes further, in a new direction.
    Unstacks,
}

/// Two pieces that crawl like a caterpillar.
struct Walker {
    /// Where the pieces would be if they were flat, from the current cell.
    back: Piece,
    front: Piece,
    cell: usize,
    target: usize,
    direction: Direction,
    /// Direction once the pieces are stacked.
    turned: Direction,
    speed: u32,
    pose: Pose,
    /// The next target is reserved already.
    has_target: bool,
    /// There is room for both pieces ahead.
    lands: bool,
    patience: u32,
}

impl Walker {
    /// Slopes of the tent when it is one cell long, and one and a half.
    const HIGH: f64 = 60.0;
    const LOW: f64 = 41.409_622_109_270_86;

    fn start(grid: &mut Grid, speed: u32) -> Option<Self> {
        const TRIES: usize = 9;
        let (cell, direction) = (0..TRIES).find_map(|_| {
            let cell = grid.start()?;
            Some((cell, grid.reserve_line(cell, Wanted::Full)?))
        })?;
        let target = grid.next(cell, direction)?;
        Some(Self {
            back: grid.take(cell)?,
            front: grid.take(target)?,
            cell,
            target,
            direction,
            turned: direction,
            speed,
            pose: Pose::Unstacks,
            has_target: true,
            lands: false,
            patience: PATIENCE,
        })
    }

    /// Chooses where a tent goes. False if there is no room.
    fn choose(&mut self, grid: &mut Grid) -> bool {
        if self.has_target {
            let Some(target) = grid.next(self.cell, self.direction) else {
                return false;
            };
            self.target = target;
            if !self.lands {
                self.has_target = false;
                self.look_ahead(grid);
            } else if self.turned != self.direction || grid.is_empty(self.cell) {
                self.pose = Pose::LiesDown;
            }
            return true;
        }
        if grid
            .next_if(self.cell, self.direction, Wanted::Full)
            .is_none()
        {
            self.turn_around();
        }
        if let Some(target) = grid.next_if(self.cell, self.direction, Wanted::Full) {
            self.target = target;
            grid.reserve(&[target]);
            self.look_ahead(grid);
            return true;
        }
        if self.patience > 0 {
            self.patience -= 1;
            return false;
        }
        let Some(target) = grid.next_if(self.cell, self.direction, Wanted::Empty) else {
            return false;
        };
        self.target = target;
        let is_found = self.land_after(target, grid);
        if is_found && self.turned != self.direction {
            self.pose = Pose::LiesDown;
        }
        is_found
    }

    /// Reserves an empty cell and another one around it.
    fn land_after(&mut self, cell: usize, grid: &mut Grid) -> bool {
        let Some((last, turned)) = grid.around(cell, self.direction, Wanted::Empty) else {
            return false;
        };
        grid.reserve(&[cell, last]);
        self.turned = turned;
        self.has_target = true;
        self.lands = true;
        true
    }

    /// Reserves what comes after the target, or turns there.
    fn look_ahead(&mut self, grid: &mut Grid) {
        let must_turn = match grid.next(self.target, self.direction) {
            None => true,
            Some(next) if grid.is(next, Wanted::Empty) => !self.land_after(next, grid),
            Some(next) => {
                if grid.is(next, Wanted::Full) {
                    grid.reserve(&[next]);
                    self.has_target = true;
                }
                false
            }
        };
        if must_turn && let Some(turned) = grid.reserve_line(self.target, Wanted::Full) {
            self.turned = turned;
            self.pose = Pose::LiesDown;
        }
    }

    fn shift(&mut self, direction: Direction) {
        for piece in [&mut self.back, &mut self.front] {
            piece.origin = add(piece.origin, direction.vector());
        }
    }

    fn turn_around(&mut self) {
        self.direction = self.direction.back();
        std::mem::swap(&mut self.back, &mut self.front);
        self.shift(self.direction);
    }

    fn tent(&self, grid: &Grid, angle: f64) -> Vec<Piece> {
        let (height, cos) = angle.to_radians().sin_cos();
        // Distances from the back of the cell.
        let (back, top) = match self.pose {
            Pose::Gathers { is_half } => {
                let front = if is_half { 1.5 } else { 2.0 };
                (front - 2.0 * cos, front - cos)
            }
            Pose::Stretches { is_half: true } => (0.5, 0.5 - cos),
            _ => (0.0, -cos),
        };
        let ahead = self.direction.vector();
        let start = grid.edge(self.cell, self.direction.back());
        // A piece goes from its flat place, at a distance, to a slope.
        let raise = |piece: Piece, flat: f64, [place, depth]: [f64; 2], slope: [f64; 2]| {
            let change = |vector: Point| {
                let along = dot(vector, ahead);
                let mut new: Point = std::array::from_fn(|axis| {
                    vector[axis] + (slope[0] - 1.0) * along * ahead[axis]
                });
                new[2] = slope[1] * along;
                new
            };
            let from = |distance: f64| -> Point {
                std::array::from_fn(|axis| start[axis] + distance * ahead[axis])
            };
            let mut raised = piece.moved(from(flat), change);
            raised.origin = add(raised.origin, subtract(from(place), from(flat)));
            raised.origin[2] += depth;
            raised
        };
        let width = top - back;
        vec![
            raise(self.back, 0.0, [back, 0.0], [width, height]),
            raise(self.front, 1.0, [top, height], [width, -height]),
        ]
    }
}

impl Shape for Walker {
    fn plan(&mut self, grid: &mut Grid) -> Option<Motion> {
        const FLAT: f64 = 180.0;
        // Tents are slower.
        let slow = (self.speed / 2).clamp(1, 9);
        Some(match self.pose {
            Pose::Gathers { is_half: false } => {
                self.pose = Pose::Stretches { is_half: false };
                if !self.choose(grid) {
                    self.pose = Pose::Gathers { is_half: false };
                    return None;
                }
                let end = if self.pose == Pose::LiesDown {
                    FLAT
                } else {
                    FLAT - Self::LOW
                };
                Motion::new(FLAT - Self::HIGH, end, slow)
            }
            Pose::Stretches { is_half } => {
                self.pose = Pose::Gathers { is_half: !is_half };
                Motion::new(Self::LOW, Self::HIGH, slow)
            }
            Pose::Gathers { is_half: true } => {
                self.pose = Pose::Stretches { is_half: true };
                Motion::new(FLAT - Self::HIGH, FLAT - Self::LOW, slow)
            }
            Pose::LiesDown => {
                self.pose = Pose::Stacks;
                Motion::new(0.0, FLAT, self.speed)
            }
            Pose::Stacks => {
                self.pose = Pose::Unstacks;
                Motion::new(0.0, FLAT, self.speed)
            }
            Pose::Unstacks => {
                self.pose = Pose::Gathers { is_half: false };
                Motion::new(0.0, Self::HIGH, slow)
            }
        })
    }

    fn pieces(&self, grid: &Grid, angle: f64) -> Vec<Piece> {
        let edge = grid.edge(self.cell, self.direction);
        let roll = |piece: Piece| piece.rolled(edge, self.direction, angle);
        match self.pose {
            Pose::Stacks => vec![self.front, roll(self.back)],
            Pose::Unstacks => vec![self.back, roll(self.front)],
            _ => self.tent(grid, angle),
        }
    }

    fn at_rest(&self, _: &Grid) -> Option<Vec<Piece>> {
        // It takes nothing on its way.
        None
    }

    fn finish(&mut self, grid: &mut Grid) -> bool {
        let edge = grid.edge(self.cell, self.direction);
        let is_home = match self.pose {
            Pose::Gathers { is_half: false } => {
                grid.release(self.cell);
                self.cell = self.target;
                self.shift(self.direction);
                false
            }
            Pose::LiesDown => self.lands && grid.is_empty(self.cell),
            Pose::Stacks => {
                let above = self.back.rolled(edge, self.direction, 180.0).flat();
                self.back = std::mem::replace(&mut self.front, above);
                grid.release(self.cell);
                self.cell = self.target;
                self.direction = self.turned;
                // Reserved when the turn was chosen.
                self.target = grid.next(self.cell, self.direction).unwrap_or(self.cell);
                false
            }
            Pose::Unstacks => {
                self.front = self.front.rolled(edge, self.direction, 180.0).flat();
                self.has_target = true;
                self.lands
            }
            Pose::Gathers { .. } | Pose::Stretches { .. } => false,
        };
        if is_home {
            grid.put(self.cell, self.back);
            grid.put(self.target, self.front);
        }
        is_home
    }
}

/// What a solid does with the pieces of the cells where it rolls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// Takes them.
    Grows,
    /// Rolls over them.
    Travels,
    /// Lays its own ones.
    Shrinks,
}

/// Three pieces: a prism without ends, that rolls. To turn, it folds and unfolds.
struct Prism {
    /// On the ground.
    base: Option<Piece>,
    lead: Option<Piece>,
    trail: Option<Piece>,
    cell: usize,
    target: usize,
    direction: Direction,
    speed: u32,
    stage: Stage,
    /// Direction after it is folded, and what is done of it.
    turned: Direction,
    fold: Option<u32>,
    has_target: bool,
    /// Direction of three empty cells, from the target.
    landing: Option<Direction>,
    patience: u32,
}

impl Prism {
    const TURN: f64 = 120.0;
    const LAST_FOLD: u32 = 3;

    fn start(grid: &mut Grid, speed: u32) -> Option<Self> {
        const TRIES: usize = 9;
        let (cell, direction) = (0..TRIES).find_map(|_| {
            let cell = grid.start()?;
            Some((cell, grid.reserve_line(cell, Wanted::Full)?))
        })?;
        Some(Self {
            base: Some(grid.take(cell)?),
            lead: None,
            trail: None,
            cell,
            target: cell,
            direction,
            speed,
            stage: Stage::Grows,
            turned: direction,
            fold: None,
            has_target: true,
            landing: None,
            patience: PATIENCE,
        })
    }

    /// Reserves the next cell in a direction, if it can go there.
    fn enter(&mut self, direction: Direction, can_land: bool, grid: &mut Grid) -> bool {
        if let Some(next) = grid.next_if(self.cell, direction, Wanted::Full) {
            grid.reserve(&[next]);
            return true;
        }
        if can_land && let Some(next) = grid.next_if(self.cell, direction, Wanted::Empty) {
            self.landing = grid.reserve_line(next, Wanted::Empty);
        }
        self.landing.is_some()
    }

    /// Chooses where it goes. False if there is no room.
    fn choose(&mut self, grid: &mut Grid) -> bool {
        if self.has_target || self.enter(self.direction, true, grid) {
            self.has_target = self.stage != Stage::Travels;
            return true;
        }
        let side = if grid.random.below(2) == 0 { 1 } else { 3 };
        for direction in [self.direction.turn(side), self.direction.turn(side + 2)] {
            if self.enter(direction, true, grid) {
                self.turned = direction;
                self.fold = Some(0);
                self.has_target = true;
                return true;
            }
        }
        self.direction = self.direction.back();
        std::mem::swap(&mut self.lead, &mut self.trail);
        if self.enter(self.direction, self.patience == 0, grid) {
            return true;
        }
        self.patience = self.patience.saturating_sub(1);
        false
    }

    /// The base, the trail, then the lead.
    fn moved(&self, grid: &Grid, angle: f64) -> [Option<Piece>; 3] {
        let roll = |piece: Option<Piece>, from: Direction, direction: Direction, angle: f64| {
            piece.map(|piece| piece.rolled(grid.edge(self.cell, from), direction, angle))
        };
        let (old, new) = (self.direction, self.turned);
        let Self {
            base, lead, trail, ..
        } = *self;
        match self.fold {
            None => [base, trail, lead].map(|piece| roll(piece, old, old, angle)),
            // The trail falls on the base, and the lead is raised.
            Some(0) => [
                base,
                roll(trail, old.back(), old, angle),
                roll(lead, old, old, angle / 2.0),
            ],
            // The lead falls too.
            Some(1) => [base, trail, roll(lead, old, old.back(), angle)],
            // Then both are raised from other edges.
            Some(2) => [base, trail, roll(lead, new.back(), new.back(), angle)],
            Some(_) => [
                base,
                roll(trail, new, new, angle),
                roll(lead, new.back(), new, angle / 2.0),
            ],
        }
    }

    /// Lays the piece that is on the ground. True if it was the last one.
    fn lay(&mut self, grid: &mut Grid) -> bool {
        self.stage = Stage::Shrinks;
        self.has_target = true;
        if let Some(piece) = self.base.take() {
            grid.put(self.cell, piece);
        }
        self.lead.is_none()
    }
}

impl Shape for Prism {
    fn plan(&mut self, grid: &mut Grid) -> Option<Motion> {
        if self.fold.is_none() {
            if !self.choose(grid) {
                return None;
            }
            if self.fold.is_none() {
                self.target = grid.next(self.cell, self.direction)?;
                return Some(Motion::new(0.0, Self::TURN, self.speed));
            }
        }
        let end = match self.fold {
            Some(1 | 2) => 90.0,
            _ => 60.0,
        };
        Some(Motion::new(0.0, end, self.speed.next_multiple_of(2)))
    }

    fn pieces(&self, grid: &Grid, angle: f64) -> Vec<Piece> {
        self.moved(grid, angle).into_iter().flatten().collect()
    }

    fn finish(&mut self, grid: &mut Grid) -> bool {
        match self.fold {
            None => {
                let [base, trail, lead] = self.moved(grid, Self::TURN);
                (self.base, self.trail, self.lead) = (lead, base, trail);
                grid.release(self.cell);
                self.cell = self.target;
                match self.stage {
                    Stage::Grows => {
                        self.base = grid.take(self.cell);
                        if self.lead.is_some() {
                            self.stage = Stage::Travels;
                            self.has_target = false;
                        }
                    }
                    Stage::Travels => match self.landing {
                        Some(direction) if direction == self.direction => return self.lay(grid),
                        Some(direction) => {
                            self.turned = direction;
                            self.fold = Some(0);
                        }
                        None => {}
                    },
                    Stage::Shrinks => return self.lay(grid),
                }
            }
            Some(Self::LAST_FOLD) => {
                let [_, trail, lead] = self.moved(grid, 60.0);
                (self.lead, self.trail) = (trail, lead);
                self.direction = self.turned;
                self.fold = None;
                if !self.has_target {
                    return self.lay(grid);
                }
            }
            Some(fold) => {
                let end = if fold == 0 { 60.0 } else { 90.0 };
                [_, self.trail, self.lead] = self.moved(grid, end);
                self.fold = Some(fold + 1);
            }
        }
        false
    }
}

/// Six pieces that roll together.
struct Cube {
    faces: Vec<Piece>,
    cell: usize,
    target: usize,
    direction: Direction,
    speed: u32,
    stage: Stage,
    net: usize,
    /// How many faces were taken or laid after the first one.
    count: usize,
    /// Direction of the first face, once the cube is where it is unfolded.
    landing: Option<Direction>,
    patience: u32,
}

impl Cube {
    fn start(grid: &mut Grid, speed: u32) -> Option<Self> {
        const TRIES: usize = 4;
        let (cell, (net, direction)) = (0..TRIES).find_map(|_| {
            let cell = grid.start()?;
            let direction = Direction::random(&mut grid.random);
            Some((cell, grid.reserve_net(cell, direction, Wanted::Full)?))
        })?;
        Some(Self {
            faces: vec![grid.take(cell)?],
            cell,
            target: cell,
            direction,
            speed,
            stage: Stage::Grows,
            net,
            count: 0,
            landing: None,
            patience: PATIENCE,
        })
    }

    fn choose(&mut self, grid: &mut Grid) -> Option<usize> {
        if self.stage != Stage::Travels {
            return grid.next(self.cell, self.direction);
        }
        if self.patience > 0 {
            self.patience -= 1;
        } else if let Some((target, direction)) =
            grid.around(self.cell, self.direction, Wanted::Empty)
            && let Some((net, first)) = grid.reserve_net(target, direction, Wanted::Empty)
        {
            self.net = net;
            self.landing = Some(first);
            self.direction = direction;
            return Some(target);
        }
        let (target, direction) = grid.around(self.cell, self.direction, Wanted::Full)?;
        grid.reserve(&[target]);
        self.direction = direction;
        Some(target)
    }

    fn lay(&mut self, grid: &mut Grid) {
        let is_below = |piece: &Piece| piece.corners().iter().all(|corner| corner[2] == 0.0);
        if let Some(index) = self.faces.iter().position(is_below) {
            grid.put(self.cell, self.faces.swap_remove(index));
        }
    }
}

impl Shape for Cube {
    fn plan(&mut self, grid: &mut Grid) -> Option<Motion> {
        self.target = self.choose(grid)?;
        Some(Motion::new(0.0, 90.0, self.speed))
    }

    fn pieces(&self, grid: &Grid, angle: f64) -> Vec<Piece> {
        let edge = grid.edge(self.cell, self.direction);
        let roll = |piece: &Piece| piece.rolled(edge, self.direction, angle);
        self.faces.iter().map(roll).collect()
    }

    fn finish(&mut self, grid: &mut Grid) -> bool {
        self.faces = self.pieces(grid, 90.0);
        for face in &mut self.faces {
            *face = face.flat();
        }
        grid.release(self.cell);
        self.cell = self.target;
        match self.stage {
            Stage::Grows => self.faces.extend(grid.take(self.cell)),
            Stage::Shrinks => self.lay(grid),
            Stage::Travels => {
                if let Some(direction) = self.landing {
                    self.lay(grid);
                    self.direction = direction;
                    self.stage = Stage::Shrinks;
                    self.count = 0;
                }
                return false;
            }
        }
        self.count += 1;
        if let Some(&turn) = NETS[self.net].get(self.count) {
            self.direction = self.direction.turn(turn);
            return false;
        }
        let is_home = self.stage == Stage::Shrinks;
        self.stage = Stage::Travels;
        is_home
    }
}

struct Moving {
    shape: Box<dyn Shape>,
    owner: u32,
    motion: Option<Motion>,
    pieces: Vec<Piece>,
    /// What it covers on the screen.
    place: Option<Rect>,
}

/// Where the grid is, seen from the middle of the screen.
struct View {
    size: [i32; 2],
    side: i32,
    /// Top left corner of the grid.
    start: [i32; 2],
    eye: Point,
}

impl View {
    fn new(size: [i32; 2]) -> (Self, [i32; 2]) {
        let side = (size[0] / COLUMNS).clamp(1, size[1].max(1));
        let cells = size.map(|length| (length / side).max(1));
        let start = [0, 1].map(|axis| (size[axis] - cells[axis] * side) / 2);
        let middle =
            |axis: usize| (f64::from(size[axis]) / 2.0 - f64::from(start[axis])) / f64::from(side);
        let eye = [middle(0), middle(1), f64::from(size[0]) / f64::from(side)];
        let view = Self {
            size,
            side,
            start,
            eye,
        };
        (view, cells)
    }

    fn cell(&self, position: [i32; 2]) -> Rect {
        let [left, top] = [0, 1].map(|axis| self.start[axis] + position[axis] * self.side);
        Rect {
            left,
            top,
            right: left + self.side,
            bottom: top + self.side,
        }
    }

    /// What a piece covers.
    fn place(&self, piece: &Piece) -> Rect {
        let corners = piece.corners().map(|corner| {
            let zoom = self.eye[2] / (self.eye[2] - corner[2]).max(0.1);
            [0, 1].map(|axis| {
                let place = self.eye[axis] + (corner[axis] - self.eye[axis]) * zoom;
                f64::from(self.start[axis]) + place * f64::from(self.side)
            })
        });
        let limits = |axis: usize| {
            let places = corners.map(|corner| corner[axis]);
            let first = places.iter().copied().fold(f64::INFINITY, f64::min);
            let last = places.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            [first.floor() as i32, last.ceil() as i32]
        };
        let ([left, right], [top, bottom]) = (limits(0), limits(1));
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }
}

pub struct Tiles {
    picture: Vec<u32>,
    view: View,
    grid: Grid,
    shapes: Vec<Moving>,
    next_owner: u32,
    canvas: Vec<u32>,
    /// How far each pixel is above the picture.
    depths: Vec<f32>,
    steps: u32,
    now: u32,
}

impl Tiles {
    /// The picture has the size of the screen.
    pub fn new(picture: Vec<u32>, size: [i32; 2], seed: u32) -> Self {
        let (view, cells) = View::new(size);
        let mut tiles = Self {
            canvas: vec![0; picture.len()],
            depths: vec![0.0; picture.len()],
            picture,
            view,
            grid: Grid::new(cells, Random(seed)),
            shapes: Vec::new(),
            next_owner: 0,
            steps: 0,
            now: 0,
        };
        tiles.render(Rect::of_size(size));
        tiles
    }

    fn start_shape(&mut self) {
        self.grid.owner = self.next_owner;
        for _ in 0..ATTEMPTS {
            let speed = SLOWEST + self.grid.random.below(FASTEST - SLOWEST + 1);
            let grid = &mut self.grid;
            let shape: Option<Box<dyn Shape>> = match grid.random.below(4) {
                0 => Flipper::start(grid, speed).map(|shape| Box::new(shape) as _),
                1 => Walker::start(grid, speed).map(|shape| Box::new(shape) as _),
                2 => Prism::start(grid, speed).map(|shape| Box::new(shape) as _),
                _ => Cube::start(grid, speed).map(|shape| Box::new(shape) as _),
            };
            if let Some(shape) = shape {
                self.shapes.push(Moving {
                    pieces: Vec::new(),
                    shape,
                    owner: self.next_owner,
                    motion: None,
                    place: None,
                });
                self.next_owner = self.next_owner.wrapping_add(1);
                return;
            }
        }
    }

    /// Moves everything, and tells what changes.
    fn step(&mut self) -> Vec<Rect> {
        let is_due = self.grid.random.below(START_CHANCE) == 0;
        if self.shapes.is_empty() || (is_due && self.shapes.len() < MAX_SHAPES) {
            self.start_shape();
        }
        let mut changes = Vec::new();
        let (grid, view) = (&mut self.grid, &self.view);
        self.shapes.retain_mut(|moving| {
            grid.owner = moving.owner;
            // Only now: pieces are drawn once at the end of their movement.
            if moving.motion.is_some_and(Motion::is_over) {
                moving.motion = None;
                if moving.shape.finish(grid) {
                    grid.release_all();
                    changes.extend(moving.place);
                    return false;
                }
            }
            if moving.motion.is_none() {
                moving.motion = moving.shape.plan(grid);
            }
            let pieces = match &mut moving.motion {
                Some(motion) => {
                    motion.advance();
                    Some(moving.shape.pieces(grid, motion.angle))
                }
                None => moving.shape.at_rest(grid),
            };
            if let Some(pieces) = pieces
                && pieces != moving.pieces
            {
                let place = pieces
                    .iter()
                    .map(|piece| view.place(piece))
                    .reduce(Rect::union);
                moving.pieces = pieces;
                // Both are almost the same: they are drawn at once.
                let before = std::mem::replace(&mut moving.place, place);
                changes.extend(before.into_iter().chain(place).reduce(Rect::union));
            }
            true
        });
        let grid = &mut self.grid;
        let cells = std::mem::take(&mut grid.changed);
        changes.extend(cells.iter().map(|&cell| view.cell(grid.position(cell))));
        changes
    }

    /// Draws a part of the screen again.
    fn render(&mut self, area: Rect) {
        let width = self.view.size[0];
        let Some(area) = area.intersect(Rect::of_size(self.view.size)) else {
            return;
        };
        for y in area.top..area.bottom {
            let row = (y * width + area.left) as usize..(y * width + area.right) as usize;
            self.canvas[row.clone()].fill(0);
            self.depths[row].fill(0.0);
        }
        let side = self.view.side;
        let (start, limits) = (self.view.start, self.grid.size);
        let cells = move |axis: usize, first: i32, last: i32| {
            let cell = |place: i32| (place - start[axis]).div_euclid(side);
            cell(first).max(0)..(cell(last - 1) + 1).min(limits[axis])
        };
        for row in cells(1, area.top, area.bottom) {
            for column in cells(0, area.left, area.right) {
                let index = (row * self.grid.size[0] + column) as usize;
                let place = self.view.cell([column, row]);
                if let (Some(piece), Some(part)) =
                    (self.grid.cells[index].piece, place.intersect(area))
                {
                    self.draw_piece(&piece, part);
                }
            }
        }
        for index in 0..self.shapes.len() {
            let is_near = self.shapes[index]
                .place
                .is_some_and(|place| place.intersect(area).is_some());
            if is_near {
                for piece in self.shapes[index].pieces.clone() {
                    if let Some(part) = self.view.place(&piece).intersect(area) {
                        self.draw_piece(&piece, part);
                    }
                }
            }
        }
    }

    /// Draws what is seen of a piece in this part of the screen.
    fn draw_piece(&mut self, piece: &Piece, area: Rect) {
        /// Pieces that touch each other are at the same depth.
        const TOUCH: f32 = 1e-4;
        let View {
            size,
            side,
            start,
            eye,
        } = self.view;
        let scale = 1.0 / f64::from(side);
        let normal = cross(piece.right, piece.down);
        let height = dot(subtract(piece.origin, eye), normal);
        let from_eye = subtract(eye, piece.origin);
        let (eye_right, eye_down) = (dot(from_eye, piece.right), dot(from_eye, piece.down));
        let source: [i32; 2] = std::array::from_fn(|axis| start[axis] + piece.source[axis] * side);
        for y in area.top..area.bottom {
            // The ray from the eye to the first pixel, and to the next ones.
            let ray = [
                (f64::from(area.left - start[0]) + 0.5) * scale - eye[0],
                (f64::from(y - start[1]) + 0.5) * scale - eye[1],
                -eye[2],
            ];
            let first = [normal, piece.right, piece.down].map(|vector| dot(ray, vector));
            let next = [normal, piece.right, piece.down].map(|vector| vector[0] * scale);
            for x in area.left..area.right {
                let offset = f64::from(x - area.left);
                let [across, right, down]: [f64; 3] =
                    std::array::from_fn(|index| first[index] + offset * next[index]);
                let distance = height / across;
                // Also false when the piece is seen from its side.
                let texture = [eye_right + distance * right, eye_down + distance * down];
                if !texture.iter().all(|place| (0.0..1.0).contains(place)) {
                    continue;
                }
                let depth = (eye[2] * (1.0 - distance)) as f32;
                let index = (y * size[0] + x) as usize;
                if depth < self.depths[index] - TOUCH {
                    continue;
                }
                let [u, v] = texture.map(|place| (place * f64::from(side)) as i32);
                self.depths[index] = depth;
                self.canvas[index] =
                    self.picture[((source[1] + v) * size[0] + source[0] + u) as usize];
            }
        }
    }

    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        self.now = now;
        let steps = now / STEP_TIME;
        let late = steps.saturating_sub(self.steps).min(MAX_STEPS);
        self.steps = steps;
        let changes: Vec<Rect> = (0..late).flat_map(|_| self.step()).collect();
        for &change in &changes {
            self.render(change);
        }
        changes
    }

    pub fn idle_time(&self) -> u32 {
        STEP_TIME - self.now % STEP_TIME
    }

    pub fn draw(&self, area: Rect) -> Vec<u32> {
        area.copy(&self.canvas, self.view.size[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiles(size: [i32; 2], seed: u32) -> Tiles {
        let picture = (0..(size[0] * size[1]) as u32)
            .map(|index| index + 1)
            .collect();
        Tiles::new(picture, size, seed)
    }

    #[test]
    fn a_roll_goes_above_then_to_the_next_cell() {
        let grid = Grid::new([4, 4], Random(1));
        let piece = grid.cells[5].piece.unwrap();
        for turn in 0..4 {
            let direction = Direction(turn);
            let edge = grid.edge(5, direction);
            let raised = piece.rolled(edge, direction, 90.0);
            assert!(raised.corners().iter().all(|corner| corner[2] > -1e-9));
            let flat = piece.rolled(edge, direction, 180.0).flat();
            let next = grid.next(5, direction).unwrap();
            let middle = flat
                .corners()
                .iter()
                .fold([0.0; 3], |sum, &corner| add(sum, corner));
            let [x, y] = grid
                .position(next)
                .map(|place| (f64::from(place) + 0.5) * 4.0);
            assert_eq!(middle, [x, y, 0.0]);
        }
    }

    #[test]
    fn the_picture_is_shown_first() {
        let tiles = tiles([160, 120], 1);
        assert_eq!(tiles.canvas, tiles.picture);
    }

    #[test]
    fn no_piece_is_lost() {
        for seed in 0..8 {
            let mut tiles = tiles([64, 48], seed);
            for step in 0..4000 {
                tiles.step();
                let mut sources: Vec<_> = (tiles.grid.cells.iter())
                    .filter_map(|cell| cell.piece)
                    .chain(tiles.shapes.iter().flat_map(|moving| moving.pieces.clone()))
                    .map(|piece| piece.source)
                    .collect();
                sources.sort_unstable();
                sources.dedup();
                assert_eq!(sources.len(), tiles.grid.cells.len(), "{seed} {step}");
            }
            // Cells are only kept by shapes that still move.
            assert!(tiles.grid.cells.iter().all(|cell| {
                cell.owner
                    .is_none_or(|owner| tiles.shapes.iter().any(|moving| moving.owner == owner))
            }));
        }
    }

    #[test]
    fn only_what_changes_is_drawn() {
        let mut tiles = tiles([160, 120], 7);
        let mut shown = tiles.canvas.clone();
        for step in 1..2000 {
            for change in tiles.update(step * STEP_TIME) {
                if let Some(area) = change.intersect(Rect::of_size([160, 120])) {
                    let pixels = tiles.draw(area);
                    let width = (area.right - area.left) as usize;
                    for (y, row) in (area.top..).zip(pixels.chunks(width)) {
                        let start = (y * 160 + area.left) as usize;
                        shown[start..start + width].copy_from_slice(row);
                    }
                }
            }
            tiles.render(Rect::of_size([160, 120]));
            assert!(shown == tiles.canvas, "{step}");
        }
    }
}
