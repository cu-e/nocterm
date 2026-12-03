// SPDX-License-Identifier: Apache-2.0

use gpui::{
    AppContext, AvailableSpace, Bounds, Context, Element, Entity, IntoElement, Modifiers,
    ParentElement, Render, Styled, StyledText, TestAppContext, TextOverflow, TextStyleRefinement,
    WhiteSpace, Window, canvas, div, hsla, point, px, rems, size,
};
use gpui_base::text::{RangeHighlight, TextView, TextViewState, TextViewStyle};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;

struct Document {
    state: Entity<TextViewState>,
}

impl Render for Document {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(520.))
            .h(px(640.))
            .overflow_hidden()
            .child(TextView::new(&self.state).selectable(true))
    }
}

fn source(paragraphs: usize) -> String {
    (0..paragraphs)
        .map(|row| format!("Row **{row}** with *styled inline content* and `code`.\n\n"))
        .collect()
}

#[gpui::test]
fn clipped_document_keeps_its_highlight_and_selection_after_replacement(cx: &mut TestAppContext) {
    const PARAGRAPHS: usize = 1_500;
    let dense = source(PARAGRAPHS);
    cx.update(gpui_base::init);
    let (view, cx) = cx.add_window_view(|_, cx| Document {
        state: cx.new(|cx| TextViewState::markdown(&dense, cx)),
    });
    cx.run_until_parked();
    let state = view.read_with(cx, |view, _| view.state.clone());
    let color = hsla(0.23, 1., 0.5, 1.);
    for (index, rows) in [PARAGRAPHS, 2, PARAGRAPHS].into_iter().enumerate() {
        if index > 0 {
            state.update(cx, |state, cx| state.set_text(&source(rows), cx));
            cx.run_until_parked();
        }
        state.update(cx, |state, cx| {
            let rendered = state.rendered_text();
            let expected = format!("Row {} with styled inline content and code.", rows - 1);
            assert!(rendered.as_str().contains(&expected));
            state
                .set_range_highlights([RangeHighlight::new(0..3, color)], cx)
                .unwrap();
        });
        for _ in 0..2 {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                assert!(
                    window
                        .painted_quads()
                        .iter()
                        .any(|quad| quad.background == color.into()),
                    "visible first-word highlight must survive the handoff"
                );
            });
        }
        state.update(cx, |state, cx| {
            state.select_all(cx);
            assert_eq!(state.selected_text(), state.rendered_text().as_str());
        });
    }
}

struct ParagraphSpacing {
    state: Entity<TextViewState>,
    gap: gpui::Rems,
    clicks: Arc<AtomicUsize>,
}

impl Render for ParagraphSpacing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let clicks = self.clicks.clone();
        div().w(px(250.)).child(
            TextView::new(&self.state)
                .style(TextViewStyle::default().with_paragraph_gap(self.gap))
                .on_link_click(move |url, _, _, _| {
                    assert_eq!(url.as_str(), "https://example.org/target");
                    clicks.fetch_add(1, Ordering::Relaxed);
                }),
        )
    }
}

#[gpui::test]
fn paragraph_spacing_moves_following_text_without_extending_link_hitboxes(cx: &mut TestAppContext) {
    let source = "[first](https://example.org/target)\n\nsecond `code`\n\nthird";
    let colors = [
        hsla(0.08, 1., 0.5, 1.),
        hsla(0.17, 1., 0.5, 1.),
        hsla(0.27, 1., 0.5, 1.),
    ];
    let clicks = Arc::new(AtomicUsize::new(0));
    cx.update(gpui_base::init);
    let (view, cx) = cx.add_window_view(|_, cx| ParagraphSpacing {
        state: cx.new(|cx| TextViewState::markdown(source, cx)),
        gap: rems(0.),
        clicks: clicks.clone(),
    });
    cx.run_until_parked();
    let state = view.read_with(cx, |view, _| view.state.clone());
    state.update(cx, |state, cx| {
        let text = state.rendered_text();
        state
            .set_range_highlights(
                ["first", "second", "third"]
                    .into_iter()
                    .zip(colors)
                    .map(|(word, color)| {
                        let start = text.as_str().find(word).unwrap();
                        RangeHighlight::new(start..start + word.len(), color)
                    }),
                cx,
            )
            .unwrap();
    });

    let visible_rows = |window: &mut Window, cx: &mut gpui::App| {
        window.refresh();
        window.draw(cx).clear(cx);
        colors.map(|color| {
            window
                .painted_quads()
                .iter()
                .find(|quad| quad.background == color.into())
                .unwrap()
                .bounds
                .map(|coord| px(coord.0 / window.scale_factor()))
        })
    };
    for scale in [1., 1.25, 1.5, 2.] {
        cx.simulate_scale_factor_change(scale);
        view.update(cx, |view, cx| {
            view.gap = rems(0.);
            cx.notify();
        });
        let before = cx.update(visible_rows);
        view.update(cx, |view, cx| {
            view.gap = rems(1.375);
            cx.notify();
        });
        let (after, gap) = cx.update(|window, cx| {
            (
                visible_rows(window, cx),
                window.pixel_snap(view.read(cx).gap.to_pixels(window.rem_size())),
            )
        });
        let tolerance = px(0.001);
        assert_eq!(before[0], after[0]);
        for (index, (before, after)) in before.into_iter().zip(after).enumerate().skip(1) {
            assert_eq!(before.size, after.size);
            assert_eq!(before.left(), after.left());
            assert!(
                (after.top() - before.top() - gap * index as f32).abs() < tolerance,
                "row {index} at scale {scale}"
            );
        }
        let count = clicks.load(Ordering::Relaxed);
        cx.simulate_click(
            point(
                after[0].center().x,
                (after[0].bottom() + after[1].top()) / 2.,
            ),
            Modifiers::none(),
        );
        assert_eq!(clicks.load(Ordering::Relaxed), count);
        cx.simulate_click(after[0].center(), Modifiers::none());
        assert_eq!(clicks.load(Ordering::Relaxed), count + 1);
    }
}

