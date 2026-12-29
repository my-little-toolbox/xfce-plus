//! Icon and pointer themes, in the formats of X11 desktops.

use std::path::PathBuf;

use image::imageops::{FilterType, resize};
use image::{ImageFormat, RgbaImage};

use crate::parse::PointerImage;

type Files = Vec<(PathBuf, Vec<u8>)>;

/// Names given by desktops to the icons of `DesktopIcon::ALL`, with the full
/// recycle bin last. The personal folder takes the icon of "My Documents".
const ICON_NAMES: [&[&str]; 5] = [
    &["computer"],
    &["network-workgroup", "folder-remote"],
    &["user-trash"],
    &["user-home", "folder-documents"],
    &["user-trash-full"],
];

/// X11 names of the pointers of `POINTER_ROLES`. The hexadecimal ones are used
/// by old programs that bring their own pictures.
const POINTER_NAMES: [&[&str]; 14] = [
    &["left_ptr", "default", "arrow", "top_left_arrow"],
    &[
        "question_arrow",
        "help",
        "whats_this",
        "left_ptr_help",
        "5c6cd98b3f3ebcb1f9c7f1c204630408",
        "d9ce0ab605698f320427677b458ad60b",
    ],
    &[
        "left_ptr_watch",
        "progress",
        "half-busy",
        "08e8e1c95fe2fc01f976f1e063a24ccd",
        "3ecb610c1bf2410f44200f48c40d3599",
    ],
    &["watch", "wait"],
    &["crosshair", "cross", "tcross", "cross_reverse"],
    &["xterm", "text", "ibeam"],
    &["pencil"],
    &[
        "crossed_circle",
        "not-allowed",
        "forbidden",
        "no-drop",
        "circle",
        "dnd-none",
        "03b6e0fcb3499374a867c041f52298f0",
    ],
    &[
        "sb_v_double_arrow",
        "v_double_arrow",
        "double_arrow",
        "size_ver",
        "ns-resize",
        "n-resize",
        "s-resize",
        "row-resize",
        "top_side",
        "bottom_side",
        "00008160000006810000408080010102",
        "2870a09082c103050810ffdffffe0204",
    ],
    &[
        "sb_h_double_arrow",
        "h_double_arrow",
        "size_hor",
        "ew-resize",
        "e-resize",
        "w-resize",
        "col-resize",
        "left_side",
        "right_side",
        "028006030e0e7ebffc7f7070c0600140",
        "14fef782d02440884392942c11205230",
    ],
    &[
        "bd_double_arrow",
        "size_fdiag",
        "nwse-resize",
        "nw-resize",
        "se-resize",
        "top_left_corner",
        "bottom_right_corner",
        "c7088f0f3e6c8088236ef8e1e3e70000",
    ],
    &[
        "fd_double_arrow",
        "size_bdiag",
        "nesw-resize",
        "ne-resize",
        "sw-resize",
        "top_right_corner",
        "bottom_left_corner",
        "fcf1c3c7cd4491d801f1e1c78f100000",
    ],
    &["fleur", "size_all", "all-scroll", "move", "grabbing"],
    &["up_arrow", "sb_up_arrow", "center_ptr"],
];

/// Factors at which pointers are provided, for high density screens.
const POINTER_SCALES: [u32; 2] = [1, 2];

/// Icons in all the sizes of the theme. Those it lacks come from `parent`.
pub fn icon_theme(name: &str, parent: &str, icons: &[Vec<RgbaImage>]) -> Result<Files, String> {
    let mut files = Files::new();
    let mut sizes = Vec::new();
    for (pictures, names) in icons.iter().zip(ICON_NAMES) {
        for picture in pictures {
            let size = picture.width();
            if !sizes.contains(&size) {
                sizes.push(size);
            }
            let mut bytes = std::io::Cursor::new(Vec::new());
            picture
                .write_to(&mut bytes, ImageFormat::Png)
                .map_err(|error| error.to_string())?;
            for name in names {
                let path = format!("{size}/{name}.png");
                files.push((path.into(), bytes.get_ref().clone()));
            }
        }
    }
    sizes.sort_unstable();
    let list: Vec<String> = sizes.iter().map(u32::to_string).collect();
    let mut index = format!(
        "[Icon Theme]\nName={name}\nComment=Written by xfce-plus\nInherits={parent}\n\
         Directories={}\n",
        list.join(",")
    );
    for size in list {
        index += &format!("\n[{size}]\nSize={size}\nContext=Places\nType=Threshold\n");
    }
    files.push(("index.theme".into(), index.into_bytes()));
    Ok(files)
}

