// Nocterm: share text measurement between layout-tree and positioned leaves.
use super::{TextLayout, TextLayoutInner};
use crate::{
    App, AvailableSpace, Pixels, SharedString, Size, TextOverflow, TextRun, TruncateFrom,
    WhiteSpace, Window,
};
use gpui_util::ResultExt;
use std::borrow::Cow;

pub(super) fn measurer(
    element_state: TextLayout,
    text: SharedString,
    runs: Option<Vec<TextRun>>,
    window: &Window,
) -> impl Fn(Size<Option<Pixels>>, Size<AvailableSpace>, &mut Window, &mut App) -> Size<Pixels> + use<>
{
    let text_style = window.text_style();
    let font_size = text_style.font_size.to_pixels(window.rem_size());
    let line_height = window.pixel_snap(
        text_style
            .line_height
            .to_pixels(font_size.into(), window.rem_size()),
    );

    let runs = if let Some(runs) = runs {
        runs
    } else {
        vec![text_style.to_run(text.len())]
    };

    move |known_dimensions, available_space, window, cx| {
        let wrap_width = if text_style.white_space == WhiteSpace::Normal {
            known_dimensions.width.or(match available_space.width {
                crate::AvailableSpace::Definite(x) => Some(x),
                _ => None,
            })
        } else {
            None
        };

        let (truncate_width, truncation_affix, truncate_from) =
            if let Some(text_overflow) = text_style.text_overflow.clone() {
                let width = known_dimensions.width.or(match available_space.width {
                    crate::AvailableSpace::Definite(x) => match text_style.line_clamp {
                        Some(max_lines) => Some(x * max_lines),
                        None => Some(x),
                    },
                    _ => None,
                });

                match text_overflow {
                    TextOverflow::Truncate(s) => (width, s, TruncateFrom::End),
                    TextOverflow::TruncateStart(s) => (width, s, TruncateFrom::Start),
                    TextOverflow::TruncateMiddle(s) => (width, s, TruncateFrom::Middle),
                }
            } else {
                (None, "".into(), TruncateFrom::End)
            };

        // Only use cached layout if:
        // 1. We have a cached size
        // 2. wrap_width matches (or both are None)
        // 3. truncate_width is None (if truncate_width is Some, we need to re-layout
        //    because the previous layout may have been computed without truncation)
        // 4. the cached layout was not truncated (a truncated layout answers an
        //    unconstrained probe with the truncated size, which poisons intrinsic
        //    sizing with whatever width some earlier measure pass happened to use)
        if let Some(text_layout) = element_state.0.borrow().as_ref()
            && let Some(size) = text_layout.size
            && (wrap_width.is_none() || wrap_width == text_layout.wrap_width)
            && truncate_width.is_none()
            && text_layout.truncate_width.is_none()
        {
            return size;
        }

        let (text, runs) = if let Some(truncate_width) = truncate_width {
            if let Some(max_lines) = text_style.line_clamp
                && let Some(wrap_width) = wrap_width
            {
                cx.text_system()
                    .line_wrapper(text_style.font(), font_size)
                    .truncate_wrapped_line(
                        text.clone(),
                        wrap_width,
                        max_lines,
                        &truncation_affix,
                        &runs,
                        truncate_from,
                    )
            } else if let Some(unclipped) = window
                .text_system()
                .shape_text(text.clone(), font_size, &runs, None, None)
                .log_err()
                && unclipped
                    .iter()
                    .all(|line| line.size(line_height).width <= truncate_width)
            {
                // The truncation decision below sums per-character advances,
                // which overestimates the shaped width (no kerning), truncating
                // text that fits exactly in its measured width. Skip truncation
                // whenever the honestly-shaped text fits; the shaping result
                // comes from the line layout cache when the same text was
                // already measured untruncated this frame.
                (text.clone(), Cow::Borrowed(&*runs))
            } else {
                cx.text_system()
                    .line_wrapper(text_style.font(), font_size)
                    .truncate_line(
                        text.clone(),
                        truncate_width,
                        &truncation_affix,
                        &runs,
                        truncate_from,
                    )
            }
        } else {
            (text.clone(), Cow::Borrowed(&*runs))
        };
        let len = text.len();

        let Some(lines) = window
            .text_system()
            .shape_text(
                text,
                font_size,
                &runs,
                wrap_width,            // Wrap if we know the width.
                text_style.line_clamp, // Limit the number of lines if line_clamp is set.
            )
            .log_err()
        else {
            element_state.0.borrow_mut().replace(TextLayoutInner {
                lines: Default::default(),
                len: 0,
                line_height,
                wrap_width,
                truncate_width,
                size: Some(Size::default()),
                bounds: None,
            });
            return Size::default();
        };

        let mut size: Size<Pixels> = Size::default();
        for line in &lines {
            let line_size = line.size(line_height);
            size.height += line_size.height;
            size.width = size.width.max(line_size.width).ceil();
        }

        element_state.0.borrow_mut().replace(TextLayoutInner {
            lines,
            len,
            line_height,
            wrap_width,
            truncate_width,
            size: Some(size),
            bounds: None,
        });

        size
    }
}
