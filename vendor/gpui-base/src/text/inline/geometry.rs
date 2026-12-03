use gpui::{Bounds, Half, Pixels, Point, TextAlign, TextLayout};
use std::ops::Range;

use crate::text::{TextViewMultiClickKind, selection::word_range_at};

/// Where one glyph of laid-out text paints: its row, and its horizontal
/// extent past the text's origin, alignment applied. `text` is the byte range
/// of the text it draws.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GlyphBox {
    pub(super) text: Range<usize>,
    pub(super) row: usize,
    pub(super) left: Pixels,
    pub(super) right: Pixels,
}

/// The glyphs of `text_layout`, sorted by the text they draw, each placed
/// the way GPUI paints it: every row aligned in `align_width` by `align`,
/// and a glyph reaching to the next one on its row, or to the row's end.
///
/// Glyphs are read in the order they paint, so right-to-left text, whose
/// glyphs paint in the reverse order of its text, is placed as it shows.
pub(super) fn glyph_boxes(
    text_layout: &TextLayout,
    align: TextAlign,
    align_width: Pixels,
) -> Vec<GlyphBox> {
    let mut boxes = Vec::new();
    let mut row = 0;
    let mut line_start = 0;
    for line in text_layout.line_layouts() {
        let layout = &line.unwrapped_layout;
        let glyphs = layout
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .collect::<Vec<_>>();
        // Each row starts at a wrap boundary glyph, and ends where the next
        // row starts, or at the end of the line.
        let run_offsets = layout
            .runs
            .iter()
            .scan(0, |offset, run| {
                let start = *offset;
                *offset += run.glyphs.len();
                Some(start)
            })
            .collect::<Vec<_>>();
        let row_starts = line
            .wrap_boundaries
            .iter()
            .map(|boundary| run_offsets[boundary.run_ix] + boundary.glyph_ix)
            .collect::<Vec<_>>();
        let line_boxes = boxes.len();
        let mut from = 0;
        for (row_in_line, to) in row_starts.iter().copied().chain([glyphs.len()]).enumerate() {
            let start_x = if row_in_line == 0 {
                Pixels::ZERO
            } else {
                glyphs[from].position.x
            };
            let end_x = glyphs
                .get(to)
                .map_or(layout.width, |glyph| glyph.position.x);
            let shift = aligned_row_left(align, align_width, end_x - start_x) - start_x;
            for ix in from..to {
                let glyph = glyphs[ix];
                let right = if ix + 1 < to {
                    glyphs[ix + 1].position.x
                } else {
                    end_x
                };
                boxes.push(GlyphBox {
                    text: line_start + glyph.index..line_start + glyph.index,
                    row: row + row_in_line,
                    left: shift + glyph.position.x,
                    right: shift + right,
                });
            }
            from = to;
        }

        // A glyph draws its text up to where the next glyph's text starts.
        let line_boxes = &mut boxes[line_boxes..];
        line_boxes.sort_by_key(|glyph| glyph.text.start);
        let line_end = line_start + line.len();
        for ix in 0..line_boxes.len() {
            let start = line_boxes[ix].text.start;
            line_boxes[ix].text.end = line_boxes[ix + 1..]
                .iter()
                .map(|glyph| glyph.text.start)
                .find(|next| *next > start)
                .unwrap_or(line_end);
        }

        row += line.wrap_boundaries.len() + 1;
        line_start = line_end + 1;
    }
    boxes
}

pub(super) fn aligned_row_left(align: TextAlign, align_width: Pixels, width: Pixels) -> Pixels {
    match align {
        TextAlign::Left => Pixels::ZERO,
        TextAlign::Center => (align_width - width) / 2.,
        TextAlign::Right => align_width - width,
    }
}

/// The boxes behind the text of `range`, as a row and the horizontal extent
/// on it, from `glyphs` sorted by the text they draw: every glyph drawing
/// some of that text, joined where they touch on a row.
pub(super) fn range_boxes(
    glyphs: &[GlyphBox],
    range: Range<usize>,
) -> Vec<(usize, Pixels, Pixels)> {
    let first = glyphs.partition_point(|glyph| glyph.text.end <= range.start);
    let mut hits = glyphs[first..]
        .iter()
        .take_while(|glyph| glyph.text.start < range.end)
        .map(|glyph| (glyph.row, glyph.left, glyph.right))
        .collect::<Vec<_>>();
    hits.sort_by(|a, b| {
        (a.0, a.1)
            .partial_cmp(&(b.0, b.1))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut boxes: Vec<(usize, Pixels, Pixels)> = Vec::with_capacity(hits.len());
    for (row, left, right) in hits {
        match boxes.last_mut() {
            Some(last) if last.0 == row && left <= last.2 => last.2 = last.2.max(right),
            _ => boxes.push((row, left, right)),
        }
    }
    boxes
}

/// Check if a `pos` is within a `bounds`, considering multi-line selections.
pub(in crate::text) fn point_in_text_selection(
    pos: Point<Pixels>,
    char_width: Pixels,
    selection_start: Point<Pixels>,
    selection_end: Point<Pixels>,
    line_height: Pixels,
) -> bool {
    let point_in_line = |point: Point<Pixels>| point.y >= pos.y && point.y < pos.y + line_height;
    let top = selection_start.y.min(selection_end.y);
    let bottom = selection_start.y.max(selection_end.y);
    let x = pos.x + char_width.half();

    // Out of the vertical bounds
    if pos.y + line_height <= top || pos.y > bottom {
        return false;
    }

    // Treat the selection as single-line when both drag points fall within the
    // same rendered line, even if their y coordinates differ inside that line.
    if point_in_line(selection_start) && point_in_line(selection_end) {
        let left = selection_start.x.min(selection_end.x);
        let right = selection_start.x.max(selection_end.x);
        return x >= left && x <= right;
    }

    let (top_point, bottom_point) = if selection_start.y < selection_end.y {
        (selection_start, selection_end)
    } else {
        (selection_end, selection_start)
    };
    let is_top_line = point_in_line(top_point);
    let is_bottom_line = point_in_line(bottom_point);

    if is_top_line {
        return x >= top_point.x;
    } else if is_bottom_line {
        return x <= bottom_point.x;
    } else {
        return true;
    }
}

pub(super) fn selection_for_multi_click(
    text: &str,
    text_layout: &TextLayout,
    bounds: Bounds<Pixels>,
    pos: Point<Pixels>,
    kind: TextViewMultiClickKind,
) -> Option<std::ops::Range<usize>> {
    if !bounds.contains(&pos) {
        return None;
    }

    let offset = text_layout.index_for_position(pos).ok()?;

    match kind {
        TextViewMultiClickKind::Word => word_range_at(text, offset),
        // Known limitation: a paragraph maps to a single Inline run here. When a
        // paragraph embeds an inline image it is split into multiple Inline runs,
        // so triple-click only selects the run on the clicked side of the image.
        TextViewMultiClickKind::Paragraph | TextViewMultiClickKind::Line => {
            (!text.is_empty()).then_some(0..text.len())
        }
    }
}