#[gpui::test]
fn positioned_text_matches_standard_text_layout_at_fractional_scale(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let origin = point(px(14.25), px(9.6));
    let offered = size(px(96.37), px(43.8));
    for scale in [1., 1.25, 1.5, 2.] {
        cx.simulate_scale_factor_change(scale);
        cx.draw(origin, offered.map(AvailableSpace::Definite), |_, _| {
            canvas(
                move |bounds, window, cx| {
                    for truncate in [false, true] {
                        let style = TextStyleRefinement {
                            white_space: Some(if truncate {
                                WhiteSpace::Nowrap
                            } else {
                                WhiteSpace::Normal
                            }),
                            text_overflow: truncate.then(|| TextOverflow::Truncate("…".into())),
                            ..Default::default()
                        };
                        window.with_text_style(Some(style), |window| {
                            let text = "office Λάμδα عَرَبِيّ and a later word";
                            let standard = StyledText::new(text);
                            let expected = standard.layout().clone();
                            standard.into_any_element().prepaint_as_root(
                                bounds.origin,
                                offered.map(AvailableSpace::Definite),
                                window,
                                cx,
                            );

                            let mut positioned = StyledText::new(text);
                            let measured = positioned.measure_as_block(offered, window, cx);
                            positioned.prepaint(
                                None,
                                None,
                                Bounds::new(bounds.origin, measured),
                                &mut (),
                                window,
                                cx,
                            );
                            let actual = positioned.layout();
                            assert_eq!(actual.bounds(), expected.bounds());
                            assert_eq!(actual.line_height(), expected.line_height());
                            for (index, _) in text.char_indices() {
                                let position = expected.position_for_index(index);
                                assert_eq!(actual.position_for_index(index), position);
                                if let Some(position) = position {
                                    assert_eq!(
                                        actual.index_for_position(position),
                                        expected.index_for_position(position),
                                    );
                                }
                            }
                        });
                    }
                },
                |_, (), _, _| {},
            )
        });
    }
}

#[gpui::test]
#[ignore = "manual dense Markdown redraw workload"]
fn measure_inline_layout_redraw(cx: &mut TestAppContext) {
    let paragraphs = std::env::var("NOCTERM_MARKDOWN_PROBE_ROWS")
        .map(|rows| rows.parse().expect("paragraph count"))
        .unwrap_or(4_096);
    let plain = std::env::var("NOCTERM_MARKDOWN_PROBE_FORMAT").as_deref() == Ok("plain");
    let text = if plain {
        (0..paragraphs)
            .map(|row| format!("Row {row} has a line of ordinary selectable text.\n\n"))
            .collect()
    } else {
        source(paragraphs)
    };
    cx.update(gpui_base::init);
    let start = Instant::now();
    let (view, cx) = cx.add_window_view(|_, cx| Document {
        state: cx.new(|cx| TextViewState::markdown(&text, cx)),
    });
    cx.run_until_parked();
    let initial = start.elapsed();
    let visible = view.read_with(cx, |view, cx| view.state.read(cx).rendered_text());
    assert!(
        visible
            .as_str()
            .contains(&format!("Row {}", paragraphs - 1))
    );
    let samples = std::env::var("NOCTERM_MARKDOWN_PROBE_REDRAWS")
        .map(|count| count.parse().expect("redraw count"))
        .unwrap_or(11);
    assert!(samples > 0);
    let mut redraw = vec![0; samples];
    for sample in &mut redraw {
        let start = Instant::now();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        *sample = start.elapsed().as_micros();
    }
    redraw.sort_unstable();
    println!(
        "{paragraphs} paragraphs initial_us={} redraw_count={samples} redraw_min_us={} redraw_median_us={} redraw_max_us={}",
        initial.as_micros(),
        redraw[0],
        redraw[samples / 2],
        redraw[samples - 1]
    );
}
