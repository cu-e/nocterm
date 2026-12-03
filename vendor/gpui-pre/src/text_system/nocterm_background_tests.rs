// SPDX-License-Identifier: Apache-2.0

use std::{cell::Cell, rc::Rc, time::Instant};

use crate::{
    App, AppContext, Context, HighlightStyle, IntoElement, ParentElement, Render, Styled,
    StyledText, TestAppContext, TextAlign, TextRun, Window, black, canvas, div, fill, font, hsla,
    point, px,
};

const TEXT: &str = "Plain text with enough glyphs to reach the normal line paint loop.";

struct Lines {
    rows: usize,
    colored: bool,
    elapsed: Rc<Cell<u128>>,
}

impl Render for Lines {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let run = TextRun {
            len: TEXT.len(),
            font: font(".ZedMono"),
            color: black(),
            background_color: self.colored.then_some(hsla(0.3, 0.8, 0.4, 0.7)),
            ..TextRun::default()
        };
        let line = window
            .text_system()
            .shape_line(TEXT.into(), px(16.0), &[run], None);
        let (rows, elapsed) = (self.rows, self.elapsed.clone());
        canvas(
            |_, _, _| {},
            move |bounds, _, window: &mut Window, cx: &mut App| {
                let start = Instant::now();
                for row in 0..rows {
                    let origin = point(bounds.left(), bounds.top() + px(row as f32 * 18.0));
                    line.paint_background(origin, px(18.0), TextAlign::Left, None, window, cx)
                        .unwrap();
                }
                elapsed.set(start.elapsed().as_nanos());
                if rows == 1 {
                    // Overlap the first run with a later translucent layer to check draw order.
                    window.paint_quad(fill(
                        crate::Bounds::new(bounds.origin, crate::size(px(40.0), px(18.0))),
                        hsla(0.8, 0.7, 0.5, 0.5),
                    ));
                }
            },
        )
        .size_full()
    }
}

#[crate::test]
fn uncolored_text_background_emits_no_layer_and_colored_text_stays_below_overlay(
    cx: &mut TestAppContext,
) {
    for colored in [false, true] {
        let view = cx.add_window(|_, _| Lines {
            rows: 1,
            colored,
            elapsed: Rc::default(),
        });
        cx.update_window(view.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            let scene = &window.rendered_frame.scene;
            assert_eq!(scene.quads.len(), if colored { 2 } else { 1 });
            if colored {
                assert!(scene.quads[0].order < scene.quads[1].order);
                assert!(scene.quads[0].bounds.size.width > crate::ScaledPixels(0.0));
            } else {
                assert_eq!(scene.len(), 1, "only the overlay should be recorded");
            }
        })
        .unwrap();
    }
}

struct WrappedHighlight;

impl Render for WrappedHighlight {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(82.0))
            .child(StyledText::new(TEXT).with_highlights([(
                6..TEXT.len() - 5,
                HighlightStyle {
                    background_color: Some(hsla(0.3, 0.8, 0.4, 0.7)),
                    ..HighlightStyle::default()
                },
            )]))
    }
}

#[crate::test]
fn a_partial_text_background_still_paints_across_wrapped_lines(cx: &mut TestAppContext) {
    let view = cx.add_window(|_, _| WrappedHighlight);
    cx.update_window(view.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
        let quads = window.painted_quads();
        assert!(quads.len() >= 2);
        assert!(
            quads
                .windows(2)
                .any(|rows| rows[0].bounds.top() < rows[1].bounds.top())
        );
    })
    .unwrap();
}

#[crate::test]
#[ignore = "manual text paint timing fixture"]
fn measure_plain_and_colored_line_backgrounds(cx: &mut TestAppContext) {
    use std::io::Write as _;

    for colored in [false, true] {
        let elapsed = Rc::new(Cell::new(0));
        let view = cx.add_window(|_, _| Lines {
            rows: 32,
            colored,
            elapsed: elapsed.clone(),
        });
        let mut timings = [0; 128];
        for timing in &mut timings {
            cx.update_window(view.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
            *timing = elapsed.get();
        }
        timings.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "32 lines colored={colored} median/p95 ns: {}/{}",
            timings[64],
            timings[121],
        )
        .unwrap();
    }
}
