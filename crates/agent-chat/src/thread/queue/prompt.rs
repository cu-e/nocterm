//! Immutable queued prompt and its accounted snapshot; clones share the encoded payload.
use super::Attachment;
use nocterm_ai::history::SavedPrompt;
use std::sync::Arc;

#[derive(Clone)]
pub struct QueuedPrompt {
    saved: Arc<SavedPrompt>,
    attachments: Vec<Attachment>,
    encoded_len: usize,
    memory_len: usize,
}

impl QueuedPrompt {
    #[cfg(any(test, feature = "test-support"))]
    pub fn new(saved: SavedPrompt, attachments: Vec<Attachment>) -> Self {
        Self::prepared(saved, attachments, None)
    }
    pub fn prepared(
        saved: SavedPrompt,
        attachments: Vec<Attachment>,
        encoded_len: Option<usize>,
    ) -> Self {
        let encoded_len = encoded_len
            .unwrap_or_else(|| nocterm_ai::history::prompt_size(&saved).unwrap_or(usize::MAX));
        let memory_len = nocterm_ai::history::prompt_memory(&saved).unwrap_or(usize::MAX);
        Self {
            memory_len,
            saved: Arc::new(saved),
            attachments,
            encoded_len,
        }
    }
    pub(super) fn into_parts(self) -> (Vec<Attachment>, Arc<SavedPrompt>) {
        (self.attachments, self.saved)
    }
    pub fn saved(&self) -> &Arc<SavedPrompt> {
        &self.saved
    }
    /// What the prompt was written about, captured when it was queued.
    pub fn attachments(&self) -> &[Attachment] {
        &self.attachments
    }
    pub fn encoded_len(&self) -> usize {
        self.encoded_len
    }
    pub fn memory_len(&self) -> usize {
        self.memory_len
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nocterm_ai::model::content::Content;
    #[test]
    fn rendering_snapshot_shares_immutable_image_payload() {
        let prompt = QueuedPrompt::new(
            SavedPrompt {
                id: 1,
                text: "image".into(),
                images: vec![Content::Image(nocterm_ai::model::content::Image::new(
                    "a".repeat(2 * 1024 * 1024),
                    "image/png",
                ))],
                attachments: Vec::new(),
            },
            Vec::new(),
        );
        let copy = prompt.clone();
        assert!(Arc::ptr_eq(prompt.saved(), copy.saved()));
        let Content::Image(original) = &prompt.saved().images[0] else {
            panic!("image");
        };
        let Content::Image(cloned) = &copy.saved().images[0] else {
            panic!("image");
        };
        assert_eq!(original.data.as_ptr(), cloned.data.as_ptr());
        assert_eq!(cloned.data.len(), 2 * 1024 * 1024);
    }
}
