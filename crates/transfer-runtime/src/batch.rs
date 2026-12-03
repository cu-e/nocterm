use crate::changes::Changes;
use crate::reservations::ReservationBook;
use nocterm_session::local_fs::CancelFlag;
use nocterm_transfers::{
    Progress, ProgressTracker, Request, StreamLimits, TransferEvent, TransferId,
};
use parking_lot::Mutex;
use std::sync::Arc;
use tokio::sync::Notify;

pub(crate) struct Batch {
    sequence: u64,
    revision: Arc<Changes>,
    request: Request,
    tracker: Mutex<ProgressTracker>,
    cancellation: CancelFlag,
    cancel_waiters: Notify,
    reservations: Arc<ReservationBook>,
}
impl Batch {
    pub(crate) fn new(
        sequence: u64,
        id: TransferId,
        request: Request,
        limits: StreamLimits,
        revision: Arc<Changes>,
    ) -> Self {
        Self {
            sequence,
            revision,
            tracker: Mutex::new(ProgressTracker::new(id, &request, limits)),
            request,
            cancellation: CancelFlag::default(),
            cancel_waiters: Notify::new(),
            reservations: Arc::new(ReservationBook::default()),
        }
    }
    pub(crate) fn sequence(&self) -> u64 {
        self.sequence
    }
    pub(crate) fn request(&self) -> &Request {
        &self.request
    }
    pub(crate) fn snapshot(&self) -> Progress {
        self.tracker.lock().snapshot()
    }
    pub(crate) fn event(&self, event: TransferEvent) {
        let mut tracker = self.tracker.lock();
        if !tracker.is_finished() {
            tracker.apply(event);
            self.revision.advance();
        }
    }
    pub(crate) fn cancellation(&self) -> CancelFlag {
        self.cancellation.clone()
    }
    pub(crate) fn cancelled(&self) -> bool {
        self.cancellation.is_cancelled()
    }
    pub(crate) async fn wait_cancelled(&self) {
        let notified = self.cancel_waiters.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if !self.cancelled() {
            notified.await;
        }
    }
    pub(crate) fn cancel(&self) {
        self.cancellation.cancel();
        self.event(TransferEvent::CancelRequested);
        self.cancel_waiters.notify_waiters();
    }
    pub(crate) fn reservations(&self) -> &Arc<ReservationBook> {
        &self.reservations
    }
    pub(crate) fn finished(&self) -> bool {
        self.tracker.lock().is_finished()
    }
}
