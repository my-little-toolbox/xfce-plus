//! Reads the scene of a Plus! 95 screen saver from the DLL of its theme.
//!
//! The DLL is only read as data. Its pictures and paths are resources, and its
//! scene is made of tables, found from the operands of the code that uses them.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::explode::explode;

/// Resource types of these DLLs.
const SPRITE: u32 = 0x100;
const SHEET: u32 = 0x101;
const PICTURE: u32 = 0x105;
const PATH: u32 = 0x12c;
const BITMAP: u32 = 2;
/// Stands for the type named "WAVE".
pub(super) const SOUND: u32 = 1 << 31;

const STATIC_SIZE: u32 = 0x54;
const MAX_ITEMS: i32 = 1000;
const MAX_PICTURE: usize = 16 << 20;

/// Where an item is, and how it is repeated.
#[derive(Clone, Debug)]
pub struct Item {
    pub id: i16,
    pub sprite: u32,
    pub position: [i32; 2],
    pub anchor: i32,
    /// Bit 1: drawn once, in the background.
    pub kind: i32,
    pub tile: Option<Tile>,
    pub size: [i32; 2],
    /// Not shown on screens that are smaller in both directions.
    pub min_screen: [i32; 2],
}

#[derive(Clone, Debug)]
pub struct Tile {
    pub single: bool,
    pub mode: i32,
    pub step: [i32; 2],
    pub period: [i32; 2],
    pub end_anchor: i32,
    pub end: [i32; 2],
    pub jitter: [i32; 2],
}

#[derive(Clone, Debug)]
pub struct Actor {
    pub item: Item,
    pub flags: u16,
    pub start: [i32; 2],
    pub edge: i32,
    /// First and last steps.
    pub sequence: [i32; 2],
}

#[derive(Clone, Debug)]
pub struct Step {
    pub path: i16,
    pub kind: i32,
    pub count: [i32; 2],
    pub duration: [i32; 2],
    pub rest: [i32; 2],
    pub delay: [i32; 2],
    pub pause: [i32; 2],
    pub watched: i16,
    pub met: i16,
    pub event: u32,
    pub timers: u32,
    pub flags: u16,
}

pub struct Frame {
    pub offset: [i32; 2],
    pub cel: usize,
    /// Name of the sound that starts with this frame, or zero.
    pub sound: u32,
}

pub struct Path {
    pub interval: u32,
    pub frames: Vec<Frame>,
}

/// The cels of a sprite, side by side.
pub struct Sheet {
    pub cels: usize,
    pub width: usize,
    pub height: usize,
    stride: usize,
    /// `0xRRGGBB`, or `None` where transparent.
    pixels: Vec<Option<u32>>,
}

impl Sheet {
    pub fn pixel(&self, cel: usize, x: usize, y: usize) -> Option<u32> {
        self.pixels[y * self.stride + cel * self.width + x]
    }
}

pub struct Sprite {
    pub sheet: u32,
    pub paths: Vec<Path>,
}

pub struct Scene {
    pub statics: Vec<Item>,
    pub actors: Vec<Actor>,
    pub steps: Vec<Step>,
    pub sprites: HashMap<u32, Sprite>,
    pub sheets: HashMap<u32, Sheet>,
    /// WAVE files.
    pub sounds: HashMap<u32, Vec<u8>>,
}

/// Bytes read at little endian offsets.
#[derive(Clone, Copy)]
pub(super) struct Bytes<'a>(pub(super) &'a [u8]);

impl<'a> Bytes<'a> {
    pub(super) fn array<const N: usize>(self, offset: u32) -> Option<[u8; N]> {
        self.0.get(offset as usize..)?.first_chunk().copied()
    }

    pub(super) fn u16(self, offset: u32) -> Option<u16> {
        self.array(offset).map(u16::from_le_bytes)
    }

    fn i16(self, offset: u32) -> Option<i16> {
        self.array(offset).map(i16::from_le_bytes)
    }

