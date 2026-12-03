// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use std::{cell::Cell, rc::Rc, time::Duration};

use scheduler::Instant;

use crate::{App, RenderImage, Task, Window};

/// Playback stays with the image element while its ID is rendered. Keep one
/// cancellable wake for the next visual change. Unrelated redraws can advance
/// playback and replace that wake before it fires.
#[derive(Default)]
pub(super) struct ImgAnimation {
    frame_index: usize,
    frame_started: Option<Instant>,
    wake: Option<FrameWake>,
}

struct FrameWake {
    deadline: Instant,
    fired: Rc<Cell<bool>>,
    _task: Task<()>,
}

impl ImgAnimation {
    pub(super) fn frame(
        &mut self,
        image: &RenderImage,
        window: &mut Window,
        cx: &mut App,
    ) -> usize {
        let count = image.frame_count();
        self.frame_index = self.frame_index.min(count.saturating_sub(1));
        if count <= 1 || cx.reduce_motion() || !window.is_window_active() {
            self.frame_started = None;
            self.cancel_wake();
            return self.frame_index;
        }

        let now = cx.background_executor().now();
        let mut started = now;
        if let Some(previous_start) = self.frame_started {
            let deadline = previous_start + Duration::from(image.delay(self.frame_index));
            started = previous_start;
            if deadline <= now {
                self.frame_index = (self.frame_index + 1) % count;
                started = deadline;
            }
        }
        self.frame_started = Some(started);
        self.schedule(
            started + Duration::from(image.delay(self.frame_index)),
            now,
            window,
            cx,
        );
        self.frame_index
    }

    pub(super) fn cancel_wake(&mut self) {
        self.wake = None;
    }

    fn schedule(&mut self, deadline: Instant, now: Instant, window: &mut Window, cx: &mut App) {
        if deadline <= now {
            self.cancel_wake();
            window.request_animation_frame();
        } else if !self
            .wake
            .as_ref()
            .is_some_and(|wake| wake.deadline == deadline && !wake.fired.get())
        {
            let view = window.current_view();
            let fired = Rc::new(Cell::new(false));
            let fired_on_wake = fired.clone();
            let timer = cx.background_executor().timer(deadline - now);
            let task = window.spawn(cx, async move |cx| {
                timer.await;
                fired_on_wake.set(true);
                cx.update(|_, cx| cx.notify(view)).ok();
            });
            self.wake = Some(FrameWake {
                deadline,
                fired,
                _task: task,
            });
        }
    }
}
