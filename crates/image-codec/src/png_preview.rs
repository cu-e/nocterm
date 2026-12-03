//! Shrink PNG rows directly into bounded RGBA display pixels.

use super::png_rows;
use image::RgbaImage;
use nocterm_ai::images::{ImageCodecError, ImageFacts, PreviewBounds};
use std::{io::Cursor, ops::Range};

pub(super) fn try_resize(
    bytes: &[u8],
    facts: ImageFacts,
    bounds: PreviewBounds,
) -> Result<Option<RgbaImage>, ImageCodecError> {
    if !png_rows::supports_rows(bytes, facts)
        || (facts.width() <= bounds.width() && facts.height() <= bounds.height())
    {
        return Ok(None);
    }

    let mut reader = png_rows::open(bytes, facts)?;
    if !png_rows::matches_canvas(&reader) {
        return Ok(None);
    }

    let size = fitted_size(facts, bounds);
    let pixels = match reader.output_color_type() {
        (png::ColorType::Rgb, png::BitDepth::Eight) => shrink::<3>(&mut reader, facts, size)?,
        (png::ColorType::Rgba, png::BitDepth::Eight) => shrink::<4>(&mut reader, facts, size)?,
        _ => return Ok(None),
    };
    RgbaImage::from_raw(size.0, size.1, pixels)
        .map(Some)
        .ok_or(ImageCodecError::InvalidEvidence)
}

fn fitted_size(facts: ImageFacts, bounds: PreviewBounds) -> (u32, u32) {
    // Match image::DynamicImage::thumbnail's aspect fit and rounding.
    let width = f64::from(facts.width());
    let height = f64::from(facts.height());
    let scale = (f64::from(bounds.width()) / width).min(f64::from(bounds.height()) / height);
    (
        ((width * scale).round() as u32).max(1),
        ((height * scale).round() as u32).max(1),
    )
}

fn windows(source: u32, destination: u32) -> impl Iterator<Item = Range<usize>> {
    // Match image::imageops::thumbnail's downscaling window edges.
    let ratio = source as f32 / destination as f32;
    (0..destination).map(move |index| {
        let edge = index as f32 * ratio;
        let start = (edge.ceil() as u32).min(source - 1);
        let end = ((edge + ratio).ceil() as u32).min(source);
        start as usize..end as usize
    })
}

fn shrink<const CHANNELS: usize>(
    reader: &mut png::Reader<Cursor<&[u8]>>,
    facts: ImageFacts,
    (width, height): (u32, u32),
) -> Result<Vec<u8>, ImageCodecError> {
    let columns = windows(facts.width(), width).collect::<Vec<_>>();
    let mut previous = vec![[0u32; CHANNELS]; columns.len()];
    let mut totals = vec![[0u32; CHANNELS]; columns.len()];
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    let mut read = 0;
    for band in windows(facts.height(), height) {
        if band.start < read {
            // Rounded adjacent boundaries can overlap by one row.
            totals.copy_from_slice(&previous);
        } else {
            totals.fill([0; CHANNELS]);
        }
        while read < band.end {
            let row = reader
                .next_row()
                .map_err(png_rows::png_error)?
                .ok_or(ImageCodecError::InvalidEvidence)?;
            if row.data().len() != facts.width() as usize * CHANNELS {
                return Err(ImageCodecError::InvalidEvidence);
            }
            if read >= band.start {
                accumulate(
                    row.data().as_chunks::<CHANNELS>().0,
                    &columns,
                    &mut previous,
                    &mut totals,
                );
            }
            read += 1;
        }
        for (columns, sum) in columns.iter().zip(&totals) {
            // The input pixel limit keeps even a single full-size sum in u32.
            let area = (columns.len() * band.len()) as u32;
            let mut pixel = [255; 4];
            for (dst, value) in pixel.iter_mut().zip(sum) {
                *dst = ((value + area / 2) / area) as u8;
            }
            pixels.extend_from_slice(&pixel);
        }
    }
    png_rows::finish(reader)?;
    Ok(pixels)
}

fn accumulate<const CHANNELS: usize>(
    row: &[[u8; CHANNELS]],
    columns: &[Range<usize>],
    previous: &mut [[u32; CHANNELS]],
    totals: &mut [[u32; CHANNELS]],
) {
    for ((columns, last), total) in columns.iter().zip(previous).zip(totals) {
        let mut sum = [0; CHANNELS];
        for pixel in &row[columns.clone()] {
            for (channel, sample) in sum.iter_mut().zip(pixel) {
                *channel += u32::from(*sample);
            }
        }
        *last = sum;
        for (channel, value) in total.iter_mut().zip(sum) {
            *channel += value;
        }
    }
}
