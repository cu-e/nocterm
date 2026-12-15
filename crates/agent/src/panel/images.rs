//! Image preparation runs outside the UI and belongs to one composer revision.
use super::image_pipeline::PreviewSource;
use nocterm_ai::images::{
    DecodedPreviewSource, ImageCollectionBudget, ImageCollectionError, ImageInspector, PromptImage,
    PromptImageError,
};
use std::{io::Read as _, path::PathBuf};

pub(super) struct PreparedImages {
    images: Vec<PromptImage>,
    preview: Option<PreparedPreview>,
}

type PreparedPreview = (PreviewSource, Box<dyn DecodedPreviewSource>);

impl PreparedImages {
    pub(super) fn single(
        bytes: Vec<u8>,
        inspector: &dyn ImageInspector,
    ) -> Result<Self, ImageAttachError> {
        let (image, preview) = inspect_for_preview(bytes, inspector)?;
        Ok(Self {
            images: vec![image],
            preview,
        })
    }

    pub(super) fn into_parts(self) -> (Vec<PromptImage>, Option<PreparedPreview>) {
        (self.images, self.preview)
    }
}

impl From<Vec<PromptImage>> for PreparedImages {
    fn from(images: Vec<PromptImage>) -> Self {
        Self {
            images,
            preview: None,
        }
    }
}

/// Why attaching images to the composer failed.
#[derive(Debug, thiserror::Error)]
pub(super) enum ImageAttachError {
    #[error(transparent)]
    Edit(#[from] super::composer_view::ImageEditError),
    #[error(transparent)]
    Read(#[from] std::io::Error),
    #[error(transparent)]
    Decode(#[from] base64::DecodeError),
    #[error(transparent)]
    Invalid(#[from] PromptImageError),
    #[error(transparent)]
    Collection(#[from] ImageCollectionError),
    #[error("Image processing is busy. Try again when the current images are ready.")]
    Busy,
}

pub(super) fn admit_paste(
    bytes: Vec<u8>,
    images: &[PromptImage],
) -> Result<Vec<u8>, ImageAttachError> {
    ImageCollectionBudget::remaining(images)?.admit(bytes.len())?;
    nocterm_ai::images::check_source_size(bytes.len()).map_err(PromptImageError::from)?;
    Ok(bytes)
}

pub(super) fn admit_paths(
    paths: Vec<PathBuf>,
    images: &[PromptImage],
) -> Result<(Vec<PathBuf>, ImageCollectionBudget), ImageCollectionError> {
    let budget = ImageCollectionBudget::remaining(images)?;
    budget.check_count(paths.len())?;
    Ok((paths, budget))
}

pub(super) fn read_images(
    paths: Vec<PathBuf>,
    inspector: &dyn ImageInspector,
    mut budget: ImageCollectionBudget,
) -> Result<PreparedImages, ImageAttachError> {
    budget.check_count(paths.len())?;
    let Some((last, preceding)) = paths.split_last() else {
        return Ok(Vec::new().into());
    };
    let mut read = |path: &PathBuf| read_image(std::fs::File::open(path)?, &mut budget);
    if preceding.is_empty() {
        return PreparedImages::single(read(last)?, inspector);
    }
    let mut images = Vec::with_capacity(paths.len());
    for path in preceding {
        images.push(PromptImage::validate(read(path)?, inspector)?);
    }
    let (image, preview) = inspect_for_preview(read(last)?, inspector)?;
    images.push(image);
    Ok(PreparedImages { images, preview })
}

fn inspect_for_preview(
    bytes: Vec<u8>,
    inspector: &dyn ImageInspector,
) -> Result<(PromptImage, Option<PreparedPreview>), ImageAttachError> {
    let (image, preview) = PromptImage::validate_for_preview(bytes, inspector)?;
    let preview = preview.map(|preview| (PreviewSource::prompt(&image), preview));
    Ok((image, preview))
}

fn read_image(
    source: impl std::io::Read,
    budget: &mut ImageCollectionBudget,
) -> Result<Vec<u8>, ImageAttachError> {
    let mut bytes = Vec::new();
    // Keep one byte of evidence for the existing collection and image-size checks.
    source
        .take((budget.max_source_bytes() + 1) as u64)
        .read_to_end(&mut bytes)?;
    budget.admit(bytes.len())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nocterm_ai::images::{MAX_IMAGE_BYTES, MAX_TOTAL_IMAGE_BYTES};
    use nocterm_ai::testing::ScriptedImageCodec;
    use std::io::Cursor;

    #[test]
    fn collection_rejection_reads_only_one_byte_past_remaining_capacity() {
        let remaining = 4096;
        let mut budget = ImageCollectionBudget::remaining(&[]).unwrap();
        budget.admit(MAX_TOTAL_IMAGE_BYTES - remaining).unwrap();
        let mut source = Cursor::new(vec![19; remaining + 2]);
        assert!(matches!(
            read_image(&mut source, &mut budget),
            Err(ImageAttachError::Collection(ImageCollectionError))
        ));
        assert_eq!(source.position(), (remaining + 1) as u64);

        let original = vec![19; remaining];
        assert_eq!(
            read_image(original.as_slice(), &mut budget).unwrap(),
            original
        );
    }

    #[test]
    fn per_image_rejection_retains_its_error_when_the_collection_has_room() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("oversized.png");
        std::fs::File::create(&path)
            .unwrap()
            .set_len((MAX_IMAGE_BYTES + 2) as u64)
            .unwrap();
        let codec = ScriptedImageCodec::default();
        let budget = ImageCollectionBudget::remaining(&[]).unwrap();
        assert!(matches!(
            read_images(vec![path.clone()], &codec, budget),
            Err(ImageAttachError::Invalid(PromptImageError::TooLarge))
        ));

        let mut budget = budget;
        budget
            .admit(MAX_TOTAL_IMAGE_BYTES - MAX_IMAGE_BYTES)
            .unwrap();
        assert!(matches!(
            read_images(vec![path], &codec, budget),
            Err(ImageAttachError::Collection(ImageCollectionError))
        ));
        assert!(codec.requests().is_empty());
    }
    #[test]
    fn excessive_selection_is_refused_before_opening_any_path() {
        let codec = ScriptedImageCodec::default();
        let budget = ImageCollectionBudget::remaining(&[]).unwrap();
        let paths = vec![PathBuf::from("missing-image.png"); nocterm_ai::images::MAX_IMAGES + 1];
        assert!(matches!(
            read_images(paths, &codec, budget),
            Err(ImageAttachError::Collection(_))
        ));
        assert!(codec.requests().is_empty());
    }
    #[test]
    fn aggregate_bytes_are_refused_before_the_next_decode() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("image.png");
        std::fs::write(&path, b"uninspected bytes").unwrap();
        let codec = ScriptedImageCodec::default();
        let mut budget = ImageCollectionBudget::remaining(&[]).unwrap();
        budget
            .admit(nocterm_ai::images::MAX_TOTAL_IMAGE_BYTES)
            .unwrap();
        assert!(matches!(
            read_images(vec![path], &codec, budget),
            Err(ImageAttachError::Collection(_))
        ));
        assert!(codec.requests().is_empty());
    }
}
