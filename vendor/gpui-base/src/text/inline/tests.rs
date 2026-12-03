use super::{
    InlineHighlight,
    geometry::{GlyphBox, aligned_row_left},
    highlights::combine_highlights,
    point_in_text_selection, range_boxes, text_runs,
};
use gpui::{FontWeight, HighlightStyle, SharedString, TextAlign, TextStyle, point, px};
use std::ops::Range;

fn mono(style: HighlightStyle) -> InlineHighlight {
    InlineHighlight {
        style,
        font_family: Some(SharedString::from("Mono")),
        font_size_scale: None,
    }
}

#[test]
fn text_runs_shape_a_code_highlight_in_its_font_family() {
    let style = TextStyle {
        font_family: SharedString::from("Body"),
        ..Default::default()
    };
    let highlights = vec![(4..8, mono(HighlightStyle::default()))];

    let runs = text_runs(12, &style, &highlights);

    let families = runs
        .iter()
        .map(|run| (run.len, run.font.family.as_ref()))
        .collect::<Vec<_>>();
    assert_eq!(families, vec![(4, "Body"), (4, "Mono"), (4, "Body")]);
}

#[test]
fn rows_align_the_way_gpui_paints_them() {
    let width = px(100.);
    assert_eq!(aligned_row_left(TextAlign::Left, width, px(40.)), px(0.));
    assert_eq!(aligned_row_left(TextAlign::Center, width, px(40.)), px(30.));
    assert_eq!(aligned_row_left(TextAlign::Right, width, px(40.)), px(60.));
}

fn glyph(text: Range<usize>, row: usize, left: f32, right: f32) -> GlyphBox {
    GlyphBox {
        text,
        row,
        left: px(left),
        right: px(right),
    }
}

#[test]
fn range_boxes_join_the_glyphs_of_a_range_on_each_row() {
    // "ab cd" wrapped after the space, glyphs 8px wide.
    let glyphs = [
        glyph(0..1, 0, 0., 8.),
        glyph(1..2, 0, 8., 16.),
        glyph(2..3, 0, 16., 24.),
        glyph(3..4, 1, 0., 8.),
        glyph(4..5, 1, 8., 16.),
    ];
    let boxes = |range| range_boxes(&glyphs, range);
    assert_eq!(boxes(1..2), [(0, px(8.), px(16.))]);
    assert_eq!(boxes(0..5), [(0, px(0.), px(24.)), (1, px(0.), px(16.))]);
    // Starting at the wrap paints the next row only.
    assert_eq!(boxes(3..5), [(1, px(0.), px(16.))]);
    assert!(boxes(2..2).is_empty());
}

#[test]
fn range_boxes_follow_right_to_left_glyphs() {
    // Three two-byte letters painted right to left: the first letter's
    // glyph is the rightmost.
    let glyphs = [
        glyph(0..2, 0, 16., 24.),
        glyph(2..4, 0, 8., 16.),
        glyph(4..6, 0, 0., 8.),
    ];
    assert_eq!(range_boxes(&glyphs, 0..2), [(0, px(16.), px(24.))]);
    assert_eq!(range_boxes(&glyphs, 2..6), [(0, px(0.), px(16.))]);
}

#[test]
fn range_boxes_cover_a_glyph_drawing_part_of_the_range() {
    // A ligature drawing "fi" in one glyph.
    let glyphs = [glyph(0..2, 0, 0., 10.), glyph(2..3, 0, 10., 15.)];
    assert_eq!(range_boxes(&glyphs, 1..2), [(0, px(0.), px(10.))]);
}

#[test]
fn combine_highlights_cuts_a_bold_span_at_the_code_boundary() {
    // `**bold `code`**`: the bold mark spans the code mark, so the
    // combined list carries the weight on both sides and the family on
    // the code side only.
    let bold = InlineHighlight::from(HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..Default::default()
    });
    let combined = combine_highlights(
        vec![(0..10, bold)],
        vec![(6..10, mono(HighlightStyle::default()))],
    );

    assert_eq!(combined.len(), 2);
    assert_eq!(combined[0].0, 0..6);
    assert_eq!(combined[0].1.style.font_weight, Some(FontWeight::BOLD));
    assert_eq!(combined[0].1.font_family, None);
    assert_eq!(combined[1].0, 6..10);
    assert_eq!(combined[1].1.style.font_weight, Some(FontWeight::BOLD));
    assert_eq!(combined[1].1.font_family.as_deref(), Some("Mono"));
}

#[test]
fn appending_child_marks_matches_the_sweep_for_gaps_and_nested_styles() {
    let bold = InlineHighlight::from(HighlightStyle {
        font_weight: Some(FontWeight::BOLD),
        ..Default::default()
    });
    let code = mono(HighlightStyle::default());
    let cases = [
        vec![(0..6, bold.clone())],
        vec![],
        vec![(8..8, code.clone()), (8..14, bold.clone())],
        vec![(18..22, code.clone()), (16..22, bold.clone())],
        vec![(22..23, code)],
    ];
    let mut old = Vec::new();
    let mut current = Vec::new();
    for child in cases {
        old = combine_highlights(old, child.clone());
        super::append_node_highlights(&mut current, child.into_iter().collect());
        assert_eq!(current, old);
    }
}