    pub(super) fn u32(self, offset: u32) -> Option<u32> {
        self.array(offset).map(u32::from_le_bytes)
    }

    fn i32(self, offset: u32) -> Option<i32> {
        self.array(offset).map(i32::from_le_bytes)
    }

    fn pair(self, offset: u32) -> Option<[i32; 2]> {
        Some([self.i32(offset)?, self.i32(offset + 4)?])
    }

    fn from(self, offset: u32) -> Option<Bytes<'a>> {
        self.0.get(offset as usize..).map(Bytes)
    }
}

struct Section {
    address: u32,
    size: u32,
    offset: u32,
}

pub(super) struct Library<'a> {
    bytes: Bytes<'a>,
    base: u32,
    sections: Vec<Section>,
    resources: HashMap<(u32, u32), &'a [u8]>,
}

impl<'a> Library<'a> {
    pub(super) fn new(data: &'a [u8]) -> Option<Self> {
        let bytes = Bytes(data);
        let header = bytes.u32(0x3c)?;
        if bytes.array(0)? != *b"MZ" || bytes.array(header)? != *b"PE\0\0" {
            return None;
        }
        let optional = header.checked_add(24)?;
        // 32-bit programs only.
        if bytes.u16(optional)? != 0x10b {
            return None;
        }
        let table = optional + u32::from(bytes.u16(header + 20)?);
        let sections = (0..u32::from(bytes.u16(header + 6)?))
            .map(|index| {
                let section = table + index * 40;
                Some(Section {
                    address: bytes.u32(section + 12)?,
                    size: bytes.u32(section + 16)?,
                    offset: bytes.u32(section + 20)?,
                })
            })
            .collect::<Option<_>>()?;
        let mut library = Self {
            bytes,
            base: bytes.u32(optional + 28)?,
            sections,
            resources: HashMap::new(),
        };
        library.read_resources(bytes.u32(optional + 112)?)?;
        Some(library)
    }

