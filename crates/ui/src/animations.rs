//! Lightweight, time-based decorative indicators. The thinking indicator
//! paints three rounded quads rather than decoding or uploading animated images.

use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, App, BorderStyle, Bounds, Edges, ElementId, Hsla, IntoElement,
    RenderOnce, Styled as _, Window, canvas, point, px, quad, size, transparent_black,
};

/// Preserve the original indicator's 16px footprint and 25ms moving-frame cadence.
const CYCLE: Duration = Duration::from_millis(1600);
const UPDATES_PER_SECOND: f32 = 40.;
const POSITIONS: [[f32; 2]; 4] = [[1.5, 1.5], [8.5, 1.5], [8.5, 8.5], [1.5, 8.5]];

/// The three tiles move into the vacant corner in turn. Time determines position,
/// not the number of frames delivered, so a late frame never creates a backlog.
pub fn thinking_indicator(id: impl Into<ElementId>, color: Hsla) -> impl IntoElement {
    ThinkingIndicator {
        id: id.into(),
        color,
    }
}

#[derive(IntoElement)]
struct ThinkingIndicator {
    id: ElementId,
    color: Hsla,
}

impl RenderOnce for ThinkingIndicator {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let frame = ThinkingFrame {
            phase: 0.,
            color: self.color,
        };
        // An unfocused but visible window still plays. The toolkit respects the
        // OS reduce-motion preference, and its timed wake belongs to the drawn view.
        if window.is_visible() {
            frame
                .with_animation(
                    self.id,
                    Animation::new(CYCLE)
                        .repeat_synced()
                        .with_max_fps(UPDATES_PER_SECOND),
                    |mut frame, phase| {
                        frame.phase = phase;
                        frame
                    },
                )
                .into_any_element()
        } else {
            frame.into_any_element()
        }
    }
}

#[derive(IntoElement)]
struct ThinkingFrame {
    phase: f32,
    color: Hsla,
}

impl RenderOnce for ThinkingFrame {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                for [x, y] in tiles(self.phase) {
                    window.paint_quad(quad(
                        Bounds::new(bounds.origin + point(px(x), px(y)), size(px(6.), px(6.))),
                        px(1.25),
                        self.color,
                        Edges::default(),
                        transparent_black(),
                        BorderStyle::default(),
                    ));
                }
            },
        )
        .size(px(16.))
        .flex_shrink_0()
    }
}

/// A smoothstep gives each tile zero velocity at its endpoints. Consecutive
/// segments describe exactly the same occupied corners at the seam.
fn tiles(phase: f32) -> [[f32; 2]; 3] {
    let step = phase.rem_euclid(1.) * 4.;
    let gap = step.floor() as usize;
    let next = (gap + 1) % 4;
    let t = step.fract();
    let t = t * t * (3. - 2. * t);
    let moving = std::array::from_fn(|axis| {
        POSITIONS[next][axis] + (POSITIONS[gap][axis] - POSITIONS[next][axis]) * t
    });
    [moving, POSITIONS[(gap + 2) % 4], POSITIONS[(gap + 3) % 4]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{AppContext as _, Context, Render, TestAppContext, WindowHandle, div};

    fn same_tiles(left: [[f32; 2]; 3], right: [[f32; 2]; 3]) -> bool {
        left.iter().all(|a| {
            right
                .iter()
                .any(|b| (a[0] - b[0]).abs() < 0.001 && (a[1] - b[1]).abs() < 0.001)
        })
    }

    #[test]
    fn thinking_tiles_are_continuous_at_every_corner_and_loop_seam() {
        for boundary in [0.25, 0.5, 0.75, 1.] {
            assert!(same_tiles(tiles(boundary - 0.0001), tiles(boundary)));
            assert!(same_tiles(tiles(boundary), tiles(boundary + 0.0001)));
        }
        assert!(same_tiles(tiles(0.), tiles(1.)));
        assert!(!same_tiles(tiles(0.), tiles(0.125)));
        for index in 0..1600 {
            let positions = tiles(index as f32 / 1600.);
            for [x, y] in positions {
                assert!((1.5..=8.5).contains(&x));
                assert!((1.5..=8.5).contains(&y));
            }
        }
    }

    struct Preview(bool);
    impl Render for Preview {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use gpui_kit::ParentElement as _;
            div().children(
                self.0
                    .then(|| thinking_indicator("thinking", gpui_kit::white())),
            )
        }
    }

    fn painted(window: WindowHandle<Preview>, cx: &mut TestAppContext) -> Vec<gpui_kit::Quad> {
        cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            window.painted_quads()
        })
        .unwrap()
    }

    #[gpui_kit::test]
    fn thinking_indicator_paints_three_quads_and_loops_without_focus(cx: &mut TestAppContext) {
        let window = cx.open_window(size(px(100.), px(100.)), |_, _| Preview(true));
        cx.run_until_parked();
        window
            .update(cx, |_, window, _| assert!(!window.is_window_active()))
            .unwrap();
        let start = painted(window, cx);
        assert_eq!(start.len(), 3);
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        let middle = painted(window, cx);
        assert_eq!(middle.len(), 3);
        assert_ne!(
            start, middle,
            "visible window must animate without relying on OS focus"
        );
        // A delayed draw is immediately back at the matching cycle phase.
        cx.executor().advance_clock(CYCLE);
        cx.run_until_parked();
        assert_eq!(painted(window, cx), middle);
        cx.update(|cx| cx.set_reduce_motion(true));
        cx.run_until_parked();
        let static_frame = painted(window, cx);
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert_eq!(painted(window, cx), static_frame);
        window
            .update(cx, |view, _, cx| {
                view.0 = false;
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        assert!(painted(window, cx).is_empty());
    }
}