/// Pointers of the theme. Those it lacks come from `parent`.
pub fn pointer_theme(name: &str, parent: &str, pointers: &[Vec<PointerImage>]) -> Files {
    let mut files = Files::new();
    for (frames, names) in pointers.iter().zip(POINTER_NAMES) {
        if !frames.is_empty() {
            let bytes = xcursor(frames);
            for name in names {
                files.push((format!("cursors/{name}").into(), bytes.clone()));
            }
        }
    }
    let index =
        format!("[Icon Theme]\nName={name}\nComment=Written by xfce-plus\nInherits={parent}\n");
    files.push(("index.theme".into(), index.into_bytes()));
    files
}

/// Encodes the frames of a pointer as an Xcursor file.
fn xcursor(frames: &[PointerImage]) -> Vec<u8> {
    const FILE_HEADER: u32 = 16;
    const ENTRY: u32 = 12;
    const IMAGE_HEADER: u32 = 36;
    const IMAGE: u32 = 0xFFFD_0002;

    let images: Vec<(u32, &PointerImage, RgbaImage)> = POINTER_SCALES
        .into_iter()
        .flat_map(|scale| frames.iter().map(move |frame| (scale, frame)))
        .map(|(scale, frame)| {
            let (width, height) = frame.image.dimensions();
            let picture = resize(
                &frame.image,
                width * scale,
                height * scale,
                FilterType::Nearest,
            );
            (scale, frame, picture)
        })
        .collect();

    let mut table = Vec::new();
    let mut data = Vec::new();
    let start = FILE_HEADER + ENTRY * images.len() as u32;
    for (scale, frame, picture) in &images {
        let (width, height) = picture.dimensions();
        // Programs pick the images whose nominal size is the closest.
        let nominal = frame.image.width() * scale;
        table.extend([IMAGE, nominal, start + data.len() as u32]);
        let header = [
            IMAGE_HEADER,
            IMAGE,
            nominal,
            1,
            width,
            height,
            (frame.hotspot.0 * scale).min(width - 1),
            (frame.hotspot.1 * scale).min(height - 1),
            frame.milliseconds,
        ];
        data.extend(header.into_iter().flat_map(u32::to_le_bytes));
        for pixel in picture.pixels() {
            let [r, g, b, a] = pixel.0;
            let premultiplied = |value: u8| (u16::from(value) * u16::from(a) / 255) as u8;
            data.extend([premultiplied(b), premultiplied(g), premultiplied(r), a]);
        }
    }
    let mut file = b"Xcur".to_vec();
    let header = [FILE_HEADER, 0x1_0000, images.len() as u32];
    file.extend(header.into_iter().chain(table).flat_map(u32::to_le_bytes));
    file.extend(data);
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xcursor_layout() {
        let frame = PointerImage {
            image: RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255])),
            hotspot: (1, 0),
            milliseconds: 50,
        };
        let file = xcursor(&[frame]);
        let int = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
        assert_eq!(int(12), 2);
        let first = int(24) as usize;
        assert_eq!(
            (int(first + 16), int(first + 24), int(first + 32)),
            (2, 1, 50)
        );
        assert_eq!(file[first + 36..first + 40], [0, 0, 255, 255]);
        assert_eq!(file.len(), 16 + 24 + 36 + 4 * 4 + 36 + 16 * 4);
    }

    #[test]
    fn icon_theme_lists_its_sizes() {
        let icon = |size| RgbaImage::new(size, size);
        let icons = [vec![icon(48), icon(16)]];
        let files = icon_theme("x", "Parent", &icons).unwrap();
        let (_, index) = files.last().unwrap();
        let index = std::str::from_utf8(index).unwrap();
        assert!(index.contains("Directories=16,48\n") && index.contains("Inherits=Parent\n"));
        assert!(
            files
                .iter()
                .any(|(path, _)| path.ends_with("48/computer.png"))
        );
    }
}
