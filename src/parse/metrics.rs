//! `[Metrics]`: Windows structures stored as lists of decimal bytes.

use super::ini::Ini;
use crate::theme::{FontSpec, FontSpecs, Metrics};

/// Smallest size of "MS Sans Serif", a bitmap font.
const MIN_FONT_HEIGHT: u32 = 11;

struct Bytes(Vec<u8>);

impl Bytes {
    fn read(ini: &Ini, key: &str) -> Option<Self> {
        ini.get("Metrics", key)?
            .split_whitespace()
            .map(|byte| byte.parse().ok())
            .collect::<Option<_>>()
            .map(Self)
    }

    fn int(&self, offset: usize) -> Option<i32> {
        let bytes = self.0.get(offset..offset + 4)?;
        Some(i32::from_le_bytes(bytes.try_into().ok()?))
    }

    fn size(&self, offset: usize) -> Option<f32> {
        Some(self.int(offset)?.clamp(8, 40) as f32)
    }

    /// Reads a `LOGFONTA`.
    fn font(&self, offset: usize) -> Option<FontSpec> {
        let name = self.0.get(offset + 28..offset + 60)?;
        let name = name.split(|&byte| byte == 0).next()?;
        let (family, _, _) = encoding_rs::WINDOWS_1252.decode(name);
        Some(FontSpec {
            family: family.into_owned(),
            height: self.int(offset)?.unsigned_abs().clamp(MIN_FONT_HEIGHT, 32),
            bold: self.int(offset + 16)? >= 600,
            italic: *self.0.get(offset + 20)? != 0,
        })
    }
}

/// Reads the sizes and fonts of windows. `None` if absent or malformed.
pub fn read(ini: &Ini) -> Option<(Metrics, FontSpecs)> {
    // Offsets in NONCLIENTMETRICSA and ICONMETRICSA.
    let window = Bytes::read(ini, "NonclientMetrics")?;
    let metrics = Metrics {
        scroll_width: window.size(8)?,
        caption_button_width: window.size(16)? - 2.0,
        caption_height: window.size(20)?,
        menu_height: window.size(156)? - 1.0,
    };
    let message = window.font(280)?;
    let icon = Bytes::read(ini, "IconMetrics").and_then(|icon| icon.font(16));
    let fonts = FontSpecs {
        caption: window.font(24)?,
        menu: window.font(160)?,
        icon: icon.unwrap_or_else(|| message.clone()),
        message,
    };
    Some((metrics, fonts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_window_metrics() {
        let mut bytes = vec![0u8; 340];
        let mut put = |offset: usize, value: i32| {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        };
        put(8, 13);
        put(16, 20);
        put(20, 22);
        put(24, -16);
        put(40, 700);
        put(156, 18);
        put(160, -8);
        bytes[44] = 1;
        bytes[52..57].copy_from_slice(b"Arial");
        let text: Vec<String> = bytes.iter().map(u8::to_string).collect();
        let source = format!("[Metrics]\nNonclientMetrics={}\n", text.join(" "));
        let (metrics, fonts) = read(&Ini::parse(source.as_bytes())).unwrap();
        assert_eq!(metrics.caption_height, 22.0);
        assert_eq!(metrics.caption_button_width, 18.0);
        assert_eq!(metrics.scroll_width, 13.0);
        assert_eq!(fonts.caption.family, "Arial");
        assert_eq!(fonts.caption.height, 16);
        assert!(fonts.caption.bold && fonts.caption.italic);
        assert_eq!(fonts.menu.height, MIN_FONT_HEIGHT);
    }

    #[test]
    fn malformed_metrics_are_ignored() {
        for value in ["", "1 2 3", "1 2 x", "300 1"] {
            let source = format!("[Metrics]\nNonclientMetrics={value}\n");
            assert!(read(&Ini::parse(source.as_bytes())).is_none());
        }
    }
}
