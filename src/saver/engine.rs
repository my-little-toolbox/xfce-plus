//! Plays the scene of a Plus! 95 screen saver, with the rules of the original.
//!
//! Each actor goes through its steps: it waits for a delay or for another actor,
//! then follows a path until a timer, the end of the path or the edge of the
//! screen makes it go on.

use super::dll::{Actor, Item, Path, Scene, Sheet, Step, Tile};

/// Unit of the delays, in milliseconds.
const TICK: u32 = 55;

/// Flags of actors.
mod flag {
    pub const REPLACED_AT_RESTART: u16 = 0x2;
    pub const SKIPS_FIRST_EVENT: u16 = 0x4;
    pub const REMOVED: u16 = 0x8;
    pub const HIDDEN: u16 = 0x10;
    pub const RESTS: u16 = 0x40;
    pub const PATH_ENDS_STEP: u16 = 0x80;
    pub const PATH_REPLACES: u16 = 0x100;
    pub const EXIT_PAUSES: u16 = 0x200;
    pub const EXIT_ENDS_STEP: u16 = 0x400;
    pub const STARTS_AT_EDGE: u16 = 0x800;
    pub const RETURNS_AT_EDGE: u16 = 0x1000;
    pub const RETURNS_TO_START: u16 = 0x2000;
    pub const SKIPS_WAITS: u16 = 0x4000;
    /// Those that steps set.
    pub const OF_STEPS: u16 = RESTS | PATH_ENDS_STEP | PATH_REPLACES | EXIT_PAUSES | EXIT_ENDS_STEP;
}

/// What an actor may wait for another one to do.
mod event {
    pub const MEETS: u32 = 1;
    pub const APPEARS: u32 = 2;
    pub const FINISHES: u32 = 4;
    pub const EXITS: u32 = 8;
}

mod timer {
    pub const DELAY: u32 = 1;
    pub const DURATION: u32 = 2;
    pub const COUNT: u32 = 4;
    pub const REST: u32 = 8;
    pub const PAUSE: u32 = 0x10;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    New,
    Waiting,
    Delayed,
    Moving,
    Resting,
    Paused,
    Finished,
}

#[derive(Clone, Copy)]
enum Place {
    /// At the start position, moved to the edge where the actor enters.
    Edge,
    Start,
    /// At the edge opposite to the one that was crossed.
    Opposite,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn intersect(self, other: Self) -> Option<Self> {
        let rect = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (rect.left < rect.right && rect.top < rect.bottom).then_some(rect)
    }
}

/// A picture on the screen.
#[derive(Clone, PartialEq)]
struct Shown {
    sheet: u32,
    position: [i32; 2],
    size: [i32; 2],
    cel: usize,
    visible: bool,
}

impl Shown {
    fn rect(&self) -> Rect {
        let [left, top] = self.position;
        Rect {
            left,
            top,
            right: left + self.size[0],
            bottom: top + self.size[1],
        }
    }
}

struct Live {
    actor: Actor,
    state: State,
    step: usize,
    /// Index in the pictures.
    shown: Option<usize>,
    must_show: bool,
    path: usize,
    frame: Option<usize>,
    /// When each path moves next.
    next: Vec<u32>,
    timers: u32,
    alarm: u32,
    duration_end: u32,
    count: i32,
    waiting: u32,
    watchers: i32,
    watched_events: u32,
}

pub struct Engine {
    scene: Scene,
    screen: [i32; 2],
    actors: Vec<Live>,
    /// From back to front. Removed ones leave a hole.
    pictures: Vec<Option<Shown>>,
    now: u32,
    random: u32,
}

/// Moves a position given from an edge or from the center of the screen.
fn anchor([x, y]: [i32; 2], anchor: i32, [width, height]: [i32; 2]) -> [i32; 2] {
    [
        match anchor {
            2 | 3 | 7 => width - x,
            5 | 6 | 8 => x + width / 2,
            _ => x,
        },
        match anchor {
            3 | 4 | 8 => height - y,
            5 | 7 | 9 => y + height / 2,
            _ => y,
        },
    ]
}

