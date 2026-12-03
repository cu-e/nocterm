use super::*;
use super::{
    test_draw::in_prepaint,
    test_fonts::{BODY, WideMonoTextSystem},
};
use gpui::{AvailableSpace, TestApp, size};

/// The character walk this replaced, kept as the oracle: one box per
/// character from `position_for_index`, unioned per row.
fn by_character(
    text: &str,
    text_layout: &TextLayout,
    line_height: Pixels,
    mask_bounds: Bounds<Pixels>,
) -> Vec<Bounds<Pixels>> {
    let mut line_bounds = Vec::new();
    let mut current_line_y = None;
    let mut current_bounds: Option<Bounds<Pixels>> = None;
    let mut offset = 0;
    for c in text.chars() {
        let next_offset = offset + c.len_utf8();
        let Some(pos) = text_layout.position_for_index(offset) else {
            offset = next_offset;
            continue;
        };
        let mut char_width = line_height.half();
        if let Some(next_pos) = text_layout.position_for_index(next_offset)
            && next_pos.y == pos.y
        {
            char_width = next_pos.x - pos.x;
        }
        let bounds = Bounds::from_corners(pos, point(pos.x + char_width, pos.y + line_height))
            .intersect(&mask_bounds);
        if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
            if current_line_y == Some(pos.y) {
                if let Some(current) = current_bounds.as_mut() {
                    *current = current.union(&bounds);
                }
            } else {
                if let Some(current) = current_bounds.take() {
                    line_bounds.push(current);
                }
                current_line_y = Some(pos.y);
                current_bounds = Some(bounds);
            }
        }
        offset = next_offset;
    }
    if let Some(current) = current_bounds {
        line_bounds.push(current);
    }
    line_bounds
}

#[test]
fn row_walk_matches_the_character_walk() {
    let mut app = TestApp::with_text_system(Arc::new(WideMonoTextSystem));
    in_prepaint(&mut app, |window, cx| {
        let style = TextStyle {
            font_family: BODY.into(),
            font_size: px(16.).into(),
            ..Default::default()
        };
        let origin = point(px(7.), px(11.));
        let mask = Bounds::new(point(px(0.), px(0.)), size(px(1000.), px(1000.)));
        let clipped = Bounds::new(point(px(20.), px(30.)), size(px(50.), px(60.)));
        for text in [
            "",
            "one row",
            "a long paragraph that wraps onto several rows of eight pixel glyphs",
            "first line\nsecond line that also wraps around\n\nfourth",
            "中文与 English 混排的一段文字也会换行",
            "trailing newline\n",
        ] {
            for wrap_width in [40., 100., 1000.] {
                let runs = text_runs(text.len(), &style, &[]);
                let styled = StyledText::new(SharedString::from(text.to_string())).with_runs(runs);
                let layout = styled.layout().clone();
                let mut element = styled.into_any_element();
                element.layout_as_root(
                    size(
                        AvailableSpace::Definite(px(wrap_width)),
                        AvailableSpace::MinContent,
                    ),
                    window,
                    cx,
                );
                element.prepaint_at(origin, window, cx);
                let line_height = layout.line_height();
                let full = Inline::text_line_bounds(&layout, line_height, mask);
                for mask in [
                    mask,
                    clipped,
                    Bounds::new(
                        point(origin.x, origin.y + line_height),
                        size(px(100.), line_height),
                    ),
                    Bounds::new(
                        point(origin.x, layout.bounds().bottom()),
                        size(px(100.), line_height),
                    ),
                ] {
                    let expected = by_character(text, &layout, line_height, mask);
                    let actual = Inline::text_line_bounds(&layout, line_height, mask);
                    let clipped_full: Vec<_> = full
                        .iter()
                        .map(|bounds| bounds.intersect(&mask))
                        .filter(|bounds| bounds.size.width > px(0.) && bounds.size.height > px(0.))
                        .collect();
                    assert_eq!(actual, clipped_full);
                    let context = format!("{text:?} at {wrap_width}px in {mask:?}");
                    // The character walk placed a wrapped row's first
                    // character at the end of the row before it: that row's
                    // box started one glyph in, and a row holding only that
                    // one glyph had no box at all. The row walk covers every
                    // row from its start, so it may see more rows, never
                    // fewer, and agrees on every row the walk could see.
                    assert!(
                        actual.len() >= expected.len(),
                        "rows of {context}: {} < {}",
                        actual.len(),
                        expected.len()
                    );
                    for (row, expected) in expected.iter().enumerate() {
                        let actual = actual
                            .iter()
                            .find(|actual| actual.top() == expected.top())
                            .unwrap_or_else(|| panic!("row {row} of {context} is missing"));
                        assert_eq!(actual.bottom(), expected.bottom(), "row {row} of {context}");
                        assert_eq!(actual.right(), expected.right(), "row {row} of {context}");
                        assert!(
                            actual.left() <= expected.left(),
                            "row {row} of {context} starts at {:?}, after {:?}",
                            actual.left(),
                            expected.left()
                        );
                    }
                    for actual in &actual {
                        assert_eq!(
                            actual.left(),
                            origin.x.max(mask.left()),
                            "left of {context}"
                        );
                    }
                }
            }
        }
    });
}
