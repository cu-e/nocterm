//! Bounded native image decoding for AI previews and terminal graphics.
//!
//! Owns: PNG/JPEG/GIF/WebP decoder limits, physical validation, thumbnail generation,
//! terminal pixel conversion, GIF composition and Sixel rasterization.
//! Does not own: workers, filesystem access, prompt admission or UI/cache lifecycle.
//! Ports provided: ImageInspector, ImageThumbnailer and GraphicDecoder. Ports used: none.
//! Settings section: none. Globals: none.
//! Invariants: preflight precedes pixel allocation. AI decode limits are 4096
//! and 64 MiB. Previews fit the requested bounds and 640 pixels per axis.
//! Terminal graphics use the VT source, canvas and aggregate frame limits.
use image::{GenericImageView as _, ImageEncoder as _};
use nocterm_ai::images::{
    self, DecodedPreviewSource, EncodedPreview, ImageCodecError, ImageFacts, ImageInspector,
    ImageThumbnailer, InspectedImage, PreviewBounds, PreviewImage, PreviewPixels,
};
use std::{
    io::{Cursor, Write},
    sync::Arc,
};

mod png_preview;
mod png_rows;
mod sixel;
mod terminal;

#[derive(Clone, Copy, Default)]
pub struct NativeImageCodec;
impl NativeImageCodec {
    fn preview(bytes: &[u8], bounds: PreviewBounds) -> Result<image::RgbaImage, ImageCodecError> {
        let facts = images::preflight(bytes)?;
        if let Some(pixels) = png_preview::try_resize(bytes, facts, bounds)? {
            return Ok(pixels);
        }
        Ok(resize(Self::decode_frame(bytes, facts)?, bounds))
    }

    fn decode_frame(
        bytes: &[u8],
        facts: ImageFacts,
    ) -> Result<image::DynamicImage, ImageCodecError> {
        let mut reader = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|source| ImageCodecError::InvalidHeader {
                source: images::ImageCodecCause::new(source),
            })?;
        let expected = match facts.format() {
            images::ImageFormat::Png => image::ImageFormat::Png,
            images::ImageFormat::Jpeg => image::ImageFormat::Jpeg,
            images::ImageFormat::Gif => image::ImageFormat::Gif,
            images::ImageFormat::WebP => image::ImageFormat::WebP,
        };
        if reader.format() != Some(expected) {
            return Err(ImageCodecError::InvalidEvidence);
        }
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(images::MAX_DECODE_DIMENSION);
        limits.max_image_height = Some(images::MAX_DECODE_DIMENSION);
        limits.max_alloc = Some(images::MAX_DECODE_BYTES);
        reader.limits(limits);
        let decoded = reader.decode().map_err(decode_error)?;
        if decoded.dimensions() != (facts.width(), facts.height()) {
            return Err(ImageCodecError::InvalidEvidence);
        }
        Ok(decoded)
    }
}

fn decode_error(source: image::ImageError) -> ImageCodecError {
    let at_limit = matches!(source, image::ImageError::Limits(_));
    let source = images::ImageCodecCause::new(source);
    if at_limit {
        ImageCodecError::AllocationLimit { source }
    } else {
        ImageCodecError::InvalidData { source }
    }
}

impl ImageInspector for NativeImageCodec {
    fn inspect(&self, bytes: Arc<[u8]>) -> Result<InspectedImage, ImageCodecError> {
        let facts = images::preflight(&bytes)?;
        if png_rows::supports_rows(&bytes, facts) {
            png_rows::validate(&bytes, facts)?;
        } else {
            Self::decode_frame(&bytes, facts)?;
        }
        InspectedImage::new(bytes, facts)
    }
    fn inspect_for_preview(
        &self,
        bytes: Arc<[u8]>,
    ) -> Result<(InspectedImage, Option<Box<dyn DecodedPreviewSource>>), ImageCodecError> {
        let facts = images::preflight(&bytes)?;
        if png_rows::minimum_frame_bytes(&bytes, facts)
            .is_some_and(|size| size > images::MAX_PREVIEW_BYTES)
        {
            let mut reader = png_rows::open(&bytes, facts)?;
            if png_rows::matches_canvas(&reader) {
                // Large PNG previews can shrink decoder rows under their own permit.
                png_rows::finish(&mut reader)?;
                return InspectedImage::new(bytes, facts).map(|original| (original, None));
            }
        }
        let decoded = Self::decode_frame(&bytes, facts)?;
        let original = InspectedImage::new(bytes, facts)?;
        Ok((original, Some(Box::new(DecodedImage(decoded)))))
    }
}
struct DecodedImage(image::DynamicImage);
impl DecodedPreviewSource for DecodedImage {
    fn thumbnail(
        self: Box<Self>,
        bounds: PreviewBounds,
    ) -> Result<EncodedPreview, ImageCodecError> {
        encode_preview(resize(self.0, bounds), bounds)
    }

    fn render_preview(
        self: Box<Self>,
        bounds: PreviewBounds,
    ) -> Result<PreviewImage, ImageCodecError> {
        pixel_preview(resize(self.0, bounds), bounds)
    }
}
impl ImageThumbnailer for NativeImageCodec {
    fn thumbnail(
        &self,
        bytes: Arc<[u8]>,
        bounds: PreviewBounds,
    ) -> Result<EncodedPreview, ImageCodecError> {
        encode_preview(Self::preview(&bytes, bounds)?, bounds)
    }

    fn render_preview(
        &self,
        bytes: Arc<[u8]>,
        bounds: PreviewBounds,
    ) -> Result<PreviewImage, ImageCodecError> {
        pixel_preview(Self::preview(&bytes, bounds)?, bounds)
    }
}

fn resize(image: image::DynamicImage, bounds: PreviewBounds) -> image::RgbaImage {
    image
        .thumbnail(bounds.width(), bounds.height())
        .into_rgba8()
}

fn pixel_preview(
    pixels: image::RgbaImage,
    bounds: PreviewBounds,
) -> Result<PreviewImage, ImageCodecError> {
    PreviewPixels::new(pixels.width(), pixels.height(), pixels.into_raw(), bounds)
        .map(PreviewImage::Pixels)
}

fn encode_preview(
    thumbnail: image::RgbaImage,
    bounds: PreviewBounds,
) -> Result<EncodedPreview, ImageCodecError> {
    let mut sink = PreviewSink::default();
    let result = image::codecs::png::PngEncoder::new(&mut sink).write_image(
        thumbnail.as_raw(),
        thumbnail.width(),
        thumbnail.height(),
        image::ExtendedColorType::Rgba8,
    );
    if sink.exceeded {
        return Err(ImageCodecError::PreviewOutputLimit);
    }
    result.map_err(|source| ImageCodecError::Encode {
        source: images::ImageCodecCause::new(source),
    })?;
    EncodedPreview::new(sink.bytes.into(), bounds)
}
#[derive(Default)]
struct PreviewSink {
    bytes: Vec<u8>,
    exceeded: bool,
}
impl Write for PreviewSink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > images::MAX_PREVIEW_BYTES.saturating_sub(self.bytes.len()) {
            self.exceeded = true;
            return Err(std::io::Error::new(
                std::io::ErrorKind::FileTooLarge,
                "PNG preview output limit",
            ));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
#[cfg(test)]
mod tests;
