// Nocterm: characterize repeated divider input and measure split redistribution.

use super::*;
use std::{hint::black_box, time::Instant};

#[gpui::test]
fn repeated_pointer_positions_and_reversal_preserve_rendered_split_sizes(cx: &mut TestAppContext) {
    let (cx, state, resizes) = harness(cx);
    let boundary = cx.debug_bounds("second-panel").unwrap().left();
    cx.simulate_mouse_down(
        point(boundary - px(2.), px(50.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(boundary + px(10.), px(50.)),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    for (position, expected) in [(220., 220.), (220., 220.), (130., 130.), (60., 100.)] {
        cx.simulate_mouse_move(
            point(px(position), px(50.)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            cx.debug_bounds("first-panel").unwrap().size.width,
            px(expected)
        );
    }
    cx.simulate_mouse_up(
        point(px(60.), px(50.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    state.read_with(cx, |state, _| {
        assert_eq!(state.sizes(), &[px(100.), px(300.)])
    });
    assert_eq!(resizes.get(), 1);
}

struct WideSplit {
    state: gpui::Entity<ResizableState>,
    panels: usize,
}

impl Render for WideSplit {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(self.panels as f32 * 300.)).h(px(100.)).child(
            h_resizable("wide-split")
                .with_state(&self.state)
                .children((0..self.panels).map(|_| resizable_panel().size(px(300.)))),
        )
    }
}

#[gpui::test]
#[ignore = "manual CPU measurement of a rendered split's resize operation"]
fn measure_programmatic_panel_resizing(cx: &mut TestAppContext) {
    let count = std::env::var("NOCTERM_PROFILE_SPLIT_COUNT")
        .map(|value| value.parse::<usize>().unwrap())
        .unwrap_or(16);
    assert!(count >= 2);
    let state = cx.update(|cx| cx.new(|_| ResizableState::default()));
    let (_, cx) = cx.add_window_view({
        let state = state.clone();
        move |_, _| WideSplit {
            state,
            panels: count,
        }
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let mut samples = Vec::new();
    for _ in 0..101 {
        samples.push(cx.update(|window, cx| {
            state.update(cx, |state, cx| {
                let start = Instant::now();
                for step in 0..256 {
                    let width = if step % 2 == 0 { 260. } else { 320. };
                    state.resize_panel(0, black_box(px(width)), window, cx);
                }
                start.elapsed().as_nanos() as f64 / 256.
            })
        }));
    }
    samples.sort_unstable_by(f64::total_cmp);
    state.read_with(cx, |state, _| {
        assert_eq!(state.sizes().len(), count);
        assert_eq!(state.sizes()[0], px(320.));
        assert_eq!(state.sizes()[1], px(280.));
    });
    eprintln!(
        "panels={count} resize_p50_ns={:.2} resize_p95_ns={:.2}",
        samples[50], samples[95]
    );
}
