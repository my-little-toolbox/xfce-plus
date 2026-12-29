//! Decoders for wallpapers, icons and static or animated pointers.

use std::io::{self, Cursor};
use std::time::Duration;

use eframe::egui::ColorImage;
use image::RgbaImage;
use image::imageops::FilterType;

use crate::theme::Frame;
use crate::ui::preview;

/// Size of icons and pointers on the desktop.
const ICON_SIZE: u32 = 32;
/// Durations in `.ani` files are in sixtieths of a second.
const JIFFY: f32 = 1.0 / 60.0;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Decodes a wallpaper and stretches it to the preview.
pub fn wallpaper(bytes: &[u8]) -> io::Result<ColorImage> {
    let image = image::load_from_memory(bytes).map_err(|error| invalid(&error.to_string()))?;
    let (width, height) = preview::SIZE;
    let scaled = image
        .resize_exact(width as u32, height as u32, FilterType::Triangle)
        .into_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied([width, height], &scaled))
}

/// Picks the 32x32 image with the most colors in an `.ico` or `.cur` file.
pub fn icon(bytes: &[u8]) -> io::Result<ColorImage> {
    Ok(icon_with_hotspot(bytes)?.0)
}

fn icon_with_hotspot(bytes: &[u8]) -> io::Result<(ColorImage, (u32, u32))> {
    let directory = ico::IconDir::read(Cursor::new(bytes))?;
    let mut entries: Vec<_> = directory.entries().iter().collect();
    // The color depth is unknown before decoding in pointers: the size of the
    // data tells it as well.
    entries.sort_by_key(|entry| {
        let distance = entry.width().abs_diff(ICON_SIZE);
        (distance, std::cmp::Reverse(entry.data().len()))
    });
    let mut last_error = invalid("no image");
    for entry in entries {
        match entry.decode() {
            Ok(image) => {
                let size = [image.width() as usize, image.height() as usize];
                let (x, y) = entry.cursor_hotspot().unwrap_or_default();
                let picture = ColorImage::from_rgba_unmultiplied(size, image.rgba_data());
                return Ok((picture, (x.into(), y.into())));
            }
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// Decodes the best image of each size of an `.ico` file.
pub fn icon_sizes(bytes: &[u8]) -> io::Result<Vec<RgbaImage>> {
    let directory = ico::IconDir::read(Cursor::new(bytes))?;
    let mut entries: Vec<_> = directory.entries().iter().collect();
    entries.sort_by_key(|entry| (entry.width(), std::cmp::Reverse(entry.data().len())));
    let mut images: Vec<RgbaImage> = Vec::new();
    for entry in entries {
        let known = images
            .last()
            .is_some_and(|last| last.width() == entry.width());
        // Icons are square: a few files have odd extra images.
        if known || entry.width() != entry.height() {
            continue;
        }
        if let Ok(image) = entry.decode() {
            let (width, height) = (image.width(), image.height());
            images.extend(RgbaImage::from_raw(width, height, image.into_rgba_data()));
        }
    }
    if images.is_empty() {
        return Err(invalid("no image"));
    }
    Ok(images)
}

/// Decodes a `.cur` or `.ani` file.
pub fn pointer(bytes: &[u8]) -> io::Result<Vec<Frame>> {
    if bytes.starts_with(b"RIFF") {
        return animated(bytes);
    }
    let (image, hotspot) = icon_with_hotspot(bytes)?;
    Ok(vec![Frame {
        image,
        hotspot,
        duration: Duration::MAX,
    }])
}

/// Splits RIFF data into chunks, stopping at the first malformed one.
fn chunks(mut data: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut found = Vec::new();
    while let Some((header, rest)) = data.split_at_checked(8) {
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let Some((content, _)) = rest.split_at_checked(size) else {
            break;
        };
        found.push((&header[..4], content));
        // Chunks are aligned on two bytes.
        data = rest.get(size + size % 2..).unwrap_or_default();
    }
    found
}

fn animated(bytes: &[u8]) -> io::Result<Vec<Frame>> {
    let numbers = |data: &[u8]| -> Vec<u32> {
        data.as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect()
    };
    let mut images = Vec::new();
    let mut sequence = Vec::new();
    let mut rates = Vec::new();
    let mut default_rate = 10;
    for (kind, content) in chunks(bytes.get(12..).unwrap_or_default()) {
        match kind {
            b"anih" => default_rate = numbers(content).get(7).copied().unwrap_or(default_rate),
            b"seq " => sequence = numbers(content),
            b"rate" => rates = numbers(content),
            b"LIST" if content.starts_with(b"fram") => {
                for (kind, content) in chunks(&content[4..]) {
                    if kind == b"icon" {
                        images.push(icon_with_hotspot(content)?);
                    }
                }
            }
            _ => {}
        }
    }
    if images.is_empty() {
        return Err(invalid("no frame"));
    }
    if sequence.is_empty() {
        sequence = (0..images.len() as u32).collect();
    }
    let frames: Vec<Frame> = sequence
        .iter()
        .enumerate()
        .filter_map(|(step, &index)| {
            let jiffies = rates.get(step).copied().unwrap_or(default_rate);
            let (image, hotspot) = images.get(index as usize)?.clone();
            Some(Frame {
                image,
                hotspot,
                duration: Duration::from_secs_f32(jiffies.clamp(1, 600) as f32 * JIFFY),
            })
        })
        .collect();
    if frames.is_empty() {
        return Err(invalid("no frame in sequence"));
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_data_is_an_error() {
        for bytes in [
            &b""[..],
            b"RIFF",
            b"RIFF\0\0\0\0ACON",
            b"RIFF\0\0\0\0ACONLIST\xff\xff\xff\xffx",
        ] {
            assert!(pointer(bytes).is_err());
            assert!(icon(bytes).is_err());
            assert!(wallpaper(bytes).is_err());
        }
    }

    #[test]
    fn chunks_are_aligned() {
        let data = b"aaaa\x01\0\0\0x\0bbbb\x02\0\0\0yz";
        assert_eq!(chunks(data), [(&b"aaaa"[..], &b"x"[..]), (b"bbbb", b"yz")]);
    }
}