    /// The bytes found at an address relative to the base of the DLL.
    fn at(&self, address: u32) -> Option<Bytes<'a>> {
        let section = self.sections.iter().find(|section| {
            address
                .checked_sub(section.address)
                .is_some_and(|offset| offset < section.size)
        })?;
        self.bytes
            .from(section.offset.checked_add(address - section.address)?)
    }

    /// The bytes found at an absolute address.
    fn pointed(&self, address: u32) -> Option<Bytes<'a>> {
        self.at(address.checked_sub(self.base)?)
    }

    fn read_resources(&mut self, address: u32) -> Option<()> {
        const DIRECTORY: u32 = 1 << 31;
        let root = self.at(address)?;
        let entries = |offset: u32| -> Option<Vec<(u32, u32)>> {
            let named = u32::from(root.u16(offset + 12)?);
            let numbered = u32::from(root.u16(offset + 14)?);
            (0..named + numbered)
                .map(|index| {
                    let entry = offset + 16 + index * 8;
                    Some((root.u32(entry)?, root.u32(entry + 4)?))
                })
                .collect()
        };
        let is_sound = |kind: u32| {
            const NAME: [u16; 5] = [4, b'W' as u16, b'A' as u16, b'V' as u16, b'E' as u16];
            let start = kind & !DIRECTORY;
            (0..)
                .step_by(2)
                .zip(NAME)
                .all(|(offset, unit)| root.u16(start.saturating_add(offset)) == Some(unit))
        };
        for (kind, names) in entries(0)? {
            let kind = match kind {
                kind if kind & DIRECTORY == 0 => kind,
                kind if is_sound(kind) => SOUND,
                _ => continue,
            };
            if names & DIRECTORY == 0 {
                continue;
            }
            for (name, languages) in entries(names & !DIRECTORY)? {
                if languages & DIRECTORY == 0 {
                    continue;
                }
                let &(_, entry) = entries(languages & !DIRECTORY)?.first()?;
                let size = root.u32(entry + 4)? as usize;
                let data = self.at(root.u32(entry)?)?.0.get(..size)?;
                self.resources.insert((kind, name), data);
            }
        }
        Some(())
    }

    pub(super) fn resource(&self, kind: u32, name: u32) -> Option<Bytes<'a>> {
        self.resources.get(&(kind, name)).copied().map(Bytes)
    }

    fn picture(&self, name: u32) -> Option<Vec<u8>> {
        const FILE_HEADER: usize = 14;
        if let Some(packed) = self.resource(PICTURE, name) {
            let size = packed.u32(0)? as usize;
            let bitmap = explode(packed.from(4)?.0, size.min(MAX_PICTURE))?;
            bitmap.get(FILE_HEADER..).map(<[u8]>::to_vec)
        } else {
            self.resource(BITMAP, name).map(|bitmap| bitmap.0.to_vec())
        }
    }

    fn sheet(&self, name: u32) -> Option<Sheet> {
        let sheet = self.resource(SHEET, name)?;
        let (opaque, masked) = (sheet.u16(0)?, sheet.u16(2)?);
        let transparent = (masked != 0).then_some(sheet.u32(4)? & 0xff_ffff);
        let cels = usize::from(sheet.u16(8)?).max(1);
        let picture = self.picture(u32::from(if masked == 0 { opaque } else { masked }))?;
        let mut sheet = decode(&picture, transparent)?;
        sheet.cels = cels;
        sheet.width = sheet.stride / cels;
        (sheet.width > 0).then_some(sheet)
    }

    fn sprite(&self, name: u32) -> Option<Sprite> {
        let sprite = self.resource(SPRITE, name)?;
        let paths = (0..u32::from(sprite.u16(2)?))
            .map(|index| self.path(u32::from(sprite.u16(4 + index * 2)?)))
            .collect::<Option<_>>()?;
        Some(Sprite {
            sheet: u32::from(sprite.u16(0)?),
            paths,
        })
    }

    fn path(&self, name: u32) -> Option<Path> {
        let path = self.resource(PATH, name)?;
        let frames = (0..u32::from(path.u16(2)?))
            .map(|index| {
                let frame = 4 + index * 8;
                Some(Frame {
                    offset: [i32::from(path.i16(frame)?), i32::from(path.i16(frame + 2)?)],
                    cel: usize::from(path.u16(frame + 4)?),
                    sound: u32::from(path.u16(frame + 6)?),
                })
            })
            .collect::<Option<_>>()?;
        Some(Path {
            interval: u32::from(path.u16(0)?),
            frames,
        })
    }
}

/// Unpacks the rows of a compressed bitmap (`BI_RLE8`), of `row_size` bytes each.
/// What the data skips has the color 0.
fn unpack(data: &[u8], row_size: usize, height: usize) -> Option<Vec<u8>> {
    const END_OF_ROW: u8 = 0;
    const END: u8 = 1;
    const MOVE: u8 = 2;
    let size = row_size
        .checked_mul(height)
        .filter(|&size| size <= MAX_PICTURE)?;
    let mut rows = vec![0; size];
    let (mut x, mut y, mut at) = (0, 0, 0);
    let mut put = |x: usize, y: usize, value| {
        if x < row_size && y < height {
            rows[y * row_size + x] = value;
        }
    };
    // Some pictures lack the end mark.
    while let Some(&[count, value]) = data.get(at..at + 2) {
        at += 2;
        match (count, value) {
            (0, END_OF_ROW) => (x, y) = (0, y + 1),
            (0, END) => break,
            (0, MOVE) => {
                let &[right, up] = data.get(at..at + 2)? else {
                    return None;
                };
                at += 2;
                x += usize::from(right);
                y += usize::from(up);
            }
            (0, length) => {
                let length = usize::from(length);
                for &value in data.get(at..at + length)? {
                    put(x, y, value);
                    x += 1;
                }
                at += length.next_multiple_of(2);
            }
            (count, value) => {
                for _ in 0..count {
                    put(x, y, value);
                    x += 1;
                }
            }
        }
    }
    Some(rows)
}

