//! An allocation-free size hint for reserving cells before background decoding.
//! An incomplete or absent hint is never permission to allocate a canvas.
use super::{MAX_DIMENSION, MAX_PIXELS};

const PROBE_BYTES: usize = 8 * 1024;

pub(super) fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let probe = &bytes[..bytes.len().min(PROBE_BYTES)];
    let start = probe.iter().position(|byte| !byte.is_ascii_whitespace())?;
    if let Some(header) = probe[start..].strip_prefix(b"\"") {
        let end = header
            .iter()
            .position(|byte| !byte.is_ascii_digit() && *byte != b';')
            .unwrap_or(header.len());
        if end == header.len() && bytes.len() > PROBE_BYTES {
            return None;
        }
        let mut fields = header[..end].split(|&byte| byte == b';').skip(2);
        if let (Some(w), Some(h)) = (fields.next(), fields.next())
            && let (Some(width), Some(height)) = (decimal(w), decimal(h))
            && width != 0
            && height != 0
        {
            return checked(width, height);
        }
    }
    if bytes.len() > PROBE_BYTES {
        return None;
    }
    // A compact plot without a raster header. Numbers in palette and raster
    // commands cannot themselves be sixel columns.
    let mut x = 0u32;
    let mut y = 0;
    let mut width = 0;
    let mut height = 0;
    let mut repeat = 1;
    let mut input = bytes;
    while let Some((&byte, rest)) = input.split_first() {
        input = rest;
        match byte {
            b'!' => {
                let digits = input.iter().position(|byte| !byte.is_ascii_digit())?;
                repeat = decimal(&input[..digits])?.max(1);
                input = &input[digits..];
            }
            b'$' => x = 0,
            b'-' => {
                x = 0;
                y += 6;
            }
            b'?'..=b'~' => {
                x = x.checked_add(repeat)?;
                width = width.max(x);
                height = y + 6;
                repeat = 1;
            }
            _ => {}
        }
    }
    checked(width, height)
}

fn decimal(bytes: &[u8]) -> Option<u32> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

fn checked(width: u32, height: u32) -> Option<(u32, u32)> {
    (width > 0
        && height > 0
        && width <= MAX_DIMENSION
        && height <= MAX_DIMENSION
        && width as usize * height as usize <= MAX_PIXELS)
        .then_some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_plots_need_a_header_to_reserve_an_exact_area() {
        let mut plot = br#""1;1;320;241#0;2;0;0;0"#.to_vec();
        plot.extend(std::iter::repeat_n(b'?', PROBE_BYTES));
        assert_eq!(dimensions(&plot), Some((320, 241)));
        assert_eq!(dimensions(&[b'~'; PROBE_BYTES + 1]), None);
        assert_eq!(dimensions(br#""1;1;4096;4096@"#), None);
        assert_eq!(dimensions(b"!4294967295~~"), None);
    }

    #[test]
    fn color_layers_share_the_same_band_and_trailing_newlines_add_no_band() {
        assert_eq!(dimensions(b"#1!12~$#2@-#1!5~-"), Some((12, 12)));
        assert_eq!(dimensions(b"\"1;1#1!12~-"), Some((12, 6)));
    }
}