impl Engine {
    pub fn new(scene: Scene, screen: [i32; 2], seed: u32) -> Self {
        let mut engine = Self {
            actors: scene
                .actors
                .iter()
                .map(|actor| Live {
                    actor: actor.clone(),
                    state: State::New,
                    step: 0,
                    shown: None,
                    must_show: false,
                    path: 0,
                    frame: None,
                    next: Vec::new(),
                    timers: 0,
                    alarm: 0,
                    duration_end: 0,
                    count: 0,
                    waiting: 0,
                    watchers: 0,
                    watched_events: 0,
                })
                .collect(),
            scene,
            screen,
            pictures: Vec::new(),
            now: 0,
            // The scenery is always the same.
            random: 1,
        };
        for item in engine.scene.statics.clone() {
            if engine.fits(&item) {
                engine.place(&item);
            }
        }
        engine.random = seed;
        for index in 0..engine.actors.len() {
            let item = engine.actors[index].actor.item.clone();
            if !engine.fits(&item) {
                continue;
            }
            if item.tile.is_some() || item.kind == 1 {
                engine.place(&item);
            } else {
                engine.start(index);
            }
        }
        engine
    }

    fn fits(&self, item: &Item) -> bool {
        item.min_screen[0] < self.screen[0] || item.min_screen[1] < self.screen[1]
    }

    /// A random number of a range, with the generator of the original.
    fn random(&mut self, [low, high]: [i32; 2]) -> i32 {
        self.random = self.random.wrapping_mul(0x343fd).wrapping_add(0x26_9ec3);
        let value = (self.random >> 16 & 0x7fff) as i32;
        high.wrapping_sub(low).wrapping_mul(value) / 0x7fff + low
    }

    // Pictures that do not move.

    fn place(&mut self, item: &Item) {
        let start = anchor(item.position, item.anchor, self.screen);
        match &item.tile {
            Some(tile) => self.place_tiles(item, tile, start),
            None => {
                self.show(item.sprite, start);
            }
        }
    }

    fn place_tiles(&mut self, item: &Item, tile: &Tile, start: [i32; 2]) {
        const MAX_TILES: i32 = 500;
        const FIXED: i32 = 1;
        const SPREAD: i32 = 2;
        const JITTER: i32 = 4;
        let end = anchor(tile.end, tile.end_anchor, self.screen);
        let end = [0, 1].map(|axis| end[axis] + item.position[axis]);
        let mut step = tile.step;
        let mut counts = [1, 1];
        for axis in [0, 1] {
            let size = item.size[axis];
            let area = size + end[axis] - start[axis];
            let period = tile.period[axis];
            let fitting = |extra| {
                if period < 1 {
                    1
                } else {
                    (area - size) / period + extra
                }
            };
            if tile.mode & FIXED != 0 {
                counts[axis] = fitting(1);
            } else if tile.mode & SPREAD != 0 {
                counts[axis] = fitting(2);
                if counts[axis] > 1 {
                    let gap = (area - counts[axis] * size) / (counts[axis] - 1);
                    step[axis] = (size + gap).max(tile.step[axis]);
                }
            }
        }
        if tile.single {
            counts[0] = 1;
        }
        let [columns, rows] = counts.map(|count| count.clamp(0, MAX_TILES));
        let jitters = tile.mode & JITTER != 0;
        let last = end[0] + tile.jitter[0] / 2;
        let mut position = start;
        for _ in 0..rows {
            for column in 1..=MAX_TILES {
                let mut place = position;
                if jitters {
                    // Horizontally, it adds up along the row.
                    position[0] += self.jitter(tile.jitter[0]);
                    place = [position[0], position[1] + self.jitter(tile.jitter[1])];
                }
                self.show(item.sprite, place);
                position[0] += step[0];
                let ends = if jitters {
                    tile.single || position[0] > last
                } else {
                    column >= columns
                };
                if ends {
                    break;
                }
            }
            if !tile.single {
                position[0] = start[0];
            }
            position[1] += step[1];
        }
    }

    fn jitter(&mut self, size: i32) -> i32 {
        self.random([0, size]) - size / 2
    }

    // Pictures.

    fn show(&mut self, sprite: u32, position: [i32; 2]) -> usize {
        let sheet = self.scene.sprites[&sprite].sheet;
        let Sheet { width, height, .. } = self.scene.sheets[&sheet];
        self.pictures.push(Some(Shown {
            sheet,
            position,
            size: [width as i32, height as i32],
            cel: 0,
            visible: true,
        }));
        self.pictures.len() - 1
    }

    fn picture(&mut self, index: usize) -> Option<&mut Shown> {
        self.pictures.get_mut(self.actors[index].shown?)?.as_mut()
    }

    fn move_to(&mut self, index: usize, position: [i32; 2]) {
        if let Some(picture) = self.picture(index) {
            picture.position = position;
        }
    }

