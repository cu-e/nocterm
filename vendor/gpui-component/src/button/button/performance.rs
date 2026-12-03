// Modified by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    time::Instant,
};

use gpui::{Context, Render, TestAppContext, px, size};

use super::*;

struct Buttons {
    count: usize,
    mixed: bool,
}

impl Render for Buttons {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children((0..self.count).map(|index| {
                let variant = match index % 8 {
                    0 => ButtonVariant::Default,
                    1 => ButtonVariant::Primary,
                    2 => ButtonVariant::Secondary,
                    3 => ButtonVariant::Ghost,
                    4 => ButtonVariant::Danger,
                    5 => ButtonVariant::Warning,
                    6 => ButtonVariant::Success,
                    _ => ButtonVariant::Info,
                };
                Button::new(index)
                    .with_variant(variant)
                    .when(index % 3 == 0, Button::outline)
                    .label("Button")
                    .selected(self.mixed && index % 5 == 0)
                    .disabled(self.mixed && index % 7 == 0)
            }))
    }
}

#[gpui::test]
#[ignore = "manual CPU and allocation workload"]
fn measure_button_render_preparation(cx: &mut TestAppContext) {
    cx.update(crate::init);
    eprintln!(
        "base_button_bytes={} component_button_bytes={}",
        std::mem::size_of::<gpui_base::Button>(),
        std::mem::size_of::<Button>()
    );
    let count = std::env::var("NOCTERM_PROFILE_BUTTON_COUNT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(128);
    let mixed = std::env::var("NOCTERM_PROFILE_BUTTON_MIXED").as_deref() == Ok("1");
    let window = cx.open_window(size(px(1800.), px(1200.)), move |_, _| Buttons {
        count,
        mixed,
    });
    cx.run_until_parked();
    let mut samples = Vec::with_capacity(80);
    for _ in 0..80 {
        let start = Instant::now();
        window.update(cx, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
        samples.push(start.elapsed().as_nanos());
    }
    samples.sort_unstable();
    let quads = window
        .update(cx, |_, window, _| window.painted_quads())
        .unwrap();
    assert!(quads.len() >= count / 2);
    let mut digest = DefaultHasher::new();
    format!("{quads:?}").hash(&mut digest);
    eprintln!(
        "buttons={count} mixed={mixed} p50_ns={} p95_ns={} quads={} digest={:016x}",
        samples[40],
        samples[76],
        quads.len(),
        digest.finish()
    );
}