#[test]
#[ignore = "manual release benchmark for long formatted paragraphs"]
fn many_child_marks_benchmark() {
    let style = mono(HighlightStyle::default());
    let mut old = Vec::new();
    let previous = std::time::Instant::now();
    for index in 0..512 {
        let first = index * 4;
        old = combine_highlights(old, [(first..first + 2, style.clone())]);
    }
    let previous = previous.elapsed();
    let mut current = Vec::new();
    let optimized = std::time::Instant::now();
    for index in 0..512 {
        let first = index * 4;
        super::append_node_highlights(
            &mut current,
            [(first..first + 2, style.clone())].into_iter().collect(),
        );
    }
    let optimized = optimized.elapsed();
    assert_eq!(current, old);
    eprintln!("512 children: sweep {previous:?}, append {optimized:?}");
}

#[test]
fn test_point_in_text_selection() {
    let line_height = px(20.);
    let char_width = px(10.);
    let start = point(px(50.), px(50.));
    let end = point(px(150.), px(150.));

    // First line but haft line height, true
    // | p --------|
    // | selection |
    // |-----------|
    assert!(point_in_text_selection(
        point(px(50.), px(40.)),
        char_width,
        start,
        end,
        line_height
    ));

    // First line in selection, true
    // | p --------|
    // | selection |
    // |-----------|
    assert!(point_in_text_selection(
        point(px(50.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));
    // First line, but left out of selection, false
    // p |-----------|
    //   | selection |
    //   |-----------|
    assert!(!point_in_text_selection(
        point(px(40.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));
    // First line but right out of selection, true
    // |-----------| p
    // | selection |
    // |-----------|
    assert!(point_in_text_selection(
        point(px(160.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));

    // Middle line in selection, true
    // |-----------|
    // |     p     |
    // |-----------|
    assert!(point_in_text_selection(
        point(px(100.), px(70.)),
        char_width,
        start,
        end,
        line_height
    ));
    // Middle line, but left out of selection, true
    //   |-----------|
    // p | selection |
    //   |-----------|
    assert!(point_in_text_selection(
        point(px(40.), px(70.)),
        char_width,
        start,
        end,
        line_height
    ));
    // Middle line, but right out of selection, true
    // |-----------|
    // | selection | p
    // |-----------|
    assert!(point_in_text_selection(
        point(px(160.), px(70.)),
        char_width,
        start,
        end,
        line_height
    ));

    // Last line in selection, true
    // |-----------|
    // | selection |
    // |------- p -|
    assert!(point_in_text_selection(
        point(px(100.), px(140.)),
        char_width,
        start,
        end,
        line_height
    ));
    // Last line, but left out of selection, true
    //
    //   |-----------|
    //   | selection |
    // p |-----------|
    assert!(point_in_text_selection(
        point(px(40.), px(140.)),
        char_width,
        start,
        end,
        line_height
    ));
    // Last line, but right out of selection, false
    // |-----------|
    // | selection |
    // |-----------| p
    assert!(!point_in_text_selection(
        point(px(160.), px(140.)),
        char_width,
        start,
        end,
        line_height
    ));

    // Out of vertical bounds (top), false
    //       p
    // |-----------|
    // | selection |
    // |-----------|
    assert!(!point_in_text_selection(
        point(px(100.), px(20.)),
        char_width,
        start,
        end,
        line_height
    ));
    // Out of vertical bounds (bottom), false
    // |-----------|
    // | selection |
    // |-----------|
    //       p
    assert!(!point_in_text_selection(
        point(px(100.), px(160.)),
        char_width,
        start,
        end,
        line_height
    ));
}

#[test]
fn test_point_in_text_selection_reversed_drag_direction() {
    let line_height = px(20.);
    let char_width = px(10.);

    // Mouse down on lower line then drag upward to x=150.
    // Top line should follow current mouse x, bottom line should keep anchor x.
    let start = point(px(80.), px(150.));
    let end = point(px(150.), px(50.));

    // On top line, selection starts from top cursor x (150), so x=140 should be excluded.
    assert!(!point_in_text_selection(
        point(px(140.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));
    assert!(point_in_text_selection(
        point(px(150.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));

    // On bottom line, selection ends at anchor x (80), so x=90 should be excluded.
    assert!(point_in_text_selection(
        point(px(75.), px(140.)),
        char_width,
        start,
        end,
        line_height
    ));
    assert!(!point_in_text_selection(
        point(px(80.), px(140.)),
        char_width,
        start,
        end,
        line_height
    ));
}

#[test]
fn test_point_in_text_selection_same_visual_line_with_different_y() {
    let line_height = px(20.);
    let char_width = px(10.);
    let start = point(px(100.), px(55.));
    let end = point(px(60.), px(58.));

    assert!(!point_in_text_selection(
        point(px(40.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));
    assert!(point_in_text_selection(
        point(px(70.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));
    assert!(!point_in_text_selection(
        point(px(110.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));
}

#[test]
fn test_point_in_text_selection_same_visual_line_with_reversed_y() {
    let line_height = px(20.);
    let char_width = px(10.);
    let start = point(px(60.), px(58.));
    let end = point(px(100.), px(55.));

    assert!(!point_in_text_selection(
        point(px(40.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));
    assert!(point_in_text_selection(
        point(px(70.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));
    assert!(!point_in_text_selection(
        point(px(110.), px(50.)),
        char_width,
        start,
        end,
        line_height
    ));
}