    // Actors.

    fn current(&self, index: usize) -> &Step {
        &self.scene.steps[self.actors[index].step]
    }

    fn has(&self, index: usize, flag: u16) -> bool {
        self.actors[index].actor.flags & flag != 0
    }

    fn find(&self, id: i16) -> Option<usize> {
        self.actors.iter().position(|live| live.actor.item.id == id)
    }

    /// Creates the picture of an actor if needed, and shows it.
    fn appear(&mut self, index: usize) {
        if self.actors[index].shown.is_none() {
            let sprite = self.actors[index].actor.item.sprite;
            let Sheet { width, height, .. } = self.scene.sheets[&self.scene.sprites[&sprite].sheet];
            let outside = [-(width as i32) - 1, -(height as i32) - 1];
            let shown = self.show(sprite, outside);
            let live = &mut self.actors[index];
            live.shown = Some(shown);
            live.path = 0;
            live.frame = None;
            live.next = vec![0; self.scene.sprites[&sprite].paths.len()];
        }
        if std::mem::take(&mut self.actors[index].must_show)
            && let Some(picture) = self.picture(index)
        {
            picture.visible = true;
        }
    }

    fn disappear(&mut self, index: usize) {
        if self.has(index, flag::REMOVED) {
            if let Some(picture) = self.actors[index].shown.take() {
                self.pictures[picture] = None;
            }
        } else if self.has(index, flag::HIDDEN) {
            if let Some(picture) = self.picture(index) {
                picture.visible = false;
            }
            self.actors[index].must_show = true;
        }
    }

    fn put(&mut self, index: usize, place: Place) {
        let Some(picture) = self.picture(index) else {
            return;
        };
        let mut position = picture.position;
        let shown_size = picture.size;
        let Actor {
            item, start, edge, ..
        } = &self.actors[index].actor;
        let [width, height] = self.screen;
        match place {
            Place::Edge | Place::Start => {
                position = anchor(*start, item.anchor, self.screen);
                if matches!(place, Place::Edge) {
                    match edge {
                        6 => position[1] = -item.size[1],
                        7 => position[0] = width,
                        8 => position[1] = height,
                        9 => position[0] = -item.size[0],
                        _ => {}
                    }
                }
            }
            // As in the original, an actor sent to the right or to the bottom is
            // still outside: if it does not move at once, it is sent back. Few of
            // those that leave by the left or by the top are seen again.
            Place::Opposite => match self.outside(index) {
                Some(Side::Top) => position[1] = height,
                Some(Side::Right) => position[0] = -shown_size[0],
                Some(Side::Bottom) => position[1] = -shown_size[1],
                Some(Side::Left) => position[0] = width,
                None => {}
            },
        }
        self.move_to(index, position);
    }

    /// The side of the screen where an actor left it entirely.
    fn outside(&self, index: usize) -> Option<Side> {
        let Rect {
            left,
            top,
            right,
            bottom,
        } = self.pictures[self.actors[index].shown?].as_ref()?.rect();
        if bottom < 0 {
            Some(Side::Top)
        } else if right < 0 {
            Some(Side::Left)
        } else if top >= self.screen[1] {
            Some(Side::Bottom)
        } else if left >= self.screen[0] {
            Some(Side::Right)
        } else {
            None
        }
    }

    fn first_place(&self, index: usize) -> Place {
        if self.has(index, flag::STARTS_AT_EDGE) {
            Place::Edge
        } else {
            Place::Start
        }
    }

    fn return_place(&self, index: usize) -> Place {
        if self.has(index, flag::RETURNS_AT_EDGE) {
            Place::Edge
        } else {
            Place::Start
        }
    }

    fn enter(&mut self, index: usize, state: State) {
        use State::{Delayed, Finished, Moving, New, Paused, Resting, Waiting};
        let old = self.actors[index].state;
        match (old, state) {
            (Moving, Moving) => return,
            (New, Waiting | Delayed) => {
                if !self.has(index, flag::REMOVED) {
                    self.actors[index].must_show = !self.has(index, flag::HIDDEN);
                    self.appear(index);
                    self.disappear(index);
                    self.put(index, self.first_place(index));
                }
            }
            (New | Waiting | Delayed, Moving) => {
                self.announce(index, event::APPEARS);
                self.appear(index);
                self.put(index, self.first_place(index));
            }
            (Finished, Moving) => {
                self.announce(index, event::APPEARS);
                self.appear(index);
            }
            (Resting | Paused, Moving) => self.appear(index),
            (Moving, _) => self.disappear(index),
            _ => {}
        }
        self.actors[index].state = state;
    }

