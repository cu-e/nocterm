// Nocterm modifications, licensed under the upstream Apache-2.0 license.

use super::layout::{inline_image_size_for_line, layout_flow, plain_line_height, shape_line};
use super::*;
use crate::text::inline::text_runs;
use gpui::{AbsoluteLength, SharedUri};

mod frames {
    use super::super::layout::FLOW_LAYOUTS;
    use crate::text::{TextView, TextViewState};
    use gpui::{
        AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels, Render,
        Styled as _, TestAppContext, VisualTestContext, Window, div, px,
    };

    struct Answer {
        state: Entity<TextViewState>,
        width: Pixels,
    }

    impl Render for Answer {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(self.width).child(TextView::new(&self.state))
        }
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn layouts() -> usize {
        FLOW_LAYOUTS.with(|layouts| layouts.get())
    }

    /// Scrolling redraws every visible paragraph each frame; a flow whose
    /// text, style and width are unchanged has nothing to wrap or shape.
    #[gpui::test]
    fn an_unchanged_flow_is_not_laid_out_again(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (_, cx) = cx.add_window_view(|_, cx| Answer {
            state: cx.new(|cx| TextViewState::markdown("Call `foo` now.", cx)),
            width: px(300.),
        });
        cx.run_until_parked();
        draw(cx);
        let after_first_frame = layouts();
        assert!(after_first_frame >= 1, "the first frame lays the flow out");

        for _ in 0..3 {
            draw(cx);
        }

        assert_eq!(layouts(), after_first_frame, "a frame that changes nothing");
    }

    #[gpui::test]
    fn a_flow_is_laid_out_again_at_another_width(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (answer, cx) = cx.add_window_view(|_, cx| Answer {
            state: cx.new(|cx| TextViewState::markdown("Call `foo` now.", cx)),
            width: px(300.),
        });
        cx.run_until_parked();
        draw(cx);
        let before = layouts();

        answer.update(cx, |answer, _| answer.width = px(120.));
        draw(cx);

        assert!(layouts() > before, "a narrower flow wraps differently");
    }

    #[gpui::test]
    fn a_flow_is_laid_out_again_when_its_text_changes(cx: &mut TestAppContext) {
        cx.update(crate::init);
        let (answer, cx) = cx.add_window_view(|_, cx| Answer {
            state: cx.new(|cx| TextViewState::markdown("Call `foo` now.", cx)),
            width: px(300.),
        });
        cx.run_until_parked();
        draw(cx);
        let before = layouts();

        answer.update(cx, |answer, cx| {
            answer.state.update(cx, |state, cx| {
                state.set_text("Call `foo` and `bar` now.", cx);
            })
        });
        cx.run_until_parked();
        draw(cx);

        assert!(layouts() > before, "a new text has a new layout");
    }
}

