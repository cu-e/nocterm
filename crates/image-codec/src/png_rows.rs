//! Bounded decoding of ordinary RGB/RGBA PNGs into reusable row storage.

use nocterm_ai::images::{ImageCodecError, ImageFacts, ImageFormat, MAX_DECODE_BYTES};
use std::io::Cursor;

pub(super) fn supports_rows(bytes: &[u8], facts: ImageFacts) -> bool {
    // IHDR fields: bit depth, color type, compression, filter and interlace.
    facts.format() == ImageFormat::Png && matches!(bytes.get(24..29), Some([8, 2 | 6, 0, 0, 0]))
}

pub(super) fn minimum_frame_bytes(bytes: &[u8], facts: ImageFacts) -> Option<usize> {
    supports_rows(bytes, facts).then(|| {
        let channels = if bytes[25] == 6 { 4 } else { 3 };
        facts.width() as usize * facts.height() as usize * channels
    })
}

pub(super) fn matches_canvas(reader: &png::Reader<Cursor<&[u8]>>) -> bool {
    let info = reader.info();
    info.frame_control
        .is_none_or(|frame| (frame.width, frame.height) == info.size())
}

pub(super) fn validate(bytes: &[u8], facts: ImageFacts) -> Result<(), ImageCodecError> {
    finish(&mut open(bytes, facts)?)
}

pub(super) fn open(
    bytes: &[u8],
    facts: ImageFacts,
) -> Result<png::Reader<Cursor<&[u8]>>, ImageCodecError> {
    let bytes_limit = MAX_DECODE_BYTES as usize;
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: bytes_limit });
    // Match the native image PNG decoder's chunk checks and output transform.
    decoder.set_ignore_text_chunk(false);
    let header = decoder.read_header_info().map_err(png_error)?;
    if (header.width, header.height) != (facts.width(), facts.height()) {
        return Err(ImageCodecError::InvalidEvidence);
    }
    decoder.set_transformations(png::Transformations::EXPAND);
    let reader = decoder.read_info().map_err(png_error)?;
    if !reader
        .output_buffer_size()
        .is_some_and(|size| size <= bytes_limit)
    {
        return Err(png_error(png::DecodingError::LimitsExceeded));
    }
    Ok(reader)
}

pub(super) fn finish(reader: &mut png::Reader<Cursor<&[u8]>>) -> Result<(), ImageCodecError> {
    // Read through the end of the first frame's data, including its final checksum.
    while reader.next_row().map_err(png_error)?.is_some() {}
    Ok(())
}

pub(super) fn png_error(error: png::DecodingError) -> ImageCodecError {
    use image::error::{
        DecodingError, LimitError, LimitErrorKind, ParameterError, ParameterErrorKind,
    };

    let source = match error {
        png::DecodingError::IoError(error) => image::ImageError::IoError(error),
        png::DecodingError::Format(_) => {
            image::ImageError::Decoding(DecodingError::new(image::ImageFormat::Png.into(), error))
        }
        png::DecodingError::Parameter(_) => image::ImageError::Parameter(
            ParameterError::from_kind(ParameterErrorKind::Generic(error.to_string())),
        ),
        png::DecodingError::LimitsExceeded => {
            image::ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory))
        }
    };
    super::decode_error(source)
}