    // Steps.

    fn start(&mut self, index: usize) {
        let [first, last] = self.actors[index].actor.sequence;
        if first == 0 {
            return;
        }
        self.actors[index].step = first as usize;
        let waits = |step: &Step| step.kind == 0 && step.event != 0;
        match self.actors[index].state {
            State::New => {
                if self.has(index, flag::SKIPS_FIRST_EVENT) && waits(self.current(index)) {
                    self.advance(index);
                } else {
                    self.play(index);
                }
            }
            State::Finished => {
                if self.has(index, flag::REPLACED_AT_RESTART) {
                    self.put(index, self.return_place(index));
                }
                if self.has(index, flag::SKIPS_WAITS) {
                    while self.current(index).kind == 0 {
                        if self.actors[index].step == last as usize {
                            return;
                        }
                        self.actors[index].step += 1;
                    }
                    self.play(index);
                } else if waits(self.current(index)) {
                    self.play(index);
                }
            }
            _ => self.play(index),
        }
    }

    fn advance(&mut self, index: usize) {
        let live = &mut self.actors[index];
        if live.step < live.actor.sequence[1] as usize {
            live.step += 1;
            self.play(index);
            return;
        }
        self.announce(index, event::FINISHES);
        let live = &mut self.actors[index];
        live.waiting = 0;
        live.timers = 0;
        self.enter(index, State::Finished);
        self.start(index);
    }

    fn play(&mut self, index: usize) {
        const MOVES: i32 = 2;
        let step = self.current(index).clone();
        let live = &mut self.actors[index];
        live.waiting = 0;
        live.timers = 0;
        if step.kind != MOVES {
            if step.event != 0 {
                self.watch(index, &step);
                self.enter(index, State::Waiting);
            } else if step.timers & timer::DELAY != 0 {
                self.set_timer(index, timer::DELAY, step.delay);
                self.enter(index, State::Delayed);
            } else {
                self.advance(index);
            }
            return;
        }
        self.appear(index);
        self.follow(index, step.path);
        self.enter(index, State::Moving);
        if step.timers & timer::DURATION != 0 {
            self.set_timer(index, timer::DURATION, step.duration);
        } else if step.timers & timer::COUNT != 0 {
            self.set_timer(index, timer::COUNT, step.count);
        } else if step.event != 0 {
            self.watch(index, &step);
        }
        let flags = &mut self.actors[index].actor.flags;
        *flags = *flags & !flag::OF_STEPS | step.flags & flag::OF_STEPS;
    }

    // Events.

    fn watch(&mut self, index: usize, step: &Step) {
        if let Some(watched) = self.find(step.watched) {
            self.actors[watched].watchers += 1;
            self.actors[watched].watched_events |= step.event;
            self.actors[index].waiting = step.event;
        }
    }

    /// Lets the actors that waited for this event go on.
    fn announce(&mut self, index: usize, event: u32) {
        let live = &self.actors[index];
        if live.watchers == 0 || live.watched_events & event == 0 {
            return;
        }
        let id = live.actor.item.id;
        let waiting: Vec<usize> = (0..self.actors.len())
            .filter(|&other| self.waits(other, id, event))
            .collect();
        if waiting.is_empty() {
            self.actors[index].watched_events &= !event;
        }
        self.release(index, &waiting);
    }

    fn waits(&self, index: usize, watched: i16, event: u32) -> bool {
        self.actors[index].waiting & event != 0 && self.current(index).watched == watched
    }

    fn release(&mut self, watched: usize, waiting: &[usize]) {
        for &index in waiting {
            let live = &mut self.actors[watched];
            live.watchers -= 1;
            if live.watchers < 1 {
                live.watchers = 0;
                live.watched_events = 0;
            }
            self.actors[index].waiting = 0;
            self.advance(index);
        }
    }

    fn check_meetings(&mut self, index: usize) {
        let live = &self.actors[index];
        if live.watchers == 0 || live.watched_events & event::MEETS == 0 {
            return;
        }
        let id = live.actor.item.id;
        let Some(rect) = self.actor_rect(index) else {
            return;
        };
        let (mut met, mut any) = (Vec::new(), false);
        for other in 0..self.actors.len() {
            if self.waits(other, id, event::MEETS) {
                any = true;
                let target = self.target_rect(self.current(other).met);
                if target.is_some_and(|target| target.intersect(rect).is_some()) {
                    met.push(other);
                }
            }
        }
        if !any {
            self.actors[index].watched_events &= !event::MEETS;
        }
        self.release(index, &met);
    }