/// Decodes a bitmap of 256 colors.
fn decode(bitmap: &[u8], transparent: Option<u32>) -> Option<Sheet> {
    let bytes = Bytes(bitmap);
    let header = bytes.u32(0)?;
    let width = usize::try_from(bytes.i32(4)?).ok()?;
    let height = usize::try_from(bytes.i32(8)?).ok()?;
    let compression = bytes.u32(16)?;
    if bytes.u16(14)? != 8 || width == 0 || height == 0 {
        return None;
    }
    let colors = match bytes.u32(32)? {
        0 => 256,
        colors => colors.min(256),
    };
    let palette: Vec<u32> = (0..colors)
        .map(|index| Some(bytes.u32(header.checked_add(index * 4)?)? & 0xff_ffff))
        .collect::<Option<_>>()?;
    let rows = bytes.from(header + colors * 4)?.0;
    let row_size = width.next_multiple_of(4);
    let unpacked;
    let rows = match compression {
        0 => rows,
        1 => {
            unpacked = unpack(rows, row_size, height)?;
            &unpacked[..]
        }
        _ => return None,
    };
    let mut pixels = Vec::new();
    for y in (0..height).rev() {
        let row = rows.get(y.checked_mul(row_size)?..)?.get(..width)?;
        pixels.extend(row.iter().map(|&index| {
            let color = palette.get(usize::from(index)).copied().unwrap_or(0);
            (Some(color) != transparent).then_some(color)
        }));
    }
    Some(Sheet {
        cels: 1,
        width,
        height,
        stride: width,
        pixels,
    })
}

fn item(bytes: Bytes) -> Option<Item> {
    let tile = if bytes.i32(0x14)? == 0 {
        None
    } else {
        Some(Tile {
            single: bytes.i32(0x18)? != 0,
            mode: bytes.i32(0x1c)?,
            step: bytes.pair(0x28)?,
            period: bytes.pair(0x30)?,
            end_anchor: bytes.i32(0x38)?,
            end: bytes.pair(0x3c)?,
            jitter: bytes.pair(0x44)?,
        })
    };
    Some(Item {
        id: bytes.i16(0)?,
        sprite: u32::from(bytes.u16(2)?),
        position: bytes.pair(4)?,
        anchor: bytes.i32(0xc)?,
        kind: bytes.i32(0x10)?,
        tile,
        size: bytes.pair(0x20)?,
        min_screen: bytes.pair(0x4c)?,
    })
}

/// How the tables are laid out, which depends on the compiler.
struct Layout {
    /// Start of the code that reads the table of sequences, before its address.
    sequence: [u8; 3],
    /// Unused bytes that align the numbers after the first ones.
    padding: u32,
    actor_size: u32,
    step_size: u32,
}

const LAYOUTS: [Layout; 2] = [
    Layout {
        // `mov eax, [eax * 8 + sequences]`
        sequence: [0x8b, 0x04, 0xc5],
        padding: 0,
        actor_size: 0x9e,
        step_size: 0x40,
    },
    // Baseball, Jungle, Space and Underwater.
    Layout {
        // `mov edx, [eax * 8 + sequences]`
        sequence: [0x8b, 0x14, 0xc5],
        padding: 2,
        actor_size: 0xa0,
        step_size: 0x44,
    },
];

fn step(bytes: Bytes) -> Option<Step> {
    Some(Step {
        path: bytes.i16(2)?,
        kind: bytes.i32(6)?,
        count: bytes.pair(0xa)?,
        duration: bytes.pair(0x12)?,
        rest: bytes.pair(0x1a)?,
        delay: bytes.pair(0x22)?,
        pause: bytes.pair(0x2a)?,
        watched: bytes.i16(0x32)?,
        met: bytes.i16(0x34)?,
        event: bytes.u32(0x36)?,
        timers: bytes.u32(0x3a)?,
        flags: bytes.u16(0x3e)?,
    })
}

