use super::{InlineHighlight, fade_highlights};
use gpui::HighlightStyle;

#[test]
fn fades_text_and_background_only_inside_the_range() {
    let code = InlineHighlight::from(HighlightStyle {
        background_color: Some(gpui::red()),
        ..Default::default()
    });
    let combined = fade_highlights(vec![(0..4, code)], &[(2..6, 0.5)]);

    let ranges: Vec<_> = combined.iter().map(|(range, _)| range.clone()).collect();
    assert_eq!(ranges, vec![0..2, 2..4, 4..6]);

    let (_, untouched) = &combined[0];
    assert_eq!(untouched.style.fade_out, None);
    assert_eq!(untouched.style.background_color.unwrap().a, 1.0);

    let (_, faded_code) = &combined[1];
    assert_eq!(faded_code.style.fade_out, Some(0.5));
    assert_eq!(faded_code.style.background_color.unwrap().a, 0.5);

    let (_, faded_text) = &combined[2];
    assert_eq!(faded_text.style.fade_out, Some(0.5));
    assert!(faded_text.style.background_color.is_none());
}

#[test]
fn no_fades_leave_highlights_untouched() {
    let bold = InlineHighlight::from(HighlightStyle {
        font_weight: Some(gpui::FontWeight::BOLD),
        ..Default::default()
    });
    let highlights = vec![(1..3, bold)];
    assert_eq!(fade_highlights(highlights.clone(), &[]), highlights);
}