#[test]
fn atomic_objects_wrap_and_share_a_baseline_at_multiple_font_sizes() {
    use super::super::inline::test_draw::in_prepaint;
    use super::super::inline::test_fonts::{BODY, WideMonoTextSystem};
    use gpui::TestApp;
    let mut app = TestApp::with_text_system(Arc::new(WideMonoTextSystem));
    in_prepaint(&mut app, |window, cx| {
        for scale in [1., 1.5, 2.] {
            let style = TextStyle {
                font_family: BODY.into(),
                font_size: px(16. * scale).into(),
                ..Default::default()
            };
            let items = vec![
                MeasureItem::Text {
                    text: "中文 ".into(),
                    links: vec![],
                    highlights: vec![],
                },
                MeasureItem::Object {
                    text: "x²".into(),
                    id: 0,
                    renderer: Arc::new(|_, _, _| None),
                    style: Default::default(),
                },
                MeasureItem::Object {
                    text: "y²".into(),
                    id: 1,
                    renderer: Arc::new(|_, _, _| None),
                    style: Default::default(),
                },
                MeasureItem::Text {
                    text: " English".into(),
                    links: vec![],
                    highlights: vec![],
                },
            ];
            for width in [1., 30., 80., 500.] {
                let layout = layout_flow(
                    &items,
                    &[None, None, None, None],
                    &style,
                    Some(px(width)),
                    window,
                    cx,
                );
                let objects: Vec<_> = layout
                    .fragments
                    .iter()
                    .filter_map(|fragment| match fragment {
                        PositionedFragment::Object { origin, object, .. } => Some((origin, object)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(objects.len(), 2);
                for (origin, object) in &objects {
                    assert!(object.metrics.size.width <= px(width));
                    assert!(origin.y >= px(0.));
                    assert!(origin.y + object.metrics.size.height <= layout.size.height);
                }
                if width == 500. {
                    assert_eq!(
                        objects[0].0.y + objects[0].1.metrics.baseline,
                        objects[1].0.y + objects[1].1.metrics.baseline
                    );
                }
            }
        }
    });
}

#[test]
fn inline_image_without_explicit_size_scales_intrinsic_ratio_to_line_height() {
    let line_height = px(20.);
    let intrinsic_size = size(px(160.), px(40.));

    let measured = inline_image_size_for_line(Some(intrinsic_size), line_height);

    assert_eq!(measured, size(px(60.), px(15.)));
}

#[test]
fn inline_image_without_intrinsic_size_uses_compact_square_fallback() {
    let measured = inline_image_size_for_line(None, px(20.));

    assert_eq!(measured, size(px(15.), px(15.)));
}

/// Line breaking must see the width of an inline code span in its own
/// family. With a body-font-only wrapper the span below is measured at
/// half its shaped width, the line is kept whole, and the flow reports a
/// width past `wrap_width`.
#[test]
fn inline_code_near_the_wrap_width_does_not_overflow_the_flow() {
    use super::super::inline::test_fonts::{BODY, MONO, WideMonoTextSystem};
    use gpui::{Empty, HighlightStyle, TestApp};

    let mut app = TestApp::with_text_system(Arc::new(WideMonoTextSystem));
    let mut window = app.open_window(|_, _| Empty);

    let font_size = px(10.);
    let text_style = TextStyle {
        font_family: SharedString::from(BODY),
        font_size: AbsoluteLength::Pixels(font_size),
        ..Default::default()
    };
    let lead = SharedString::from("See ");
    let tail_text = " with code_span_here end";
    let code = tail_text.find("code_span_here").unwrap();
    let code_range = code..code + "code_span_here".len();
    let code_highlight = InlineHighlight {
        style: HighlightStyle::default(),
        font_family: Some(SharedString::from(MONO)),
        font_size_scale: None,
    };
    let items = vec![
        MeasureItem::Text {
            text: lead.clone(),
            links: vec![],
            highlights: vec![],
        },
        MeasureItem::Image {
            source: SharedUri::from("https://example.com/badge.png").into(),
            width: None,
            height: None,
        },
        MeasureItem::Text {
            text: SharedString::from(tail_text),
            links: vec![],
            highlights: vec![(code_range.clone(), code_highlight)],
        },
    ];
    let image_size = size(px(10.), px(10.));
    let image_sizes = vec![None, Some(image_size), None];
    // Body text, the image and the mono span fill the wrap width exactly;
    // the trailing "end" only fits if the span is under-measured.
    let wrap_width = WideMonoTextSystem::width_of("See  with  ", BODY, font_size)
        + image_size.width
        + WideMonoTextSystem::width_of("code_span_here", MONO, font_size);

    let layout = window.update(|_, window, cx| {
        layout_flow(
            &items,
            &image_sizes,
            &text_style,
            Some(wrap_width),
            window,
            cx,
        )
    });

    assert!(
        layout.size.width <= wrap_width,
        "flow width {:?} exceeds wrap width {:?}",
        layout.size.width,
        wrap_width
    );
    let mono_fragment_width = layout
        .fragments
        .iter()
        .find_map(|fragment| match fragment {
            PositionedFragment::Text { text, size, .. } if text.contains("code_span_here") => {
                Some(size.width)
            }
            _ => None,
        })
        .expect("the code span is laid out as a text fragment");
    assert!(
        mono_fragment_width >= WideMonoTextSystem::width_of("code_span_here", MONO, font_size),
        "the code span fragment is shaped in the mono family"
    );
    // The image sits vertically centred in its line, so line membership is
    // read off the text fragments only.
    let text_lines = layout
        .fragments
        .iter()
        .filter_map(|fragment| match fragment {
            PositionedFragment::Text { text, origin, .. } => Some((text.trim(), origin.y)),
            PositionedFragment::Image { .. } | PositionedFragment::Object { .. } => None,
        })
        .collect::<Vec<_>>();
    let first_y = text_lines[0].1;
    assert!(
        text_lines
            .iter()
            .any(|(text, y)| text.contains("code_span_here") && *y == first_y),
        "the span stays on the first line: {text_lines:?}"
    );
    assert!(
        text_lines
            .iter()
            .any(|(text, y)| *text == "end" && *y > first_y),
        "the trailing word wraps to a second line: {text_lines:?}"
    );
}
#[test]
fn long_inline_code_wraps_in_mixed_flow() {
    use super::super::inline::test_fonts::{BODY, MONO, WideMonoTextSystem};
    use gpui::{Empty, TestApp};
    let mut app = TestApp::with_text_system(Arc::new(WideMonoTextSystem));
    let mut window = app.open_window(|_, _| Empty);
    let style = TextStyle {
        font_family: BODY.into(),
        font_size: AbsoluteLength::Pixels(px(10.)),
        ..Default::default()
    };
    for text in [
        "one two three four five six",
        "very_long_unbroken_identifier",
        "你好世界你好世界你好世界",
        "e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}e\u{301}",
    ] {
        let items = vec![
            MeasureItem::Image {
                source: SharedUri::from("https://example.com/icon.png").into(),
                width: None,
                height: None,
            },
            MeasureItem::Text {
                text: text.into(),
                links: vec![],
                highlights: vec![(
                    0..text.len(),
                    InlineHighlight {
                        font_family: Some(MONO.into()),
                        ..Default::default()
                    },
                )],
            },
        ];
        let image_sizes = vec![Some(size(px(10.), px(10.))), None];
        let layout = window.update(|_, window, cx| {
            layout_flow(&items, &image_sizes, &style, Some(px(100.)), window, cx)
        });
        assert!(layout.size.width <= px(100.), "{text:?}: {:?}", layout.size);
        let reconstructed: String = layout
            .fragments
            .iter()
            .filter_map(|fragment| match fragment {
                PositionedFragment::Text { text, .. } => Some(text.as_ref()),
                _ => None,
            })
            .collect();
        assert_eq!(reconstructed, text);
    }
}

#[test]
fn inline_code_line_is_as_tall_as_a_plain_line_when_glyphs_overflow_it() {
    use super::super::inline::test_fonts::{BODY, MONO, WideMonoTextSystem};
    use gpui::{Empty, TestApp};

    let mut app = TestApp::with_text_system(Arc::new(WideMonoTextSystem));
    let mut window = app.open_window(|_, _| Empty);
    let style = TextStyle {
        font_family: BODY.into(),
        font_size: AbsoluteLength::Pixels(px(40.)),
        line_height: px(30.).into(),
        ..Default::default()
    };
    let items = vec![MeasureItem::Text {
        text: "a code z".into(),
        links: vec![],
        highlights: vec![(
            2..6,
            InlineHighlight {
                font_family: Some(MONO.into()),
                font_size_scale: Some(0.875),
                ..Default::default()
            },
        )],
    }];
    // The 40px glyphs are taller than the 30px line. A plain text line
    // keeps the line height and lets them overflow, so a line with
    // inline code must not grow to fit them.
    window.update(|_, window, cx| {
        let layout = layout_flow(&items, &[None], &style, None, window, cx);
        assert_eq!(layout.size.height, window.pixel_snap(px(30.)));
    });
}

#[test]
fn inline_code_size_is_relative_and_uses_the_native_body_baseline() {
    use super::super::inline::test_fonts::{BODY, MONO, WideMonoTextSystem};
    use gpui::{Empty, TestApp};

    let mut app = TestApp::with_text_system(Arc::new(WideMonoTextSystem));
    let mut window = app.open_window(|_, _| Empty);
    // These are the 16px body size and the example-markdown preview's
    // 1.25x/1.5x inherited text-size zooms.
    for body_size in [16., 20., 24.] {
        let style = TextStyle {
            font_family: BODY.into(),
            font_size: AbsoluteLength::Pixels(px(body_size)),
            ..Default::default()
        };
        let items = vec![MeasureItem::Text {
            text: "a code z".into(),
            links: vec![],
            highlights: vec![(
                2..6,
                InlineHighlight {
                    font_family: Some(MONO.into()),
                    font_size_scale: Some(0.875),
                    ..Default::default()
                },
            )],
        }];
        window.update(|_, window, cx| {
            let layout = layout_flow(&items, &[None], &style, None, window, cx);
            let text_fragments = layout
                .fragments
                .iter()
                .filter_map(|fragment| match fragment {
                    PositionedFragment::Text {
                        text,
                        font_size,
                        origin,
                        size,
                        ..
                    } => Some((text.as_ref(), *font_size, origin.y, *size)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(text_fragments.len(), 3);
            assert_eq!(text_fragments[0].1, px(body_size));
            assert_eq!(text_fragments[1].0, "code");
            assert_eq!(text_fragments[1].1, px(body_size * 0.875));
            // The code run's box stays inside the line, so whatever it
            // paints over its box cannot reach a neighboring line.
            assert!(text_fragments[1].2 >= Pixels::ZERO);
            assert!(text_fragments[1].2 + text_fragments[1].3.height <= layout.size.height);
            assert_eq!(
                text_fragments[1].3.width,
                WideMonoTextSystem::width_of("code", MONO, px(body_size * 0.875))
                    + px(INLINE_CODE_PADDING * 2.)
            );

            // GPUI paints shaped lines with positive `LineLayout::descent`.
            // Derive the ordinary body glyph baseline directly from that
            // native-compatible shaped line, rather than `baseline_offset`,
            // whose FontMetrics descent is intentionally signed.
            let body_runs = text_runs(1, &style, &[]);
            let body_line = shape_line("a".into(), px(body_size), &body_runs, window);
            let body_line_height = plain_line_height(&style, window.rem_size(), window);
            let plain_body_baseline =
                (body_line_height - body_line.ascent - body_line.descent) / 2. + body_line.ascent;
            // The smaller code run fits inside the body line, so the
            // line must be exactly as tall as a plain one.
            assert_eq!(
                layout.size.height, body_line_height,
                "{body_size}px line height"
            );
            let mut painted_glyph_baseline = |fragment: &(&str, Pixels, Pixels, Size<Pixels>)| {
                let runs = if fragment.0 == "code" {
                    text_runs(
                        fragment.0.len(),
                        &style,
                        &[(
                            0..fragment.0.len(),
                            InlineHighlight {
                                font_family: Some(MONO.into()),
                                font_size_scale: Some(0.875),
                                ..Default::default()
                            },
                        )],
                    )
                } else {
                    text_runs(fragment.0.len(), &style, &[])
                };
                let shaped = shape_line(fragment.0.into(), fragment.1, &runs, window);
                fragment.2
                    + (fragment.3.height - shaped.ascent - shaped.descent) / 2.
                    + shaped.ascent
            };

            // `origin` is passed unchanged to the positioned Inline, so this
            // checks the first body glyph's painted row position, not only
            // the enclosing paragraph height. It must agree with a normal
            // body line and with the adjacent inline-code glyph baseline.
            assert_eq!(
                text_fragments[0].2,
                Pixels::ZERO,
                "{body_size}px body origin"
            );
            assert_eq!(
                painted_glyph_baseline(&text_fragments[0]),
                plain_body_baseline,
                "{body_size}px body glyph baseline"
            );
            assert_eq!(
                painted_glyph_baseline(&text_fragments[1]),
                plain_body_baseline,
                "{body_size}px code glyph baseline"
            );
        });
    }
}
