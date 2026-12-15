//! Decode an already bounded, in-memory terminal transmission on its caller's
//! worker. Source, inflated bytes, canvas and retained animation are separate limits.
use crate::NativeImageCodec;
use base64::{
    Engine as _, alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use flate2::{Decompress, FlushDecompress, Status};
use image::{ImageDecoder as _, ImageFormat, RgbaImage};
use nocterm_vt::graphics::{
    DecodeError, DecodedGraphic, Format, GraphicDecoder, GraphicFrame, MAX_DIMENSION,
    MAX_FRAME_BYTES, MAX_PIXELS, MAX_SOURCE_BYTES, Source,
};
use std::{io::Cursor, time::Duration};

mod animation;
#[cfg(test)]
mod tests;

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);
const MAX_FILE_BYTES: usize = MAX_SOURCE_BYTES / 4 * 3;

impl GraphicDecoder for NativeImageCodec {
    fn decode(&self, source: &Source) -> Result<DecodedGraphic, DecodeError> {
        if source.bytes.len() > MAX_SOURCE_BYTES {
            return Err(DecodeError::Limit);
        }
        if source.bytes.is_empty() {
            return Err(DecodeError::Invalid);
        }
        match source.format {
            Format::File => file(&unpack(source, MAX_FILE_BYTES)?),
            Format::Rgb {
                width,
                height,
                alpha,
            } => raw(source, width, height, alpha),
            Format::Sixel { transparent } if !source.zlib => {
                still(crate::sixel::decode(&source.bytes, transparent)?)
            }
            Format::Sixel { .. } => Err(DecodeError::Unsupported),
        }
    }
}

fn backend(error: impl std::error::Error + Send + Sync + 'static) -> DecodeError {
    DecodeError::Backend(Box::new(error))
}

fn unpack(source: &Source, limit: usize) -> Result<Vec<u8>, DecodeError> {
    // Reject a tiny raw canvas claiming a very large payload before Base64 allocation.
    if !source.zlib && source.bytes.len() > limit.div_ceil(3) * 4 {
        return Err(DecodeError::Limit);
    }
    let bytes = BASE64.decode(&source.bytes).map_err(backend)?;
    if !source.zlib {
        return Ok(bytes);
    }
    inflate(&bytes, limit)
}

/// Require a complete, checksummed zlib stream. A read limit alone would
/// accept a truncated stream that happened to produce the expected pixels.
fn inflate(input: &[u8], limit: usize) -> Result<Vec<u8>, DecodeError> {
    let mut decoder = Decompress::new(true);
    let mut bytes = Vec::with_capacity((limit + 1).min(64 * 1024));
    loop {
        let before = (decoder.total_in(), bytes.len());
        let status = decoder
            .decompress_vec(
                &input[before.0 as usize..],
                &mut bytes,
                FlushDecompress::None,
            )
            .map_err(backend)?;
        if bytes.len() > limit {
            return Err(DecodeError::Limit);
        }
        if status == Status::StreamEnd && decoder.total_in() == input.len() as u64 {
            return Ok(bytes);
        }
        if status == Status::StreamEnd || before == (decoder.total_in(), bytes.len()) {
            return Err(DecodeError::Invalid);
        }
        if bytes.len() == bytes.capacity() {
            bytes.reserve_exact(bytes.len().min(limit + 1 - bytes.len()));
        }
    }
}

fn pixels(width: u32, height: u32) -> Result<usize, DecodeError> {
    if width == 0 || height == 0 {
        return Err(DecodeError::Invalid);
    }
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(DecodeError::Limit);
    }
    let count = width as usize * height as usize;
    if count > MAX_PIXELS {
        return Err(DecodeError::Limit);
    }
    Ok(count)
}

fn raw(
    source: &Source,
    width: u32,
    height: u32,
    alpha: bool,
) -> Result<DecodedGraphic, DecodeError> {
    let count = pixels(width, height)?;
    let expected = count * if alpha { 4 } else { 3 };
    let bytes = unpack(source, expected)?;
    if bytes.len() != expected {
        return Err(DecodeError::Invalid);
    }
    let bgra = if alpha {
        swizzle(bytes)
    } else {
        let mut output = Vec::with_capacity(count * 4);
        for rgb in bytes.as_chunks::<3>().0 {
            output.extend_from_slice(&[rgb[2], rgb[1], rgb[0], 255]);
        }
        output
    };
    Ok(single(width, height, bgra))
}

fn file(bytes: &[u8]) -> Result<DecodedGraphic, DecodeError> {
    let format = image::guess_format(bytes).map_err(backend)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(MAX_FRAME_BYTES as u64);
    match format {
        ImageFormat::Gif => return animation::decode(bytes, limits),
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP => {}
        _ => return Err(DecodeError::Unsupported),
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(backend)?;
    let (width, height) = decoder.dimensions();
    pixels(width, height)?;
    if format == ImageFormat::WebP && bytes.get(12..16) == Some(b"VP8X") {
        check_extended_webp(bytes, (width, height))?;
    }
    let image = image::DynamicImage::from_decoder(decoder).map_err(backend)?;
    still(image.into_rgba8())
}

// In extended WebP the VP8 bitstream carries independent dimensions. The
// lossy decoder checks them against the outer header *after* allocation.
// Check the selected still (or first animation frame) before handing it off.
fn check_extended_webp(bytes: &[u8], mut expected: (u32, u32)) -> Result<(), DecodeError> {
    let mut chunks = &bytes[12..];
    let mut find_frame = bytes.get(20).ok_or(DecodeError::Invalid)? & 2 != 0;
    while let Some((header, rest)) = chunks.split_at_checked(8) {
        let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let data = rest.get(..len).ok_or(DecodeError::Invalid)?;
        if find_frame && &header[..4] == b"ANMF" {
            let (frame, inner) = data.split_at_checked(16).ok_or(DecodeError::Invalid)?;
            let dimension =
                |i: usize| u32::from_le_bytes([frame[i], frame[i + 1], frame[i + 2], 0]) + 1;
            expected = (dimension(6), dimension(9));
            pixels(expected.0, expected.1)?;
            chunks = inner;
            find_frame = false;
            continue;
        }
        if !find_frame && &header[..4] == b"VP8L" {
            // The lossless decoder checks its header before allocating.
            return Ok(());
        }
        if !find_frame && &header[..4] == b"VP8 " {
            let [_, _, _, _, _, _, x, xx, y, yy, ..] = *data else {
                return Err(DecodeError::Invalid);
            };
            let width = u32::from(u16::from_le_bytes([x, xx]) & 0x3fff);
            let height = u32::from(u16::from_le_bytes([y, yy]) & 0x3fff);
            if expected != (width, height) {
                return Err(DecodeError::Invalid);
            }
            return Ok(());
        }
        chunks = rest.get(len + len % 2..).ok_or(DecodeError::Invalid)?;
    }
    Err(DecodeError::Invalid)
}

fn swizzle(mut rgba: Vec<u8>) -> Vec<u8> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    rgba
}

fn still(image: RgbaImage) -> Result<DecodedGraphic, DecodeError> {
    let (width, height) = image.dimensions();
    let count = pixels(width, height)?;
    let bytes = image.into_raw();
    if bytes.len() != count * 4 {
        return Err(DecodeError::Invalid);
    }
    Ok(single(width, height, swizzle(bytes)))
}

fn single(width: u32, height: u32, bgra: Vec<u8>) -> DecodedGraphic {
    DecodedGraphic {
        width,
        height,
        frames: vec![GraphicFrame {
            bgra,
            delay: Duration::ZERO,
        }],
        plays: Some(1),
    }
}
