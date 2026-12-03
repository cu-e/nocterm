// Nocterm modifications, licensed under the upstream Apache-2.0 license.

use gpui::{HighlightStyle, SharedString, TextRun, TextStyle};
use smallvec::SmallVec;
use std::{mem, ops::Range};

/// The style applied to one range of inline text.
///
/// A [`HighlightStyle`] carries no font family, so the family an inline code
/// span is set in rides beside it; `None` keeps the family of the enclosing
/// text style.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::text) struct InlineHighlight {
    pub(in crate::text) style: HighlightStyle,
    pub(in crate::text) font_family: Option<SharedString>,
    pub(in crate::text) font_size_scale: Option<f32>,
}

impl InlineHighlight {
    /// Layers `other` over `self`, the way [`HighlightStyle::highlight`] does.
    fn highlight(mut self, other: &InlineHighlight) -> Self {
        self.style = self.style.highlight(other.style);
        if other.font_family.is_some() {
            self.font_family = other.font_family.clone();
        }
        if other.font_size_scale.is_some() {
            self.font_size_scale = other.font_size_scale;
        }
        self
    }
}

impl From<HighlightStyle> for InlineHighlight {
    fn from(style: HighlightStyle) -> Self {
        Self {
            style,
            font_family: None,
            font_size_scale: None,
        }
    }
}

/// Merges two highlight lists over one text into non-overlapping ranges,
/// cutting at every endpoint of every input range. Same sweep as
/// [`gpui::combine_highlights`], for [`InlineHighlight`] payloads.
pub(super) fn combine_highlights(
    a: impl IntoIterator<Item = (Range<usize>, InlineHighlight)>,
    b: impl IntoIterator<Item = (Range<usize>, InlineHighlight)>,
) -> Vec<(Range<usize>, InlineHighlight)> {
    let mut endpoints = Vec::new();
    let mut highlights = Vec::new();
    for (range, highlight) in a.into_iter().chain(b) {
        if !range.is_empty() {
            let id = highlights.len();
            endpoints.push((range.start, id, true));
            endpoints.push((range.end, id, false));
            highlights.push(highlight);
        }
    }
    endpoints.sort_unstable_by_key(|(position, _, _)| *position);

    let mut combined = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    let mut ix = 0;
    for (position, id, is_start) in endpoints {
        if position > ix && !active.is_empty() {
            let style = active.iter().fold(InlineHighlight::default(), |acc, id| {
                acc.highlight(&highlights[*id])
            });
            combined.push((ix..position, style));
        }
        ix = position;
        if is_start {
            active.push(id);
        } else {
            active.retain(|active_id| *active_id != id);
        }
    }
    combined
}

// Nocterm: adjacent inline children usually contribute zero or one mark.
// Sweep only when marks overlap, so long paragraphs do not rebuild every
// earlier highlight while visiting each unstyled or singly styled child.
pub(in crate::text) fn append_node_highlights(
    highlights: &mut Vec<(Range<usize>, InlineHighlight)>,
    mut node: SmallVec<[(Range<usize>, InlineHighlight); 2]>,
) {
    node.retain(|(span, _)| span.start < span.end);
    let Some((first, _)) = node.first() else {
        return;
    };
    if highlights
        .last()
        .is_none_or(|(last, _)| last.end <= first.start)
        && node.windows(2).all(|pair| pair[0].0.end <= pair[1].0.start)
    {
        highlights.extend(node);
    } else {
        *highlights = combine_highlights(mem::take(highlights), node);
    }
}

/// Layers a streamed fade-in over `highlights`: text inside each fade range
/// loses that share of its color, and a highlight background fades with it so
/// an inline code chip does not appear before its text.
pub(in crate::text) fn fade_highlights(
    highlights: Vec<(Range<usize>, InlineHighlight)>,
    fades: &[(Range<usize>, f32)],
) -> Vec<(Range<usize>, InlineHighlight)> {
    if fades.is_empty() {
        return highlights;
    }
    let fade_highlights = fades.iter().map(|(range, fade_out)| {
        (
            range.clone(),
            InlineHighlight::from(HighlightStyle {
                fade_out: Some(*fade_out),
                ..Default::default()
            }),
        )
    });
    let mut combined = combine_highlights(highlights, fade_highlights);
    for (_, highlight) in &mut combined {
        if let Some(fade_out) = highlight.style.fade_out
            && let Some(background) = highlight.style.background_color.as_mut()
        {
            background.fade_out(fade_out);
        }
    }
    combined
}

/// Builds the [`TextRun`]s for `text_len` bytes of inline text: each
/// highlight refines `default_style` over its range, and a highlight that
/// names a font family shapes its run in that family.
pub(in crate::text) fn text_runs(
    text_len: usize,
    default_style: &TextStyle,
    highlights: &[(Range<usize>, InlineHighlight)],
) -> Vec<TextRun> {
    let mut runs = Vec::with_capacity(highlights.len() * 2 + 1);
    let mut ix = 0;
    for (range, highlight) in highlights {
        if ix < range.start {
            runs.push(default_style.clone().to_run(range.start - ix));
        }
        let mut run = default_style
            .clone()
            .highlight(highlight.style)
            .to_run(range.len());
        if let Some(family) = &highlight.font_family {
            run.font.family = family.clone();
        }
        runs.push(run);
        ix = range.end;
    }
    if ix < text_len {
        runs.push(default_style.to_run(text_len - ix));
    }
    runs
}

/// Splits text into contiguous ranges sharing one font size. GPUI runs can
/// vary the font but not its size, so each range needs its own shaped line.
pub(in crate::text) fn text_size_ranges(
    text_len: usize,
    highlights: &[(Range<usize>, InlineHighlight)],
) -> Vec<(Range<usize>, f32)> {
    text_size_ranges_in(0..text_len, highlights)
}

/// Selects highlights intersecting `span`. The input ranges are sorted and
/// disjoint, as produced by the inline highlight composition.
pub(in crate::text) fn highlights_in_range<'a>(
    highlights: &'a [(Range<usize>, InlineHighlight)],
    span: &Range<usize>,
) -> &'a [(Range<usize>, InlineHighlight)] {
    let first = highlights.partition_point(|(range, _)| range.end <= span.start);
    let remaining = &highlights[first..];
    let last = remaining.partition_point(|(range, _)| range.start < span.end);
    &remaining[..last]
}

/// Font-size segments clipped to an absolute byte range of the original text.
pub(in crate::text) fn text_size_ranges_in(
    span: Range<usize>,
    highlights: &[(Range<usize>, InlineHighlight)],
) -> Vec<(Range<usize>, f32)> {
    let mut ranges: Vec<(Range<usize>, f32)> = Vec::new();
    let mut push = |range: Range<usize>, scale: f32| {
        if range.is_empty() {
            return;
        }
        if let Some((last, last_scale)) = ranges.last_mut()
            && *last_scale == scale
            && last.end == range.start
        {
            last.end = range.end;
        } else {
            ranges.push((range, scale));
        }
    };
    let mut cursor = span.start;
    for (range, highlight) in highlights_in_range(highlights, &span) {
        let start = span.start.max(range.start);
        let end = span.end.min(range.end);
        push(cursor..start, 1.);
        push(start..end, highlight.font_size_scale.unwrap_or(1.));
        cursor = end;
    }
    push(cursor..span.end, 1.);
    ranges
}
