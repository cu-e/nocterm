// Nocterm modifications, licensed under the upstream Apache-2.0 license.

use gpui::{
    AppContext as _, Context, Entity, InputEvent as _, InteractiveElement as _, IntoElement,
    Modifiers, MouseMoveEvent, ParentElement as _, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, TestAppContext, Window, div, point, px,
};
use gpui_base::{TextSelectionLayer, TextView, TextViewState};
use std::time::Instant;

struct ScrollingLink {
    scroll: ScrollHandle,
    text: Entity<TextViewState>,
}

impl Render for ScrollingLink {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("scrolling-link")
            .w(px(240.))
            .h(px(32.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(div().h(px(100.)))
            .child(TextView::new(&self.text))
            .child(div().h(px(100.)))
    }
}

#[gpui::test]
fn a_clipped_link_opens_once_scrolled_into_view(cx: &mut TestAppContext) {
    check_scrolled_link(cx, "[open](https://example.com)", 100., 10.);
}

#[gpui::test]
fn a_partially_clipped_link_in_positioned_text_still_opens(cx: &mut TestAppContext) {
    check_scrolled_link(cx, "[open](https://example.com) next to `code`", 110., 4.);
}

fn check_scrolled_link(cx: &mut TestAppContext, markdown: &str, offset: f32, click_y: f32) {
    cx.update(gpui_base::init);
    let scroll = ScrollHandle::new();
    let (_, cx) = cx.add_window_view(|_, cx| ScrollingLink {
        scroll: scroll.clone(),
        text: cx.new(|cx| TextViewState::markdown(markdown, cx)),
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    cx.simulate_click(point(px(10.), px(110.)), Modifiers::default());
    assert_eq!(cx.opened_url(), None);

    scroll.set_offset(point(px(0.), px(-offset)));
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.simulate_click(point(px(10.), px(click_y)), Modifiers::default());
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com"));
}

struct ClippedTranscript(Entity<TextViewState>);

impl Render for ClippedTranscript {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(TextSelectionLayer).child(
            div()
                .w(px(470.))
                .h(px(420.))
                .overflow_hidden()
                .child(TextView::new(&self.0).selectable(true)),
        )
    }
}

#[gpui::test]
#[ignore = "manual pointer benchmark for long, clipped Markdown"]
fn measure_pointer_dispatch_in_clipped_transcript(cx: &mut TestAppContext) {
    cx.update(gpui_base::init);
    let plain = "contains ordinary selectable text.";
    let mixed = "contains **bold**, *italic* and `code` text.";
    for (rows, body) in [(8, plain), (4_096, plain), (4_096, mixed)] {
        let source: String = (0..rows)
            .map(|row| format!("Row {row} {body}\n\n"))
            .collect();
        let (view, cx) = cx.add_window_view(|_, cx| {
            ClippedTranscript(cx.new(|cx| TextViewState::markdown(&source, cx)))
        });
        cx.run_until_parked();
        assert!(
            view.read_with(cx, |view, cx| view.0.read(cx).rendered_text())
                .as_str()
                .contains(&format!("Row {}", rows - 1))
        );

        let mut samples = [0; 11];
        for elapsed in &mut samples {
            *elapsed = cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);

                let start = Instant::now();
                for dy in (0..32_i16).cycle().take(256) {
                    window.dispatch_event(
                        MouseMoveEvent {
                            position: point(px(62.), px(5. + f32::from(dy))),
                            ..Default::default()
                        }
                        .to_platform_input(),
                        cx,
                    );
                }
                start.elapsed().as_micros()
            });
        }
        samples.sort_unstable();
        println!("{rows} paragraphs ({body}), 256 mouse moves: {samples:?} µs");
    }
}
