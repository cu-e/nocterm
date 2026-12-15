//! Finite result work owns its injected inspector and retains original completion authority.
use super::{
    AgentPanel,
    composer_view::ComposerBinding,
    images::{ImageAttachError, PreparedImages},
    parts::PartKind,
};
use crate::thread::AgentThread;
use futures::future::{BoxFuture, Either, select};
use gpui_kit::{AppContext as _, Context, Task, WeakEntity};
use nocterm_ai::session::Ticket;
use std::time::Duration;

const PROGRESS_DELAY: Duration = Duration::from_millis(180);

/// The result drops before its permit if the view never receives it.
pub(super) type PreparedImageWork = (
    Result<PreparedImages, ImageAttachError>,
    crate::image_deps::ImageWorkPermit,
);

pub(super) type PendingPreview = (
    super::image_pipeline::PreviewSource,
    Box<dyn nocterm_ai::images::DecodedPreviewSource>,
    crate::image_deps::ImageWorkPermit,
);

pub(super) struct ImagePreparation {
    binding: ComposerBinding,
    thread: WeakEntity<AgentThread>,
    ticket: Ticket,
    work: BoxFuture<'static, Result<PreparedImages, ImageAttachError>>,
    reservation: crate::image_deps::ImageWorkReservation,
}
impl ImagePreparation {
    pub(super) fn new(
        binding: ComposerBinding,
        thread: WeakEntity<AgentThread>,
        ticket: Ticket,
        work: BoxFuture<'static, Result<PreparedImages, ImageAttachError>>,
        reservation: crate::image_deps::ImageWorkReservation,
    ) -> Self {
        Self {
            binding,
            thread,
            ticket,
            work,
            reservation,
        }
    }
    pub(super) fn launch(self, cx: &mut Context<AgentPanel>) -> Task<()> {
        let Self {
            binding,
            thread,
            ticket,
            work,
            reservation,
        } = self;
        let window = thread.upgrade().and_then(|chat| chat.read(cx).window());
        let future = cx.background_executor().spawn(async move {
            let permit = reservation.acquire().await;
            (work.await, permit)
        });
        let delay = cx.background_executor().timer(PROGRESS_DELAY);
        cx.spawn(async move |panel, cx| {
            // Poll the work first so a ready image wins even after a busy frame.
            // Dropping the composer's task cancels the wait and its timer together.
            let work = match select(future, delay).await {
                Either::Left((work, _)) => work,
                Either::Right(((), future)) => {
                    let _ = panel.update(cx, |panel, cx| {
                        if panel.composer.reveal_progress(&binding) {
                            panel.layout.parts().notify(PartKind::Footer, cx);
                        }
                    });
                    future.await
                }
            };
            if let Some(window) = window {
                let _ = cx.update_window(window, |_, window, cx| {
                    let _ = panel.update(cx, |panel, cx| {
                        panel.on_composer_images_prepared(binding, thread, ticket, work, window, cx)
                    });
                });
            }
        })
    }
}
