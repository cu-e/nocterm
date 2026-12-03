// Nocterm modifications, licensed under the upstream Apache-2.0 license.

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels, Render, Styled as _,
    TestAppContext, Window, div, px,
};
use gpui_base::{TextView, TextViewState};
use std::time::Instant;

struct FlowDocument {
    width: Pixels,
    text: Entity<TextViewState>,
}

impl Render for FlowDocument {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(self.width)
            .h(px(420.))
            .overflow_hidden()
            .child(TextView::new(&self.text))
    }
}

#[gpui::test]
fn reflow_keeps_hard_breaks_and_text_across_code_spans(cx: &mut TestAppContext) {
    cx.update(gpui_base::init);
    let source = "Prefix **bold** and `code with words`  \nsecond *line* and `你好世界你好世界`  \nfinal line";
    let (root, cx) = cx.add_window_view(|_, cx| FlowDocument {
        width: px(360.),
        text: cx.new(|cx| TextViewState::markdown(source, cx)),
    });
    cx.run_until_parked();

    let mut heights = Vec::new();
    for width in [360., 150., 360.] {
        cx.update(|window, cx| {
            root.update(cx, |root, cx| {
                root.width = px(width);
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
        root.read_with(cx, |root, cx| {
            let text = root.text.read(cx);
            let rendered = text.rendered_text();
            assert_eq!(
                rendered.as_str().trim(),
                "Prefix bold and code with words\nsecond line and 你好世界你好世界\nfinal line"
            );
            heights.push(text.bounds().size.height);
        });
    }
    assert!(heights[1] > heights[0]);
    assert_eq!(heights[0], heights[2]);
}

#[gpui::test]
#[ignore = "manual profile for one Markdown paragraph with explicit line breaks"]
fn measure_reflow_of_styled_hard_breaks(cx: &mut TestAppContext) {
    cx.update(gpui_base::init);
    for lines in [32, 256, 1024, 4096] {
        let source: String = (0..lines)
            .map(|line| format!("Row {line} with **bold** and `styled code`  \n"))
            .collect();
        let (root, cx) = cx.add_window_view(|_, cx| FlowDocument {
            width: px(360.),
            text: cx.new(|cx| TextViewState::markdown(&source, cx)),
        });
        cx.run_until_parked();
        let text = root.read_with(cx, |root, cx| root.text.read(cx).rendered_text());
        assert!(text.as_str().contains(&format!("Row {}", lines - 1)));
        assert!(text.as_str().lines().count() >= lines);
        let mut elapsed = Vec::new();
        let mut heights = Vec::new();
        for width in [340., 440., 320., 460., 300., 400., 280., 420., 260.] {
            let time = cx.update(|window, cx| {
                root.update(cx, |root, cx| {
                    root.width = px(width);
                    cx.notify();
                });
                let start = Instant::now();
                window.draw(cx).clear(cx);
                start.elapsed().as_micros()
            });
            elapsed.push(time);
            heights.push(root.read_with(cx, |root, cx| root.text.read(cx).bounds().size.height));
        }
        println!("{lines} hard lines: draw_us {elapsed:?}; height {heights:?}");
    }
}
