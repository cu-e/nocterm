//! DEC SIXEL. Data columns hold six bits, top pixel first. Color runs can
//! return to the left edge and overprint a band without erasing its other dots.
mod palette;

use image::{Rgba, RgbaImage};
use nocterm_vt::graphics::{DecodeError, MAX_DIMENSION, MAX_PIXELS};
use palette::Palette;

/// Charge every colored dot, including repeated draws at the same location.
/// Empty runs only advance the cursor and never expand into a pixel loop.
const MAX_WRITES: usize = 4 * MAX_PIXELS;

pub(crate) fn decode(bytes: &[u8], transparent: bool) -> Result<RgbaImage, DecodeError> {
    // Check geometry and aggregate work before allocating. A streaming second
    // pass avoids retaining a draw list proportional to the encoded input.
    let (width, height) = walk(bytes, None)?;
    let mut image = if transparent {
        RgbaImage::new(width, height)
    } else {
        RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 255]))
    };
    walk(bytes, Some(&mut image))?;
    Ok(image)
}

fn walk(mut input: &[u8], mut target: Option<&mut RgbaImage>) -> Result<(u32, u32), DecodeError> {
    let mut raster = Raster::default();
    let mut palette = Palette::new();
    let mut fields = [0; 5];
    while let Some((&byte, rest)) = input.split_first() {
        input = rest;
        match byte {
            b'"' => {
                let dimensions = parameters(&mut input, &mut fields)?;
                raster.declare(dimensions)?;
            }
            b'#' => {
                let [index, colors @ ..] = parameters(&mut input, &mut fields)? else {
                    return Err(DecodeError::Invalid);
                };
                palette.select(*index, colors)?;
            }
            b'$' => raster.x = 0,
            b'-' => {
                raster.x = 0;
                raster.band += 6;
                if raster.band >= MAX_DIMENSION + 6 {
                    return Err(DecodeError::Limit);
                }
            }
            b'!' | b'?'..=b'~' => {
                let (repeat, bits) = if byte == b'!' {
                    let count = number(&mut input)?.max(1);
                    let Some((&column @ b'?'..=b'~', rest)) = input.split_first() else {
                        return Err(DecodeError::Invalid);
                    };
                    input = rest;
                    (count, column - b'?')
                } else {
                    (1, byte - b'?')
                };
                let start = raster.x;
                raster.columns(repeat, bits)?;
                if let Some(image) = target.as_deref_mut() {
                    paint(image, raster.band, start, raster.x, bits, palette.active());
                }
            }
            b' ' | b'\r' | b'\n' | b'\t' => {}
            _ => return Err(DecodeError::Invalid),
        }
    }
    raster.size()
}

#[derive(Default)]
struct Raster {
    x: u32,
    band: u32,
    width: u32,
    height: u32,
    declared_height: u32,
    writes: usize,
}

impl Raster {
    fn declare(&mut self, values: &[u32]) -> Result<(), DecodeError> {
        if self.width != 0 || self.band != 0 || !(2..=4).contains(&values.len()) {
            return Err(DecodeError::Invalid);
        }
        // Terminal pixels are square. The final band can have fewer than six rows.
        self.width = values.get(2).copied().unwrap_or_default();
        self.height = values.get(3).copied().unwrap_or_default();
        self.declared_height = self.height;
        self.check_bounds()
    }

    fn columns(&mut self, count: u32, bits: u8) -> Result<(), DecodeError> {
        if count > MAX_DIMENSION - self.x || self.band >= MAX_DIMENSION {
            return Err(DecodeError::Limit);
        }
        self.x += count;
        self.width = self.width.max(self.x);
        if self.declared_height == 0 || self.band >= self.declared_height {
            self.height = self.band + 6;
        }
        self.writes += count as usize * bits.count_ones() as usize;
        if self.writes > MAX_WRITES {
            return Err(DecodeError::Limit);
        }
        self.check_bounds()
    }

    fn check_bounds(&self) -> Result<(), DecodeError> {
        if self.width > MAX_DIMENSION
            || self.height > MAX_DIMENSION
            || self.width as usize * self.height as usize > MAX_PIXELS
        {
            return Err(DecodeError::Limit);
        }
        Ok(())
    }

    fn size(self) -> Result<(u32, u32), DecodeError> {
        if self.width == 0 || self.height == 0 {
            return Err(DecodeError::Invalid);
        }
        Ok((self.width, self.height))
    }
}

fn paint(
    image: &mut RgbaImage,
    band: u32,
    start: u32,
    end: u32,
    mut bits: u8,
    color: palette::Color,
) {
    while bits != 0 {
        let row = band + bits.trailing_zeros();
        if row >= image.height() {
            break;
        }
        let base = row * image.width();
        let pixels = image.as_chunks_mut::<4>().0;
        pixels[(base + start) as usize..(base + end) as usize].fill(color);
        bits &= bits - 1;
    }
}

fn parameters<'a>(input: &mut &[u8], fields: &'a mut [u32; 5]) -> Result<&'a [u32], DecodeError> {
    for index in 0..fields.len() {
        fields[index] = number(input)?;
        let Some(rest) = input.strip_prefix(b";") else {
            return Ok(&fields[..=index]);
        };
        *input = rest;
    }
    Err(DecodeError::Invalid)
}

fn number(input: &mut &[u8]) -> Result<u32, DecodeError> {
    let mut value = 0u32;
    while let Some((&digit @ b'0'..=b'9', rest)) = input.split_first() {
        value = value
            .checked_mul(10)
            .and_then(|n| n.checked_add(u32::from(digit - b'0')))
            .ok_or(DecodeError::Limit)?;
        *input = rest;
    }
    Ok(value)
}

#[cfg(test)]
mod tests;
