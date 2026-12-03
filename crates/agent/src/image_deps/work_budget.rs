//! Shared admission for physical image work across an Agent installation.
use futures::channel::oneshot;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

const ACTIVE_LIMIT: usize = 4;
const WAITING_ATTACHMENTS: usize = 4;

type WaitQueue = VecDeque<oneshot::Sender<ImageWorkPermit>>;

#[derive(Default)]
pub(super) struct ImageWorkBudget(Mutex<Slots>);

#[derive(Default)]
struct Slots {
    active: usize,
    attachments: usize,
    interactive: WaitQueue,
    previews: WaitQueue,
}

#[derive(Clone, Copy)]
pub(super) enum Work {
    Attachment,
    QueueEdit,
    Preview,
}

impl Work {
    fn queue(self, slots: &mut Slots) -> &mut WaitQueue {
        match self {
            Self::Attachment | Self::QueueEdit => &mut slots.interactive,
            Self::Preview => &mut slots.previews,
        }
    }
}

/// A granted slot is counted even when its receiver has yet to resume.
pub(crate) struct ImageWorkPermit(Option<Arc<ImageWorkBudget>>);

pub(crate) struct ImageWorkReservation(Reservation);

enum Reservation {
    Ready(ImageWorkPermit),
    Waiting(Waiting),
}

struct Waiting {
    budget: Arc<ImageWorkBudget>,
    work: Work,
    receiver: Option<oneshot::Receiver<ImageWorkPermit>>,
}

impl ImageWorkBudget {
    fn lock(&self) -> std::sync::MutexGuard<'_, Slots> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub(super) fn reserve(self: &Arc<Self>, work: Work) -> Option<ImageWorkReservation> {
        let mut slots = self.lock();
        if let Some(permit) = self.start(&mut slots) {
            return Some(ImageWorkReservation(Reservation::Ready(permit)));
        }
        // Only direct attachments can retain a new owned picker or paste payload.
        // Queue edits already hold a shared saved prompt in a cancellable view task.
        if matches!(work, Work::Attachment) {
            if slots.attachments >= WAITING_ATTACHMENTS {
                return None;
            }
            slots.attachments += 1;
        }
        let (sender, receiver) = oneshot::channel();
        work.queue(&mut slots).push_back(sender);
        Some(ImageWorkReservation(Reservation::Waiting(Waiting {
            budget: Arc::clone(self),
            work,
            receiver: Some(receiver),
        })))
    }

    fn start(self: &Arc<Self>, slots: &mut Slots) -> Option<ImageWorkPermit> {
        if slots.active == ACTIVE_LIMIT {
            return None;
        }
        slots.active += 1;
        Some(ImageWorkPermit(Some(Arc::clone(self))))
    }

    #[cfg(test)]
    pub(super) fn try_start(self: &Arc<Self>) -> Option<ImageWorkPermit> {
        self.start(&mut self.lock())
    }

    fn next_waiter(&self) -> Option<oneshot::Sender<ImageWorkPermit>> {
        let mut slots = self.lock();
        let next = slots
            .interactive
            .pop_front()
            .or_else(|| slots.previews.pop_front());
        if next.is_none() {
            slots.active -= 1;
        }
        next
    }
}

impl ImageWorkReservation {
    pub(crate) async fn acquire(self) -> ImageWorkPermit {
        match self.0 {
            Reservation::Ready(permit) => permit,
            Reservation::Waiting(mut waiting) => {
                let permit = waiting
                    .receiver
                    .as_mut()
                    .expect("waiting reservation owns its receiver")
                    .await
                    .expect("a reservation retains the image work budget");
                waiting.receiver = None;
                permit
            }
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let cancelled = self.receiver.is_some();
        let attachment = matches!(self.work, Work::Attachment);
        if !cancelled && !attachment {
            return;
        }
        // A dropped receiver can own an already dispatched permit. Release it before
        // locking so it can hand the same slot to the next waiter.
        drop(self.receiver.take());
        let mut slots = self.budget.lock();
        if attachment {
            slots.attachments -= 1;
        }
        if cancelled {
            self.work
                .queue(&mut slots)
                .retain(|sender| !sender.is_canceled());
        }
    }
}

impl Drop for ImageWorkPermit {
    fn drop(&mut self) {
        let Some(budget) = self.0.take() else {
            return;
        };
        while let Some(sender) = budget.next_waiter() {
            // Transfer the active slot even if it is not picked up immediately.
            if let Err(mut returned) = sender.send(Self(Some(Arc::clone(&budget)))) {
                returned.0.take();
            } else {
                return;
            }
        }
    }
}
