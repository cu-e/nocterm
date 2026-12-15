//! Reserve space before decoding without scanning or allocating full rasters.
use super::{Format, MAX_DIMENSION, MAX_PIXELS, Source, sixel_size};
use crate::TermSize;
use base64::{Engine as _, engine::general_purpose::STANDARD};

#[derive(Clone, Copy, Default)]
pub(super) enum Extent {
    #[default]
    Auto,
    Cells(u16),
    Pixels(u16),
    Percent(u16),
}
impl Extent {
    pub(super) fn parse(text: &str) -> Option<Self> {
        if text == "auto" {
            return Some(Self::Auto);
        }
        if let Some(number) = text.strip_suffix("px") {
            return Some(Self::Pixels(number.parse().ok()?));
        }
        if let Some(number) = text.strip_suffix('%') {
            return Some(Self::Percent(number.parse().ok()?));
        }
        Some(Self::Cells(text.parse().ok()?))
    }
    fn pixels(self, cell: u32, total: u32) -> Option<u32> {
        match self {
            Self::Auto => None,
            Self::Cells(n) => Some(u32::from(n).saturating_mul(cell)),
            Self::Pixels(n) => Some(u32::from(n)),
            Self::Percent(n) => Some(total.saturating_mul(u32::from(n.min(100))) / 100),
        }
        .filter(|n| *n > 0)
    }
}
#[derive(Clone, Copy, Default)]
pub(super) struct Layout {
    pub width: Extent,
    pub height: Extent,
    pub stretch: bool,
    pub stationary: bool,
}
impl Layout {
    pub(super) fn cells(self, term: TermSize, col: u16, natural: Option<(u32, u32)>) -> (u16, u16) {
        let cw = u32::from(if term.cell_width == 0 {
            8
        } else {
            term.cell_width
        });
        let ch = u32::from(if term.cell_height == 0 {
            16
        } else {
            term.cell_height
        });
        let max_cols = term.cols.saturating_sub(col).max(1);
        let max_rows = term.rows.min(1024);
        let w = self.width.pixels(cw, u32::from(term.cols) * cw);
        let h = self.height.pixels(ch, u32::from(term.rows) * ch);
        let (w, h) = match natural {
            Some((x, y)) if !self.stretch || w.is_none() || h.is_none() => {
                let sx = w.map(|w| f64::from(w) / f64::from(x));
                let sy = h.map(|h| f64::from(h) / f64::from(y));
                let scale = match (sx, sy) {
                    (Some(a), Some(b)) => a.min(b),
                    (Some(a), None) | (None, Some(a)) => a,
                    _ => 1.,
                }
                .min(f64::from(u32::from(max_cols) * cw) / f64::from(x))
                .min(f64::from(u32::from(max_rows) * ch) / f64::from(y));
                (
                    (f64::from(x) * scale).ceil() as u32,
                    (f64::from(y) * scale).ceil() as u32,
                )
            }
            _ => (w.unwrap_or(40 * cw), h.unwrap_or(12 * ch)),
        };
        (
            w.div_ceil(cw).clamp(1, u32::from(max_cols)) as u16,
            h.div_ceil(ch).clamp(1, u32::from(max_rows)) as u16,
        )
    }
}

pub(super) fn dimensions(source: &Source) -> Option<(u32, u32)> {
    let (width, height) = match source.format {
        Format::Rgb { width, height, .. } => (width, height),
        Format::Sixel { .. } => sixel_size::dimensions(&source.bytes)?,
        Format::File if source.zlib => return None,
        Format::File => {
            let mut prefix = [0u8; 3072];
            let encoded = &source.bytes[..source.bytes.len().min(4096)];
            let n = STANDARD.decode_slice(encoded, &mut prefix).ok()?;
            file_size(&prefix[..n])?
        }
    };
    (width > 0
        && height > 0
        && width <= MAX_DIMENSION
        && height <= MAX_DIMENSION
        && width as usize * height as usize <= MAX_PIXELS)
        .then_some((width, height))
}

fn file_size(data: &[u8]) -> Option<(u32, u32)> {
    let be = |i| Some(u32::from_be_bytes(data.get(i..i + 4)?.try_into().ok()?));
    let le = |i| {
        Some(u32::from(u16::from_le_bytes(
            data.get(i..i + 2)?.try_into().ok()?,
        )))
    };
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be(16)?, be(20)?));
    }
    if data.starts_with(b"GIF8") {
        return Some((le(6)?, le(8)?));
    }
    if data.get(8..12) == Some(b"WEBP") {
        return match data.get(12..16)? {
            b"VP8 " => Some((le(26)? & 0x3fff, le(28)? & 0x3fff)),
            b"VP8L" => {
                let packed = u32::from_le_bytes(data.get(21..25)?.try_into().ok()?);
                Some(((packed & 0x3fff) + 1, ((packed >> 14) & 0x3fff) + 1))
            }
            b"VP8X" => Some((le(24)? + 1, le(27)? + 1)),
            _ => None,
        };
    }
    let mut jpeg = data.strip_prefix(b"\xff\xd8")?;
    while jpeg.first() == Some(&0xff) {
        let marker = *jpeg.get(1)?;
        let word = |i| Some(u16::from_be_bytes(jpeg.get(i..i + 2)?.try_into().ok()?));
        if matches!(marker,0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
            return Some((u32::from(word(7)?), u32::from(word(5)?)));
        }
        jpeg = jpeg.get(2 + usize::from(word(2)?)..)?;
    }
    None
}
