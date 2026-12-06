//! A local connection can outlive the network transport it was opened with.
use std::{cell::Cell, rc::Rc, time::Instant};

pub(super) struct ConnectionFreshness {
    sample: (u64, Instant),
    retired: Rc<Cell<bool>>,
    _sleep_observation: gpui::Subscription,
}

impl ConnectionFreshness {
    pub(super) fn new(wall: u64, cx: &gpui::App) -> Self {
        let retired = Rc::new(Cell::new(false));
        let flag = retired.clone();
        Self {
            sample: (wall, cx.background_executor().now()),
            retired,
            // The callback can only retire the lease which installed it.
            _sleep_observation: cx.on_system_sleep(move |_| flag.set(true)),
        }
    }

    pub(super) fn observe(&mut self, wall: u64, now: Instant) {
        self.sample = (wall, now);
    }

    pub(super) fn retire(&self) {
        self.retired.set(true);
    }

    pub(super) fn stale(&self, wall: u64, now: Instant) -> bool {
        // Wall time includes system suspend on Linux; the executor's
        // monotonic clock does not. Allow rounding and small clock corrections.
        let (previous_wall, previous_now) = self.sample;
        self.retired.get()
            || wall.saturating_sub(previous_wall)
                > now
                    .saturating_duration_since(previous_now)
                    .as_secs()
                    .saturating_add(5)
    }
}