    fn actor_rect(&self, index: usize) -> Option<Rect> {
        let picture = self.pictures[self.actors[index].shown?].as_ref()?;
        Some(picture.rect())
    }

    fn target_rect(&self, id: i16) -> Option<Rect> {
        let item = match self.find(id) {
            Some(index) if self.actors[index].actor.item.kind == 0 => {
                return self.actor_rect(index);
            }
            Some(index) => &self.actors[index].actor.item,
            None => self.scene.statics.iter().find(|item| item.id == id)?,
        };
        let [left, top] = anchor(item.position, item.anchor, self.screen);
        Some(Rect {
            left,
            top,
            right: left + item.size[0],
            bottom: top + item.size[1],
        })
    }

    // Timers.

    fn set_timer(&mut self, index: usize, timer: u32, range: [i32; 2]) {
        let value = self.random(range);
        let end = self
            .now
            .wrapping_add_signed(value.wrapping_mul(TICK as i32));
        let live = &mut self.actors[index];
        match timer {
            timer::COUNT => live.count = value,
            timer::DURATION => live.duration_end = end,
            _ => live.alarm = end,
        }
        live.timers |= timer;
    }

    fn timer_ended(&mut self, index: usize) -> bool {
        const ALARMS: u32 = timer::DELAY | timer::REST | timer::PAUSE;
        let now = self.now;
        let live = &mut self.actors[index];
        let ended = if live.timers & ALARMS != 0 {
            if now < live.alarm {
                return false;
            }
            ALARMS
        } else if live.timers & timer::COUNT != 0 && live.count == 0 {
            timer::COUNT
        } else if live.timers & timer::DURATION != 0 && now >= live.duration_end {
            timer::DURATION
        } else {
            return false;
        };
        live.timers &= !ended;
        true
    }

    fn end_timer(&mut self, index: usize) {
        match self.actors[index].state {
            State::Resting => self.restart_path(index),
            State::Paused => self.come_back(index),
            _ => self.advance(index),
        }
    }

    // Moves.

    fn paths(&self, index: usize) -> &[Path] {
        &self.scene.sprites[&self.actors[index].actor.item.sprite].paths
    }

    fn follow(&mut self, index: usize, path: i16) {
        let count = self.paths(index).len();
        let live = &mut self.actors[index];
        if let Ok(path) = usize::try_from(path)
            && path < count
            && path != live.path
        {
            live.path = path;
            live.frame = None;
        }
        let cel = match (self.actors[index].frame, self.paths(index)) {
            (Some(_), paths @ [_, ..]) => paths[self.actors[index].path]
                .frames
                .first()
                .map_or(0, |frame| frame.cel),
            _ => 0,
        };
        self.set_cel(index, cel);
    }

    fn set_cel(&mut self, index: usize, cel: usize) {
        let sheet = self.scene.sprites[&self.actors[index].actor.item.sprite].sheet;
        let last = self.scene.sheets[&sheet].cels - 1;
        if let Some(picture) = self.picture(index) {
            picture.cel = cel.min(last);
        }
    }

    /// Goes to the next frame when it is time. Returns true at the last one.
    fn animate(&mut self, index: usize) -> bool {
        let now = self.now;
        let live = &self.actors[index];
        let Some(path) = self.paths(index).get(live.path) else {
            return false;
        };
        if now < live.next[live.path] {
            return false;
        }
        let next = now + path.interval;
        let count = path.frames.len();
        let mut change = None;
        if count > 0 {
            let number = live.frame.map_or(0, |frame| frame + 1) % count;
            let frame = &path.frames[number];
            change = Some((number, frame.offset, frame.cel));
        }
        let live = &mut self.actors[index];
        live.next[live.path] = next;
        let Some((number, offset, cel)) = change else {
            return true;
        };
        live.frame = Some(number);
        if let Some(picture) = self.picture(index) {
            picture.position[0] += offset[0];
            picture.position[1] += offset[1];
        }
        self.set_cel(index, cel);
        number + 1 == count
    }

    fn end_path(&mut self, index: usize) {
        if self.has(index, flag::RESTS) {
            let rest = self.current(index).rest;
            self.set_timer(index, timer::REST, rest);
            self.enter(index, State::Resting);
        } else {
            self.restart_path(index);
        }
    }

