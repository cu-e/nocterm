// Nocterm modifications, licensed under the upstream Apache-2.0 license.

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Modifiers, MouseButton, ParentElement as _,
    Pixels, Render, Styled as _, TestAppContext, Window, div, hsla, point, px, rems, size,
};
use gpui_base::{
    TextSelectionLayer, TextView, TextViewState, TextViewStyle,
    text::{RangeHighlight, SelectionFormat},
};

struct Transcript {
    text: Entity<TextViewState>,
    width: Option<Pixels>,
}

impl Render for Transcript {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let text = TextView::new(&self.text)
            .selectable(true)
            .selection_format(SelectionFormat::Source)
            .style(TextViewStyle::default().with_paragraph_gap(rems(0.125)));
        let content = match self.width {
            Some(width) => div().w(width).child(text),
            None => div().flex().items_start().child(text.flex_none()),
        };
        div()
            .text_size(px(9.25))
            .line_height(px(12.375))
            .child(TextSelectionLayer)
            .child(content)
    }
}

#[gpui::test]
fn long_markdown_preserves_wrapped_lines_and_drag_selection(cx: &mut TestAppContext) {
    check_geometry_and_drag(cx, "with words.");
}

#[gpui::test]
fn long_markdown_with_inline_code_preserves_wrapped_lines_and_drag_selection(
    cx: &mut TestAppContext,
) {
    check_geometry_and_drag(cx, "**with** `code words`");
}

fn check_geometry_and_drag(cx: &mut TestAppContext, ending: &str) {
    cx.update(gpui_base::init);
    let rows: Vec<_> = (0..257)
        .map(|row| format!("Paragraph {row:03} {ending}"))
        .collect();
    let source = rows.join("\n\n");
    let across_boundary = rows[31..33].join("\n\n");

    for width in [Some(px(94.5)), Some(px(202.25)), None] {
        let (view, cx) = cx.add_window_view(|_, cx| Transcript {
            text: cx.new(|cx| TextViewState::markdown("", cx)),
            width,
        });
        cx.simulate_resize(size(px(450.), px(1200.)));
        cx.simulate_scale_factor_change(1.25);
        let text = view.read_with(cx, |view, _| view.text.clone());
        let colors = [hsla(0.17, 1., 0.5, 1.), hsla(0.53, 1., 0.5, 1.)];
        let mut paint = |source: &str| {
            text.update(cx, |text, cx| text.set_text(source, cx));
            cx.run_until_parked();
            text.update(cx, |text, cx| {
                let rendered = text.rendered_text();
                text.set_range_highlights(
                    rows[31..33].iter().zip(colors).map(|(row, color)| {
                        let visible = row.replace(['*', '`'], "");
                        let start = rendered.as_str().find(&visible).unwrap();
                        RangeHighlight::new(start..start + visible.len(), color)
                    }),
                    cx,
                )
                .unwrap();
            });
            cx.update(|window, cx| {
                window.draw(cx).clear(cx);
                let quads = window.painted_quads();
                colors.map(|color| {
                    let mut lines: Vec<_> = quads
                        .iter()
                        .filter(|quad| quad.background == color.into())
                        .map(|quad| quad.bounds.map(|value| px(value.0 / window.scale_factor())))
                        .collect();
                    lines.sort_by_key(|line| line.top());
                    assert!(!lines.is_empty(), "missing highlight at width {width:?}");
                    lines
                })
            })
        };
        let flat = paint(&rows[..35].join("\n\n"));
        let grouped = paint(&source);
        assert_eq!(grouped, flat, "width {width:?}");

        let first = grouped[0].first().unwrap();
        let last = grouped[1].last().unwrap();
        let start = point(first.left() + px(0.2), first.center().y);
        let end = point(last.right() + px(0.5), last.center().y);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));

        let selected = text.read_with(cx, |text, _| text.selected_text());
        assert_eq!(
            selected, across_boundary,
            "width {width:?}, drag {start:?} to {end:?}"
        );
    }
}

#[gpui::test]
#[ignore = "manual timing for a warm frame of a long Markdown reply with inline code"]
fn measure_warm_redraw_with_inline_code(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    cx.update(gpui_base::init);
    for paragraphs in [32, 512, 4096] {
        let source: String = (0..paragraphs)
            .map(|row| format!("Paragraph {row} has **emphasis** and `inline code`.\n\n"))
            .collect();
        let (view, cx) = cx.add_window_view(|_, cx| Transcript {
            text: cx.new(|cx| TextViewState::markdown(&source, cx)),
            width: Some(px(250.)),
        });
        cx.simulate_resize(size(px(400.), px(600.)));
        cx.run_until_parked();
        let text = view.read_with(cx, |view, _| view.text.clone());
        let final_row = format!("Paragraph {}", paragraphs - 1);
        let expected_height = text.read_with(cx, |text, _| {
            assert!(text.rendered_text().as_str().contains(&final_row));
            text.bounds().size.height
        });
        let mut draws = [0; 11];
        for elapsed in &mut draws {
            *elapsed = cx.update(|window, cx| {
                let start = Instant::now();
                window.refresh();
                window.draw(cx).clear(cx);
                start.elapsed().as_micros()
            });
            assert_eq!(
                text.read_with(cx, |text, _| text.bounds().size.height),
                expected_height
            );
        }
        draws.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{paragraphs} paragraphs, warm draw median/max µs: {}/{}",
            draws[draws.len() / 2],
            draws[draws.len() - 1],
        )
        .unwrap();
    }
}
