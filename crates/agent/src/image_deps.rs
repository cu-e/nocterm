//! Explicit codec dependencies supplied by application composition.
use nocterm_ai::images::{ImageInspector, ImageThumbnailer};
use std::sync::Arc;
mod work_budget;

use work_budget::{ImageWorkBudget, Work};
pub(crate) use work_budget::{ImageWorkPermit, ImageWorkReservation};

#[derive(Clone)]
pub struct ImageDeps {
    inspector: Arc<dyn ImageInspector>,
    thumbnailer: Arc<dyn ImageThumbnailer>,
    work: Arc<ImageWorkBudget>,
}

impl ImageDeps {
    pub fn new(inspector: Arc<dyn ImageInspector>, thumbnailer: Arc<dyn ImageThumbnailer>) -> Self {
        Self {
            inspector,
            thumbnailer,
            work: Arc::new(ImageWorkBudget::default()),
        }
    }
    pub(crate) fn inspector(&self) -> Arc<dyn ImageInspector> {
        self.inspector.clone()
    }
    pub(crate) fn thumbnailer(&self) -> Arc<dyn ImageThumbnailer> {
        self.thumbnailer.clone()
    }
    #[cfg(test)]
    pub(crate) fn admit_work(&self) -> Option<ImageWorkPermit> {
        self.work.try_start()
    }
    pub(crate) fn reserve_attachment(&self) -> Option<ImageWorkReservation> {
        self.work.reserve(Work::Attachment)
    }
    pub(crate) fn reserve_edit(&self) -> ImageWorkReservation {
        self.work
            .reserve(Work::QueueEdit)
            .expect("queue edits retain shared prompts")
    }
    pub(crate) fn reserve_preview(&self) -> ImageWorkReservation {
        self.work
            .reserve(Work::Preview)
            .expect("preview jobs are bounded by the preview cache")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installations_share_a_finite_physical_image_work_budget() {
        let codec = Arc::new(nocterm_ai::testing::ScriptedImageCodec::default());
        let deps = ImageDeps::new(codec.clone(), codec);
        let other = deps.clone();
        let mut permits = (0..4)
            .map(|_| deps.admit_work().unwrap())
            .collect::<Vec<_>>();
        assert!(other.admit_work().is_none());
        permits.pop();
        assert!(other.admit_work().is_some());
    }
    #[test]
    fn queued_decoding_wakes_when_physical_work_finishes_and_cancelled_waiters_release() {
        let codec = Arc::new(nocterm_ai::testing::ScriptedImageCodec::default());
        let deps = ImageDeps::new(codec.clone(), codec);
        let mut permits = (0..4)
            .map(|_| deps.admit_work().unwrap())
            .collect::<Vec<_>>();
        futures::executor::block_on(async {
            let mut cancelled = Box::pin(deps.reserve_preview().acquire());
            assert!(futures::poll!(&mut cancelled).is_pending());
            drop(cancelled);
            let mut waiting = std::pin::pin!(deps.reserve_preview().acquire());
            assert!(futures::poll!(&mut waiting).is_pending());
            permits.pop();
            let released = waiting.await;
            assert!(deps.admit_work().is_none());
            drop(released);
            assert!(deps.admit_work().is_some());
        });
    }

    #[test]
    fn attachments_and_queue_edits_receive_slots_before_queued_previews() {
        let codec = Arc::new(nocterm_ai::testing::ScriptedImageCodec::default());
        let deps = ImageDeps::new(codec.clone(), codec);
        let mut active = (0..4)
            .map(|_| deps.admit_work().unwrap())
            .collect::<Vec<_>>();
        let mut preview = std::pin::pin!(deps.reserve_preview().acquire());
        let attachment = deps.reserve_attachment().unwrap();
        let edit = deps.reserve_edit();

        futures::executor::block_on(async {
            let mut attached = std::pin::pin!(attachment.acquire());
            let mut edited = std::pin::pin!(edit.acquire());
            assert!(futures::poll!(&mut attached).is_pending());
            drop(active.pop());
            assert!(futures::poll!(&mut edited).is_pending());
            assert!(futures::poll!(&mut preview).is_pending());
            drop(attached.await);
            assert!(futures::poll!(&mut preview).is_pending());
            drop(edited.await);
            let _preview = preview.await;
            assert!(deps.admit_work().is_none());
        });
    }

    #[test]
    fn cancelled_attachments_release_backlog_space_and_unclaimed_grants() {
        let codec = Arc::new(nocterm_ai::testing::ScriptedImageCodec::default());
        let deps = ImageDeps::new(codec.clone(), codec);
        let mut active = (0..4)
            .map(|_| deps.admit_work().unwrap())
            .collect::<Vec<_>>();
        let mut waiting = (0..4)
            .map(|_| deps.reserve_attachment().unwrap())
            .collect::<std::collections::VecDeque<_>>();
        assert!(deps.reserve_attachment().is_none());
        drop(waiting.pop_front());
        waiting.push_back(deps.reserve_attachment().unwrap());
        assert!(deps.reserve_attachment().is_none());

        drop(active.pop());
        assert!(deps.admit_work().is_none());
        drop(waiting.pop_front());
        futures::executor::block_on(async {
            let mut next = std::pin::pin!(waiting.pop_front().unwrap().acquire());
            assert!(futures::poll!(&mut next).is_ready());
        });
        drop(waiting);
        assert!(deps.admit_work().is_some());
    }
}
