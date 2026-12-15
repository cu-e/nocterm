//! Input-token identities are scoped to one editable document. The chat owns the live
//! pictures in document order. Only pictures removed by an edit stay here for undo.
use crate::thread::AgentThread;
use gpui_kit::{
    App, Entity, EntityInputHandler as _, SharedString, Window,
    component::input::{InlineToken, InlineTokenError, InputContent, TextareaState},
};
use nocterm_ai::images::{
    INLINE_IMAGE, ImageCollectionBudget, ImageCollectionError, MAX_IMAGES, MAX_TOTAL_IMAGE_BYTES,
    PromptImage, inline_images, validate_collection,
};
use std::ops::Range;

pub(in crate::panel) fn is_image(token: &InlineToken) -> bool {
    token.text().as_ref() == "\u{fffc}"
}

#[derive(Default)]
pub(super) struct ImageTokens {
    next: u64,
    live: Vec<SharedString>,
    removed: Vec<(SharedString, PromptImage)>,
}

#[derive(Debug, thiserror::Error)]
pub(in crate::panel) enum ImageEditError {
    #[error(transparent)]
    Token(#[from] InlineTokenError),
    #[error(transparent)]
    Limit(#[from] ImageCollectionError),
    #[error("This picture is no longer available. Remove the chip and attach it again.")]
    Unavailable,
}

/// The decoder can finish after the next keystroke. Keep the
/// insertion point before that typing. Never overwrite subsequently edited text.
pub(in crate::panel) struct Anchor {
    text: SharedString,
    selection: Range<usize>,
}
impl Anchor {
    pub(super) fn capture(input: &TextareaState) -> Self {
        Self {
            text: input.value(),
            selection: input.selected_range(),
        }
    }

    fn resolve(self, input: &TextareaState) -> (Range<usize>, Option<Range<usize>>) {
        let selection = input.selected_range();
        let text = input.value();
        if self.text == text && self.selection == selection {
            return (selection, None);
        }
        let start = self.selection.start;
        if text.starts_with(&self.text[..start]) {
            (start..start, Some(selection))
        } else {
            (selection.end..selection.end, None)
        }
    }
}

impl ImageTokens {
    pub(super) fn ids(&self) -> &[SharedString] {
        &self.live
    }

    fn token(&mut self) -> InlineToken {
        self.next += 1;
        InlineToken::new(format!("picture-{}", self.next), "\u{fffc}").with_label("Image")
    }

    /// The text draft survives an application restart, its unsent image bytes do not.
    /// Queued images and drafts still in this process have their original bytes.
    pub(super) fn restore(&mut self, mut text: String, images: usize) -> InputContent {
        *self = Self::default();
        let images = images.min(MAX_IMAGES);
        if !inline_images(&text, images) {
            text.retain(|c| c != INLINE_IMAGE);
            text.extend(std::iter::repeat_n(INLINE_IMAGE, images));
        }
        let text = SharedString::from(text);
        // A combining mark in a loaded document can join the object to a neighboring
        // grapheme. Try once with spaces around each object in that case.
        self.annotate(&text).unwrap_or_else(|_| {
            let spaced = SharedString::from(text.replace(INLINE_IMAGE, " \u{fffc} "));
            self.annotate(&spaced)
                .expect("isolated picture markers are graphemes")
        })
    }

    fn annotate(&mut self, text: &SharedString) -> Result<InputContent, InlineTokenError> {
        self.live.clear();
        let mut content = InputContent::new(text.clone());
        for (start, _) in text.match_indices(INLINE_IMAGE) {
            let token = self.token();
            self.live.push(token.id().clone());
            content = content.with_token(start..start + INLINE_IMAGE.len_utf8(), token)?;
        }
        Ok(content)
    }

    /// A marker copied as ordinary text does not refer to an image. Give it a
    /// visible replacement of the same UTF-8 length so real tokens retain position.
    pub(super) fn draft_text(input: &TextareaState) -> String {
        let mut text = input.text().to_string();
        let mut spans = input
            .tokens()
            .iter()
            .filter(|span| is_image(span.token()))
            .peekable();
        let mut start = 0;
        while let Some(index) = text[start..].find(INLINE_IMAGE) {
            let offset = index + start;
            start = offset + INLINE_IMAGE.len_utf8();
            if spans.next_if(|span| span.range().start == offset).is_none() {
                text.replace_range(offset..start, "\u{fffd}");
            }
        }
        text
    }

    pub(super) fn insert(
        &mut self,
        input: &Entity<TextareaState>,
        thread: &Entity<AgentThread>,
        anchor: Anchor,
        images: Vec<PromptImage>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), ImageEditError> {
        // The user may have undone a deletion while inspection ran. Recheck
        // admission against the live originals before touching the document.
        self.sync(input, thread, cx)?;
        let mut budget = ImageCollectionBudget::remaining(thread.read(cx).composer().images())?;
        for image in &images {
            budget.admit(image.bytes().len())?;
        }
        let (mut range, previous) = anchor.resolve(input.read(cx));
        let offset = range.start;
        let mut additions = Vec::with_capacity(images.len());
        input.update(cx, |input, cx| {
            for image in images {
                let token = self.token();
                let id = token.id().clone();
                input.replace_range_with_token(range.clone(), token, window, cx)?;
                additions.push((id, image));
                let next = range.start + INLINE_IMAGE.len_utf8();
                range = next..next;
            }
            if let Some(previous) = previous {
                let shift = |i| {
                    if i >= offset {
                        i + range.start - offset
                    } else {
                        i
                    }
                };
                input.set_selected_range(shift(previous.start)..shift(previous.end), cx);
            }
            Ok::<_, InlineTokenError>(())
        })?;
        self.removed.extend(additions);
        self.sync(input, thread, cx)
    }

    /// Reconcile only edits which changed the sequence of image identities. Native
    /// undo may reinsert an old token. Never resolve a missing one by index.
    pub(super) fn sync(
        &mut self,
        input: &Entity<TextareaState>,
        thread: &Entity<AgentThread>,
        cx: &mut App,
    ) -> Result<(), ImageEditError> {
        let images = thread.read(cx).composer().images();
        let ids = input
            .read(cx)
            .tokens()
            .iter()
            .filter(|span| is_image(span.token()))
            .map(|span| span.token().id());
        if ids.clone().eq(self.live.iter()) {
            return Ok(());
        }
        let ids: Vec<_> = ids.cloned().collect();
        let mut next = Vec::with_capacity(ids.len());
        for id in &ids {
            let current = self
                .live
                .iter()
                .position(|key| key == id)
                .and_then(|index| images.get(index));
            let restored = || {
                self.removed
                    .iter()
                    .find(|(key, _)| key == id)
                    .map(|(_, image)| image)
            };
            next.push(
                current
                    .or_else(restored)
                    .ok_or(ImageEditError::Unavailable)?
                    .clone(),
            );
        }
        validate_collection(&next)?;
        self.removed.retain(|(key, _)| !ids.contains(key));
        for (key, image) in self.live.iter().zip(images) {
            if !ids.contains(key) {
                self.removed.push((key.clone(), image.clone()));
            }
        }
        // Keep at most one prompt budget of deleted originals, scoped to the current
        // input's undo history. Drop oldest deletions first.
        let mut bytes = 0;
        let keep = self
            .removed
            .iter()
            .rev()
            .take(MAX_IMAGES)
            .take_while(|(_, image)| {
                bytes += image.bytes().len();
                bytes <= MAX_TOTAL_IMAGE_BYTES
            })
            .count();
        self.removed.drain(..self.removed.len() - keep);
        thread.update(cx, |thread, cx| thread.accept_composer_images(next, cx))?;
        self.live = ids;
        Ok(())
    }

    pub(super) fn remove(
        &self,
        id: &SharedString,
        input: &Entity<TextareaState>,
        window: &mut Window,
        cx: &mut App,
    ) {
        input.update(cx, |input, cx| {
            let Some(token) = input
                .tokens()
                .iter()
                .find(|span| span.token().id() == id && is_image(span.token()))
            else {
                return;
            };
            let start = input.value()[..token.range().start].encode_utf16().count();
            input.replace_text_in_range(Some(start..start + 1), "", window, cx);
        });
    }
}
