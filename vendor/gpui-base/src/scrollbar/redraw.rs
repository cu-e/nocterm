// Modified by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.
//! Frame sampling and bounded wakeups for a single passive fade.

use gpui::{App, Task, Window};
use instant::{Duration, Instant};

const FADE_INTERVAL: Duration = Duration::from_nanos(16_666_667);
const FAST_FRAME_INTERVAL: Duration = Duration::from_millis(15);

#[derive(Debug, Default)]
pub(super) struct FadeRedraw {
    phase: Phase,
    frame_pending: bool,
}

#[derive(Debug, Default)]
enum Phase {
    #[default]
    Idle,
    Sampling {
        previous: Instant,
        fast: u8,
    },
    Paced {
        deadline: Instant,
        _task: Task<()>,
    },
}

impl FadeRedraw {
    /// Returns true when the caller must register the platform callback.
    pub(super) fn schedule(
        &mut self,
        now: Instant,
        remaining: Duration,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if matches!(self.phase, Phase::Idle) {
            self.phase = Phase::Sampling {
                previous: now,
                fast: 0,
            };
        }
        match self.phase {
            Phase::Sampling { fast, .. } if fast < 2 => {
                return !std::mem::replace(&mut self.frame_pending, true);
            }
            Phase::Paced { deadline, .. } if now < deadline => return false,
            _ => {}
        }

        let wait = remaining.min(FADE_INTERVAL);
        let timer = cx.background_executor().timer(wait);
        let view = window.current_view();
        let task = window.spawn(cx, async move |cx| {
            timer.await;
            cx.update(|_, cx| cx.notify(view)).ok();
        });
        self.phase = Phase::Paced {
            deadline: now + wait,
            _task: task,
        };
        false
    }

    pub(super) fn frame_delivered(&mut self, now: Instant) -> bool {
        self.frame_pending = false;
        let Phase::Sampling { previous, fast } = &mut self.phase else {
            return false;
        };
        // Count actual platform callbacks. Extra layouts during a frame and a
        // single short interval do not switch a 60 Hz window to timer wakes.
        if now.saturating_duration_since(*previous) < FAST_FRAME_INTERVAL {
            *fast += 1;
        } else {
            *fast = 0;
        }
        *previous = now;
        true
    }

    pub(super) fn cancel(&mut self) {
        self.phase = Phase::Idle;
    }
}
