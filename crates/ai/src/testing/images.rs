//! Byte-keyed supplied image evidence; never decodes or infers successful evidence.
use crate::images::{
    DecodedPreviewSource, EncodedPreview, ImageCodecError, ImageFacts, ImageInspector,
    ImageThumbnailer, InspectedImage, PreviewBounds,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};
#[derive(Clone, Debug)]
pub enum ImageRequest {
    Inspect(Arc<[u8]>),
    Thumbnail(Arc<[u8]>, PreviewBounds),
}
#[derive(Default)]
struct Script {
    inspections: HashMap<Vec<u8>, Result<ImageFacts, ImageCodecError>>,
    previews: HashMap<Vec<u8>, Result<EncodedPreview, ImageCodecError>>,
    requests: Vec<ImageRequest>,
    replaced: HashSet<Vec<u8>>,
    reuse_inspected_decode: bool,
}
#[derive(Clone, Default)]
pub struct ScriptedImageCodec {
    script: Arc<Mutex<Script>>,
}
impl ScriptedImageCodec {
    pub fn inspection(&self, bytes: &[u8], result: Result<ImageFacts, ImageCodecError>) {
        self.script
            .lock()
            .expect("image script")
            .inspections
            .insert(bytes.to_vec(), result);
    }
    pub fn preview(&self, bytes: &[u8], result: Result<EncodedPreview, ImageCodecError>) {
        self.script
            .lock()
            .expect("image script")
            .previews
            .insert(bytes.to_vec(), result);
    }
    pub fn replace_source(&self, bytes: &[u8]) {
        self.script
            .lock()
            .expect("image script")
            .replaced
            .insert(bytes.to_vec());
    }
    pub fn requests(&self) -> Vec<ImageRequest> {
        self.script.lock().expect("image script").requests.clone()
    }
    pub fn reuse_inspected_decode(&self) {
        self.script
            .lock()
            .expect("image script")
            .reuse_inspected_decode = true;
    }
}
impl ImageInspector for ScriptedImageCodec {
    fn inspect(&self, bytes: Arc<[u8]>) -> Result<InspectedImage, ImageCodecError> {
        let (result, replaced) = {
            let mut script = self.script.lock().expect("image script");
            script.requests.push(ImageRequest::Inspect(bytes.clone()));
            (
                script
                    .inspections
                    .get(bytes.as_ref())
                    .cloned()
                    .unwrap_or(Err(ImageCodecError::InvalidEvidence)),
                script.replaced.contains(bytes.as_ref()),
            )
        };
        let bytes = if replaced {
            Arc::from(bytes.as_ref())
        } else {
            bytes
        };
        InspectedImage::new(bytes, result?)
    }

    fn inspect_for_preview(
        &self,
        bytes: Arc<[u8]>,
    ) -> Result<(InspectedImage, Option<Box<dyn DecodedPreviewSource>>), ImageCodecError> {
        let image = self.inspect(bytes)?;
        let script = self.script.lock().expect("image script");
        let decoded = script
            .reuse_inspected_decode
            .then(|| script.previews.get(image.bytes().as_ref()))
            .flatten()
            .map(|result| {
                Box::new(SuppliedPreview(result.clone())) as Box<dyn DecodedPreviewSource>
            });
        Ok((image, decoded))
    }
}

struct SuppliedPreview(Result<EncodedPreview, ImageCodecError>);
impl DecodedPreviewSource for SuppliedPreview {
    fn thumbnail(self: Box<Self>, _: PreviewBounds) -> Result<EncodedPreview, ImageCodecError> {
        self.0
    }
}
impl ImageThumbnailer for ScriptedImageCodec {
    fn thumbnail(
        &self,
        bytes: Arc<[u8]>,
        bounds: PreviewBounds,
    ) -> Result<EncodedPreview, ImageCodecError> {
        let mut script = self.script.lock().expect("image script");
        script
            .requests
            .push(ImageRequest::Thumbnail(bytes.clone(), bounds));
        script
            .previews
            .get(bytes.as_ref())
            .cloned()
            .unwrap_or(Err(ImageCodecError::InvalidEvidence))
    }
}
/// Pure supplied header fixture. This is not physically decoded image evidence.
pub fn png_header_fixture(width: u32, height: u32, length: usize) -> Vec<u8> {
    let mut bytes = vec![0; length.max(33)];
    bytes[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    bytes[12..16].copy_from_slice(b"IHDR");
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    bytes
}
