//! Bounded previews keep allocation identities separate from their encoded bytes.
use crate::ImageDeps;
use gpui_kit::{App, Image, RenderImage, SvgRenderer, Task};
use nocterm_ai::{
    images::{
        EncodedPreview, ImageCodecError, ImageInspector, MAX_PREVIEW_BYTES, PreviewImage,
        PreviewPixels,
    },
    model::content::{ImageData, ImageIdentity},
};
use std::{
    cell::Cell,
    collections::{BTreeSet, HashMap},
    hash::{DefaultHasher, Hasher as _},
    sync::{Arc, Weak},
};
pub(super) type ImageKey = usize;
const MAX_ENTRIES: usize = 32;
const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_PREVIEW_RESIDENT: usize = MAX_PREVIEW_BYTES + 640 * 640 * 8;
const MAX_LOADING: usize = 4;

pub(super) enum PreviewSource {
    Encoded(ImageData),
    Original { data: ImageData, bytes: Arc<[u8]> },
}
impl PreviewSource {
    pub(super) fn prompt(image: &nocterm_ai::images::PromptImage) -> Self {
        Self::Original {
            data: image.encoded_data().clone(),
            bytes: image.shared_bytes(),
        }
    }

    fn encoded(&self) -> &ImageData {
        match self {
            Self::Encoded(data) | Self::Original { data, .. } => data,
        }
    }
    fn retained_bytes(&self) -> usize {
        let encoded = self.encoded().retained_bytes();
        match self {
            Self::Encoded(_) => encoded,
            Self::Original { bytes, .. } => encoded.saturating_add(bytes.len()).saturating_add(
                2 * std::mem::size_of::<usize>() + std::mem::align_of::<usize>() - 1,
            ),
        }
    }
    pub(super) fn key(&self) -> ImageKey {
        self.encoded().allocation_key()
    }
    pub(super) fn decode(&self) -> Result<Arc<[u8]>, super::entries::PreviewError> {
        match self {
            Self::Original { bytes, .. } => Ok(bytes.clone()),
            Self::Encoded(data) => {
                use base64::Engine as _;
                if data.len() > nocterm_ai::images::MAX_IMAGE_BYTES.div_ceil(3) * 4 {
                    return Err(nocterm_ai::images::ImageCodecError::SourceSize.into());
                }
                Ok(base64::engine::general_purpose::STANDARD
                    .decode(data)?
                    .into())
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PreviewTicket {
    generation: u64,
    request: u64,
    key: ImageKey,
}
#[derive(Clone)]
pub(super) struct CompletedPreview {
    image: Arc<PreviewRender>,
}

pub(super) struct PreviewRender {
    key: PreviewKey,
    rendered: Arc<RenderImage>,
    resident_bytes: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PreviewKey {
    dimensions: (u32, u32),
    fingerprint: u64,
}
impl PreviewKey {
    fn new(dimensions: (u32, u32), pixels: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        hasher.write(pixels);
        Self {
            dimensions,
            fingerprint: hasher.finish(),
        }
    }
}

impl CompletedPreview {
    pub(super) fn from_preview(
        preview: PreviewImage,
        renderer: SvgRenderer,
        reusable: &[Weak<PreviewRender>],
    ) -> Result<Self, super::entries::PreviewError> {
        match preview {
            PreviewImage::Png(preview) => Self::from_encoded(preview, renderer, reusable),
            PreviewImage::Pixels(preview) => Self::from_pixels(preview, reusable),
        }
    }

    fn from_encoded(
        preview: EncodedPreview,
        renderer: SvgRenderer,
        reusable: &[Weak<PreviewRender>],
    ) -> Result<Self, super::entries::PreviewError> {
        let rendered = Image::from_bytes(gpui_kit::ImageFormat::Png, preview.bytes().to_vec())
            .to_image_data(renderer)
            .map_err(|error| super::entries::PreviewError::Render(error.into_boxed_dyn_error()))?;
        let pixels = rendered
            .as_bytes(0)
            .ok_or(ImageCodecError::InvalidEvidence)?;
        let size = rendered.size(0);
        let key = PreviewKey::new((size.width.into(), size.height.into()), pixels);
        let resident_bytes = pixels.len() * 2;
        Ok(Self::reuse(reusable, key, pixels)
            .unwrap_or_else(|| Self::new(key, resident_bytes, rendered)))
    }

    fn from_pixels(
        preview: PreviewPixels,
        reusable: &[Weak<PreviewRender>],
    ) -> Result<Self, super::entries::PreviewError> {
        let dimensions = preview.dimensions();
        let mut pixels = preview.into_rgba();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let key = PreviewKey::new(dimensions, &pixels);
        if let Some(preview) = Self::reuse(reusable, key, &pixels) {
            return Ok(preview);
        }
        let resident_bytes = pixels.capacity() + pixels.len();
        let frame = image::RgbaImage::from_raw(dimensions.0, dimensions.1, pixels)
            .ok_or(ImageCodecError::InvalidEvidence)?;
        let rendered = Arc::new(RenderImage::new([image::Frame::new(frame)]));
        Ok(Self::new(key, resident_bytes, rendered))
    }

    fn reuse(reusable: &[Weak<PreviewRender>], key: PreviewKey, pixels: &[u8]) -> Option<Self> {
        reusable
            .iter()
            .filter_map(Weak::upgrade)
            .find(|image| image.key == key && image.rendered.as_bytes(0) == Some(pixels))
            .map(|image| Self { image })
    }

    fn new(key: PreviewKey, resident_bytes: usize, rendered: Arc<RenderImage>) -> Self {
        Self {
            image: Arc::new(PreviewRender {
                key,
                rendered,
                resident_bytes,
            }),
        }
    }

    pub(super) fn rendered(&self) -> &Arc<RenderImage> {
        &self.image.rendered
    }
}
pub(super) enum PreviewState {
    Loading(PreviewWaiters),
    Ready(CompletedPreview),
    Failed,
}
#[derive(Default)]
pub(super) struct PreviewWaiters {
    rows: BTreeSet<usize>,
    footer: bool,
}
impl PreviewWaiters {
    fn add(&mut self, row: Option<usize>) {
        if let Some(row) = row {
            self.rows.insert(row);
        } else {
            self.footer = true;
        }
    }
}
#[derive(Default)]
pub(super) struct PreviewRegions {
    transcript: bool,
    footer: bool,
}
impl PreviewRegions {
    pub(super) fn transcript(&self) -> bool {
        self.transcript
    }

    pub(super) fn footer(&self) -> bool {
        self.footer
    }

    fn retry(&mut self, row: Option<usize>) {
        self.transcript |= row.is_some();
        self.footer |= row.is_none();
    }
}
struct PreviewEntry {
    ticket: PreviewTicket,
    state: PreviewState,
    _source_identity: ImageIdentity,
    last_used: Cell<u64>,
    task: Option<Task<()>>,
    charge: usize,
}
impl PreviewEntry {
    fn ready(&self) -> Option<&CompletedPreview> {
        match &self.state {
            PreviewState::Ready(preview) => Some(preview),
            PreviewState::Loading(_) | PreviewState::Failed => None,
        }
    }
}
struct PreviewCache {
    entries: HashMap<ImageKey, PreviewEntry>,
    generation: u64,
    next_request: u64,
    clock: Cell<u64>,
    redraw_on_completion: PreviewRegions,
}
pub(super) struct ImagePipeline {
    cache: PreviewCache,
    deps: ImageDeps,
}
impl ImagePipeline {
    pub(super) fn new(deps: ImageDeps) -> Self {
        Self {
            cache: PreviewCache {
                entries: HashMap::new(),
                generation: 0,
                next_request: 0,
                clock: Cell::new(0),
                redraw_on_completion: PreviewRegions::default(),
            },
            deps,
        }
    }
    pub(super) fn inspector(&self) -> Arc<dyn ImageInspector> {
        self.deps.inspector()
    }
    pub(super) fn image_deps(&self) -> ImageDeps {
        self.deps.clone()
    }
    pub(super) fn state(&self, key: &ImageKey) -> Option<&PreviewState> {
        let entry = self.cache.entries.get(key)?;
        Self::touch(&self.cache.clock, entry);
        Some(&entry.state)
    }

    fn touch(clock: &Cell<u64>, entry: &PreviewEntry) {
        let next = clock.get().saturating_add(1);
        clock.set(next);
        entry.last_used.set(next);
    }

    pub(super) fn request(
        &mut self,
        source: &PreviewSource,
        row: Option<usize>,
        cx: &mut App,
    ) -> Option<PreviewTicket> {
        let key = source.key();
        if let Some(entry) = self.cache.entries.get_mut(&key) {
            Self::touch(&self.cache.clock, entry);
            if let PreviewState::Loading(waiters) = &mut entry.state {
                waiters.add(row);
            }
            return None;
        }
        let loading = self
            .cache
            .entries
            .values()
            .filter(|entry| matches!(entry.state, PreviewState::Loading(_)))
            .count();
        if loading >= MAX_LOADING {
            self.cache.redraw_on_completion.retry(row);
            return None;
        }
        let charge = source.retained_bytes().saturating_add(MAX_PREVIEW_RESIDENT);
        if charge > MAX_BYTES {
            return None;
        }
        while !self.can_admit(charge) {
            // Wait for reservations to shrink before displacing a ready image.
            if loading > 0 {
                self.cache.redraw_on_completion.retry(row);
                return None;
            }
            let oldest = self
                .cache
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used.get())
                .map(|(key, _)| *key)
                .expect("a preview with a bounded charge fits an empty cache");
            self.evict(oldest, cx);
        }
        self.cache.next_request = self
            .cache
            .next_request
            .checked_add(1)
            .expect("preview request space");
        let ticket = PreviewTicket {
            generation: self.cache.generation,
            request: self.cache.next_request,
            key,
        };
        let last_used = self.cache.clock.get().saturating_add(1);
        self.cache.clock.set(last_used);
        let mut waiters = PreviewWaiters::default();
        waiters.add(row);
        self.cache.entries.insert(
            key,
            PreviewEntry {
                ticket,
                state: PreviewState::Loading(waiters),
                _source_identity: source.encoded().identity(),
                last_used: Cell::new(last_used),
                task: None,
                charge,
            },
        );
        Some(ticket)
    }

    fn evict(&mut self, key: ImageKey, cx: &mut App) {
        let Some(entry) = self.cache.entries.remove(&key) else {
            return;
        };
        let Some(preview) = entry.ready() else {
            return;
        };
        // A cached region can still refer to the evicted source.
        self.cache.redraw_on_completion = PreviewRegions {
            transcript: true,
            footer: true,
        };
        if !self
            .cache
            .entries
            .values()
            .filter_map(PreviewEntry::ready)
            .any(|remaining| Arc::ptr_eq(&preview.image, &remaining.image))
        {
            // The updated window returns to App before deferred effects run.
            let image = preview.rendered().clone();
            cx.defer(move |cx| cx.drop_image(image, None));
        }
    }

    fn can_admit(&self, charge: usize) -> bool {
        self.cache.entries.len() < MAX_ENTRIES
            && self
                .cache
                .entries
                .values()
                .map(|entry| entry.charge)
                .sum::<usize>()
                + charge
                <= MAX_BYTES
    }

    pub(super) fn reusable_previews(&self) -> Vec<Weak<PreviewRender>> {
        self.cache
            .entries
            .values()
            .filter_map(PreviewEntry::ready)
            .map(|preview| Arc::downgrade(&preview.image))
            .collect()
    }
    pub(super) fn install_task(&mut self, ticket: PreviewTicket, task: Task<()>) {
        if let Some(entry) = self
            .cache
            .entries
            .get_mut(&ticket.key)
            .filter(|entry| entry.ticket == ticket)
        {
            entry.task = Some(task);
        }
    }
    pub(super) fn complete(
        &mut self,
        ticket: PreviewTicket,
        image: Option<CompletedPreview>,
    ) -> Option<(BTreeSet<usize>, PreviewRegions)> {
        let entry = self
            .cache
            .entries
            .get_mut(&ticket.key)
            .filter(|entry| entry.ticket == ticket)?;
        let PreviewState::Loading(waiters) = &mut entry.state else {
            return None;
        };
        let waiters = std::mem::take(waiters);
        let (state, bytes) = image.map_or((PreviewState::Failed, 0), |image| {
            let bytes = image.image.resident_bytes;
            (PreviewState::Ready(image), bytes)
        });
        entry.charge = ImageIdentity::RETAINED_BYTES.saturating_add(bytes);
        entry.state = state;
        entry.task = None;
        let mut regions = std::mem::take(&mut self.cache.redraw_on_completion);
        regions.transcript |= !waiters.rows.is_empty();
        regions.footer |= waiters.footer;
        Some((waiters.rows, regions))
    }
    pub(super) fn clear(&mut self, cx: &mut App) {
        self.cache.redraw_on_completion = PreviewRegions::default();
        self.cache.generation = self
            .cache
            .generation
            .checked_add(1)
            .expect("preview generation space");
        let mut images = self
            .cache
            .entries
            .drain()
            .filter_map(|(_, entry)| match entry.state {
                PreviewState::Ready(image) => Some(image.rendered().clone()),
                PreviewState::Loading(_) | PreviewState::Failed => None,
            })
            .collect::<Vec<_>>();
        if !images.is_empty() {
            images.sort_unstable_by_key(|image| image.id);
            images.dedup_by_key(|image| image.id);
            cx.defer(move |cx| {
                for image in images {
                    cx.drop_image(image, None);
                }
            });
        }
    }
}
#[cfg(test)]
mod tests;
