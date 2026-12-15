//! Pure prompt admission and injected image inspection/preview contracts.
use crate::model::content::{Content, Image};
mod codec;
mod inline;
pub use inline::{INLINE_IMAGE, inline_images, inline_mime, is_picture, prompt_content};
mod header;
use base64::{Engine, engine::general_purpose::STANDARD};
pub use codec::*;
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_IMAGES: usize = 8;
pub const MAX_TOTAL_IMAGE_BYTES: usize = 20 * 1024 * 1024;
pub const MAX_IMAGE_PIXELS: u64 = 16_777_216;
/// Why a candidate prompt image was rejected.
#[derive(Debug, Clone, thiserror::Error)]
pub enum PromptImageError {
    #[error("Images must be at most 5 MiB")]
    TooLarge,
    #[error("Invalid or unsupported image")]
    Unsupported,
    #[error("Image dimensions exceed 16 million pixels")]
    Dimensions,
    #[error("Invalid image header")]
    Header(#[source] ImageCodecError),
    #[error("Invalid image data or decoding limit exceeded")]
    Decode(#[source] ImageCodecError),
    #[error(transparent)]
    Encoding(#[from] crate::history::HistoryCodecError),
}
/// A prompt image collection above the count or total-size limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("At most 8 images and 20 MiB total")]
pub struct ImageCollectionError;
/// Remaining admission for one image operation, captured before native reads/decodes.
#[derive(Clone, Copy, Debug, Default)]
pub struct ImageCollectionBudget {
    count: usize,
    bytes: usize,
}
impl ImageCollectionBudget {
    pub fn remaining(images: &[PromptImage]) -> Result<Self, ImageCollectionError> {
        validate_collection(images)?;
        Ok(Self {
            count: images.len(),
            bytes: images.iter().map(|image| image.bytes().len()).sum(),
        })
    }
    pub fn check_count(self, incoming: usize) -> Result<(), ImageCollectionError> {
        if incoming > MAX_IMAGES.saturating_sub(self.count) {
            Err(ImageCollectionError)
        } else {
            Ok(())
        }
    }
    /// Largest source that can fit both the individual and remaining collection limits.
    pub fn max_source_bytes(self) -> usize {
        MAX_IMAGE_BYTES.min(self.remaining_bytes())
    }

    /// Refuses before decoding or encoding the incoming image.
    pub fn admit(&mut self, bytes: usize) -> Result<(), ImageCollectionError> {
        self.check_count(1)?;
        if bytes > self.remaining_bytes() {
            return Err(ImageCollectionError);
        }
        self.count += 1;
        self.bytes += bytes;
        Ok(())
    }

    fn remaining_bytes(self) -> usize {
        MAX_TOTAL_IMAGE_BYTES - self.bytes
    }
}
#[derive(Clone, Debug)]
pub struct PromptImage {
    mime_type: String,
    data: std::sync::Arc<[u8]>,
    width: u32,
    height: u32,
    content: std::sync::Arc<Content>,
    encoded_len: usize,
}
impl PromptImage {
    pub fn validate(
        data: Vec<u8>,
        inspector: &dyn ImageInspector,
    ) -> Result<Self, PromptImageError> {
        Self::validate_using(data, |bytes| {
            inspector.inspect(bytes).map(|image| (image, ()))
        })
        .map(|(image, ())| image)
    }
    pub fn validate_for_preview(
        data: Vec<u8>,
        inspector: &dyn ImageInspector,
    ) -> Result<(Self, Option<Box<dyn DecodedPreviewSource>>), PromptImageError> {
        Self::validate_using(data, |bytes| inspector.inspect_for_preview(bytes))
    }
    fn validate_using<T>(
        data: Vec<u8>,
        inspect: impl FnOnce(std::sync::Arc<[u8]>) -> Result<(InspectedImage, T), ImageCodecError>,
    ) -> Result<(Self, T), PromptImageError> {
        let facts = preflight(&data).map_err(PromptImageError::from)?;
        let data: std::sync::Arc<[u8]> = data.into();
        let (inspected, extra) = inspect(data.clone()).map_err(PromptImageError::from)?;
        if !std::sync::Arc::ptr_eq(&data, inspected.bytes()) || inspected.facts() != facts {
            return Err(PromptImageError::Decode(ImageCodecError::InvalidEvidence));
        }
        let mime = facts.format().mime();
        let content = Content::Image(Image::new(STANDARD.encode(&data), mime));
        let encoded_len = crate::history::content_size(&content)?;
        let image = Self {
            mime_type: mime.into(),
            data,
            width: facts.width(),
            height: facts.height(),
            content: std::sync::Arc::new(content),
            encoded_len,
        };
        Ok((image, extra))
    }
    pub fn content(&self) -> Content {
        (*self.content).clone()
    }
    /// Encoded data shared by the prompt and its transcript projection.
    pub fn encoded_data(&self) -> &crate::model::content::ImageData {
        let Content::Image(image) = self.content.as_ref() else {
            unreachable!("prompt image content invariant");
        };
        &image.data
    }
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }
    /// Shared immutable source for background decoding.
    pub fn shared_bytes(&self) -> std::sync::Arc<[u8]> {
        self.data.clone()
    }
    pub fn mime_type(&self) -> &str {
        &self.mime_type
    }
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    pub fn encoded_len(&self) -> usize {
        self.encoded_len
    }
}
pub fn validate_collection(images: &[PromptImage]) -> Result<(), ImageCollectionError> {
    if images.len() > MAX_IMAGES
        || images.iter().map(|v| v.data.len()).sum::<usize>() > MAX_TOTAL_IMAGE_BYTES
    {
        Err(ImageCollectionError)
    } else {
        Ok(())
    }
}
impl From<ImageCodecError> for PromptImageError {
    fn from(error: ImageCodecError) -> Self {
        match error {
            ImageCodecError::SourceSize => Self::TooLarge,
            ImageCodecError::UnsupportedFormat => Self::Unsupported,
            ImageCodecError::PixelLimit => Self::Dimensions,
            ImageCodecError::InvalidHeader { .. } => Self::Header(error),
            _ => Self::Decode(error),
        }
    }
}
#[cfg(test)]
mod tests;