    fn restart_path(&mut self, index: usize) {
        if self.has(index, flag::PATH_REPLACES) {
            self.put(index, self.return_place(index));
        }
        if self.actors[index].timers & timer::COUNT != 0 {
            self.actors[index].count -= 1;
        }
        if self.has(index, flag::PATH_ENDS_STEP) {
            self.advance(index);
            return;
        }
        self.enter(index, State::Moving);
        if self.timer_ended(index) {
            self.end_timer(index);
        }
    }

    fn exit(&mut self, index: usize) {
        self.announce(index, event::EXITS);
        if self.has(index, flag::EXIT_PAUSES) {
            let pause = self.current(index).pause;
            self.set_timer(index, timer::PAUSE, pause);
            self.enter(index, State::Paused);
        } else {
            self.come_back(index);
        }
    }

    fn come_back(&mut self, index: usize) {
        self.enter(index, State::Moving);
        let place = if self.has(index, flag::RETURNS_TO_START) {
            self.return_place(index)
        } else {
            Place::Opposite
        };
        self.put(index, place);
        if self.has(index, flag::EXIT_ENDS_STEP) {
            self.advance(index);
        }
    }

    /// Updates the scene. Returns the parts of the screen that changed.
    pub fn update(&mut self, now: u32) -> Vec<Rect> {
        self.now = now;
        let before = self.pictures.clone();
        for index in 0..self.actors.len() {
            if self.actors[index].state == State::Moving {
                self.check_meetings(index);
                if self.actors[index].state == State::Moving && self.outside(index).is_some() {
                    self.exit(index);
                }
            }
            if self.actors[index].timers != 0 && self.timer_ended(index) {
                self.end_timer(index);
            }
            if self.actors[index].state == State::Moving && self.animate(index) {
                self.end_path(index);
            }
        }
        let visible = |picture: &Option<Shown>| {
            picture
                .as_ref()
                .filter(|picture| picture.visible)
                .map(Shown::rect)
        };
        let mut changes = Vec::new();
        for (index, new) in self.pictures.iter().enumerate() {
            let old = before.get(index).unwrap_or(&None);
            if old != new {
                changes.extend(visible(old));
                changes.extend(visible(new));
            }
        }
        if self.pictures.iter().any(Option::is_none) {
            self.forget_removed();
        }
        changes
    }

    /// How long nothing changes after an update, in milliseconds.
    pub fn idle_time(&self) -> u32 {
        const SHORTEST: u32 = 10;
        const LONGEST: u32 = 500;
        let mut next = self.now + LONGEST;
        for (index, live) in self.actors.iter().enumerate() {
            if live.state == State::Moving {
                if self.outside(index).is_some() {
                    return SHORTEST;
                }
                if let Some(&move_time) = live.next.get(live.path) {
                    next = next.min(move_time);
                }
            }
            if live.timers & (timer::DELAY | timer::REST | timer::PAUSE) != 0 {
                next = next.min(live.alarm);
            } else if live.timers & timer::DURATION != 0 {
                next = next.min(live.duration_end);
            }
        }
        next.saturating_sub(self.now).max(1)
    }

    fn forget_removed(&mut self) {
        let mut kept = 0;
        let places: Vec<usize> = self
            .pictures
            .iter()
            .map(|picture| {
                let place = kept;
                kept += usize::from(picture.is_some());
                place
            })
            .collect();
        for live in &mut self.actors {
            live.shown = live.shown.map(|shown| places[shown]);
        }
        self.pictures.retain(Option::is_some);
    }

    /// Draws a part of the scene, as rows of `0xRRGGBB`.
    pub fn draw(&self, area: Rect) -> Vec<u32> {
        let width = (area.right - area.left) as usize;
        let mut pixels = vec![0; width * (area.bottom - area.top) as usize];
        for picture in self.pictures.iter().flatten() {
            let rect = picture.rect();
            let Some(part) = rect.intersect(area).filter(|_| picture.visible) else {
                continue;
            };
            let sheet = &self.scene.sheets[&picture.sheet];
            for y in part.top..part.bottom {
                let row = (y - area.top) as usize * width;
                for x in part.left..part.right {
                    let (from_x, from_y) = ((x - rect.left) as usize, (y - rect.top) as usize);
                    if let Some(color) = sheet.pixel(picture.cel, from_x, from_y) {
                        pixels[row + (x - area.left) as usize] = color;
                    }
                }
            }
        }
        pixels
    }
}
