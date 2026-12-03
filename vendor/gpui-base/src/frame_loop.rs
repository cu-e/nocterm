// Nocterm: drive continuous interactions from the window's frame clock.
use std::{
    cell::Cell,
    rc::{Rc, Weak},
    time::Duration,
};

use gpui::{App, Context, WeakEntity, Window};

/// A cancellable next-frame loop owned by a view or gesture.
///
/// The callback receives elapsed time and returns whether to request another
/// frame. It is responsible for invalidating only the content it changes.
#[derive(Default)]
pub struct FrameLoop(Option<Rc<Cell<bool>>>);

impl FrameLoop {
    pub fn is_active(&self) -> bool {
        self.0.as_ref().is_some_and(|running| running.get())
    }

    pub fn stop(&mut self) {
        self.0 = None;
    }

    pub fn start<T: 'static>(
        &mut self,
        window: &Window,
        cx: &Context<T>,
        tick: impl Fn(&mut T, Duration, &mut Window, &mut Context<T>) -> bool + 'static,
    ) {
        if self.is_active() {
            return;
        }
        let running = Rc::new(Cell::new(true));
        let mut previous = cx.background_executor().now();
        let clock = move |cx: &App| {
            let now = cx.background_executor().now();
            now.saturating_duration_since(std::mem::replace(&mut previous, now))
        };
        next(
            window,
            Rc::downgrade(&running),
            cx.weak_entity(),
            clock,
            tick,
        );
        self.0 = Some(running);
    }
}

fn next<T: 'static>(
    window: &Window,
    active: Weak<Cell<bool>>,
    entity: WeakEntity<T>,
    mut clock: impl FnMut(&App) -> Duration + 'static,
    tick: impl Fn(&mut T, Duration, &mut Window, &mut Context<T>) -> bool + 'static,
) {
    window.on_next_frame(move |window, cx| {
        if !active.upgrade().is_some_and(|running| running.get()) {
            return;
        }
        let elapsed = clock(cx);
        let again = entity.update(cx, |entity, cx| tick(entity, elapsed, window, cx));
        let Some(running) = active.upgrade() else {
            return;
        };
        if matches!(again, Ok(true)) && running.get() {
            next(window, active, entity, clock, tick);
        } else {
            running.set(false);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, Empty, TestAppContext};

    #[gpui::test]
    fn frame_loop_tracks_elapsed_time_and_cancels_pending_callbacks(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| Empty);
        let intervals = cx.update(|cx| cx.new(|_| Vec::new()));
        let mut frames = FrameLoop::default();
        let start = |frames: &mut FrameLoop, cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, cx| {
                    intervals.update(cx, |_, cx| {
                        frames.start(window, cx, |intervals, elapsed, _, _| {
                            intervals.push(elapsed);
                            true
                        });
                    });
                })
                .unwrap();
        };
        let frame = |ms, cx: &mut TestAppContext| {
            cx.executor().advance_clock(Duration::from_millis(ms));
            window
                .update(cx, |_, window, cx| window.simulate_next_frame(cx))
                .unwrap();
        };
        start(&mut frames, cx);
        frame(5, cx);
        frame(11, cx);
        frames.stop();
        start(&mut frames, cx);
        frame(8, cx);
        frames.stop();
        frame(20, cx);
        cx.update(|cx| assert_eq!(intervals.read(cx), &[5, 11, 8].map(Duration::from_millis)));
    }
}