impl Scene {
    pub fn read(data: &[u8]) -> Result<Self, &'static str> {
        let library = Library::new(data).ok_or("not a 32-bit Windows library")?;
        Self::from_library(&library).ok_or("not a screen saver of a known kind")
    }

    fn from_library(library: &Library) -> Option<Self> {
        /// Start of `Initialize`.
        const INITIALIZE: [u8; 10] = [0x56, 0xb9, 0x16, 0, 0, 0, 0x8b, 0x74, 0x24, 0x08];

        let text = library.sections.first()?;
        let text = library.at(text.address)?.0.get(..text.size as usize)?;
        let find = |pattern: &[u8]| {
            let offset = text
                .windows(pattern.len())
                .position(|window| window == pattern)?;
            Bytes(text).from(offset as u32)
        };
        let code = find(&INITIALIZE)?;
        let count = |operand| {
            let count = library.pointed(code.u32(operand)?)?.i32(0)?;
            (0..=MAX_ITEMS).contains(&count).then_some(count as u32)
        };
        let table = |operand| library.pointed(code.u32(operand)?);
        let (static_table, step_table, actor_table) = (table(0x4b)?, table(0x6a)?, table(0x70)?);
        let (layout, sequences) = LAYOUTS.iter().find_map(|layout| {
            let address = find(&layout.sequence)?.u32(3)?;
            Some((layout, library.pointed(address)?))
        })?;

        let statics = (0..count(0x3f)?)
            .map(|index| item(static_table.from(index * STATIC_SIZE)?))
            .collect::<Option<Vec<_>>>()?;
        let actors = (0..count(0x5f)?)
            .map(|index| {
                let actor = actor_table.from(index * layout.actor_size)?;
                let padded = actor.from(layout.padding)?;
                let sequence = u32::try_from(padded.i32(0x62)?).ok()?;
                Some(Actor {
                    item: item(actor)?,
                    flags: actor.u16(0x54)?,
                    start: padded.pair(0x56)?,
                    edge: padded.i32(0x5e)?,
                    sequence: sequences.pair(sequence.checked_mul(8)?)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let last = actors.iter().map(|actor| actor.sequence[1]).max()?;
        let steps = (0..=last)
            .take(MAX_ITEMS as usize)
            .map(|index| step(step_table.from(index as u32 * layout.step_size + layout.padding)?))
            .collect::<Option<Vec<_>>>()?;
        if actors.iter().any(|actor| {
            let [first, last] = actor.sequence;
            first < 0 || last < first || last as usize >= steps.len()
        }) {
            return None;
        }

        let mut sprites = HashMap::new();
        let mut sheets = HashMap::new();
        let items = statics.iter().chain(actors.iter().map(|actor| &actor.item));
        for item in items {
            let sprite = library.sprite(item.sprite)?;
            if let Entry::Vacant(sheet) = sheets.entry(sprite.sheet) {
                sheet.insert(library.sheet(sprite.sheet)?);
            }
            sprites.insert(item.sprite, sprite);
        }
        let sounds = library
            .resources
            .iter()
            .filter(|((kind, _), _)| *kind == SOUND)
            .map(|((_, name), data)| (*name, data.to_vec()))
            .collect();
        Some(Self {
            statics,
            actors,
            steps,
            sprites,
            sheets,
            sounds,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressed_rows_are_unpacked() {
        let data = [
            3, 7, 0, 0, // Three times 7, end of the row.
            0, 3, 1, 2, 3, 0, // Three different ones, and a byte to align them.
            0, 2, 0, 1, // One row up.
            9, 5, // Too long for the row.
            0, 1, 4, 4, // Nothing is read after the end.
        ];
        let rows = unpack(&data, 4, 3).unwrap();
        assert_eq!(rows, [7, 7, 7, 0, 1, 2, 3, 0, 0, 0, 0, 5]);
        // Cut in the middle of different ones.
        assert!(unpack(&data[..6], 4, 3).is_none());
        assert!(unpack(&data, usize::MAX, 3).is_none());
    }
}
