// Nocterm modifications, licensed under the upstream Apache-2.0 license.

use gpui::Corners;
use std::{
    ops::Range,
    rc::Rc,
    sync::{Arc, Mutex},
};

use gpui::{
    App, BorderStyle, Bounds, Edges, Element, ElementId, GlobalElementId, Half, Hitbox,
    HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, Pixels, Rems, SharedString,
    Style, StyledText, TextLayout, TextStyle, Window, point, px, quad, size,
};

mod geometry;
mod highlights;
mod pointer;
mod retained_layout;

pub(super) use geometry::point_in_text_selection;
use geometry::{glyph_boxes, range_boxes, selection_for_multi_click};
pub(super) use highlights::{
    InlineHighlight, append_node_highlights, fade_highlights, highlights_in_range, text_runs,
    text_size_ranges, text_size_ranges_in,
};
use pointer::InlinePointer;
use retained_layout::{RetainedLayout, has_retained_layout, retain_layout, take_retained_layout};

use crate::{
    GlobalState, input::Selection, text::TextViewMultiClickKind, text::node::LinkMark,
    text::range_highlight::RevealAt, text::state::LineSpan, text::text_view::LinkClickHandlerFn,
    text_selection::text_rows_extent,
};

/// Selectable inline text drawn by TextView and its code blocks.
pub(super) struct Inline {
    text: SharedString,
    links: Rc<Vec<(Range<usize>, LinkMark)>>,
    highlights: Vec<(Range<usize>, InlineHighlight)>,
    selection_bounds: Option<Bounds<Pixels>>,
    selection_source: Option<(Arc<Mutex<InlineState>>, Range<usize>)>,
    /// Range highlight backgrounds, painted behind the text.
    range_backgrounds: Vec<(Range<usize>, Hsla)>,
    /// The start of a pending reveal, when it is in this text.
    reveal: Option<RevealAt>,
    link_click_handler: Option<Arc<LinkClickHandlerFn>>,
    bottom_padding: Rems,
    /// Nocterm: only hold a layout while this element owns the shaped text.
    /// Prepaint returns it to the retained table; paint briefly takes it back.
    layout: Option<RetainedLayout>,

    state: Arc<Mutex<InlineState>>,
}

/// The inline text state, used RefCell to keep the selection state.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct InlineState {
    /// The text that actually rendering, matched with selection.
    pub(super) text: SharedString,
    pub(super) selection: Option<Selection>,
}

impl InlineState {
    /// Save actually rendered text for selected text to use.
    pub(crate) fn set_text(&mut self, text: SharedString) {
        self.text = text;
    }
}

impl Inline {
    /// Hands the shaped text to the next frame (see [`RetainedLayout`]).
    /// Called after prepaint, so an element that is laid out but never
    /// painted (scrolled out of view) keeps its layout too; paint takes it
    /// back for the duration of painting.
    ///
    /// When another element of the same state already handed one over this
    /// frame (the same document shown twice), this one keeps its own: the
    /// table holds one layout per state, and an element must never be left
    /// to paint without its shaped text.
    fn retain_styled_text(&mut self) {
        if has_retained_layout(&self.state) {
            return;
        }
        if let Some(layout) = self.layout.take() {
            retain_layout(&self.state, layout);
        }
    }

    pub(super) fn new(
        state: Arc<Mutex<InlineState>>,
        links: Vec<(Range<usize>, LinkMark)>,
        highlights: Vec<(Range<usize>, InlineHighlight)>,
        link_click_handler: Option<Arc<LinkClickHandlerFn>>,
    ) -> Self {
        let text = state
            .lock()
            .map(|state| state.text.clone())
            .unwrap_or_default();

        Self {
            links: Rc::new(links),
            highlights,
            text,
            selection_bounds: None,
            selection_source: None,
            range_backgrounds: Vec::new(),
            reveal: None,
            link_click_handler,
            bottom_padding: Rems::ZERO,
            layout: None,
            state,
        }
    }

    pub(super) fn selection_bounds(mut self, bounds: Bounds<Pixels>) -> Self {
        self.selection_bounds = Some(bounds);
        self
    }

    pub(super) fn selection_source(
        mut self,
        state: Arc<Mutex<InlineState>>,
        range: Range<usize>,
    ) -> Self {
        self.selection_source = Some((state, range));
        self
    }

    /// Paint `backgrounds` behind the text. They are not part of the text
    /// runs, so changing them does not shape the text again.
    pub(super) fn range_backgrounds(mut self, backgrounds: Vec<(Range<usize>, Hsla)>) -> Self {
        self.range_backgrounds = backgrounds;
        self
    }

    pub(super) fn bottom_padding(mut self, padding: Rems) -> Self {
        self.bottom_padding = padding;
        self
    }

    fn prepare_layout(&mut self, text_style: TextStyle) {
        let runs = text_runs(self.text.len(), &text_style, &self.highlights);

        // Reuse the previous frame's shaped text when it was shaped from the
        // same text, runs and style; `StyledText` consumes its runs on every
        // layout, so they are handed over again either way.
        let retained = take_retained_layout(&self.state).filter(|retained| {
            retained.text == self.text && retained.runs == runs && retained.text_style == text_style
        });
        let styled_text = match retained {
            Some(retained) => retained.styled_text.with_runs(runs.clone()),
            None => StyledText::new(self.text.clone()).with_runs(runs.clone()),
        };
        self.layout = Some(RetainedLayout {
            styled_text,
            text: self.text.clone(),
            runs,
            text_style,
        });
    }

    pub(super) fn prepaint_positioned(
        &mut self,
        available: Bounds<Pixels>,
        style: TextStyle,
        window: &mut Window,
        cx: &mut App,
    ) -> (Bounds<Pixels>, InlinePrepaint) {
        self.prepare_layout(style);
        let size = self
            .layout
            .as_mut()
            .expect("prepared layout")
            .styled_text
            .measure_as_block(available.size, window, cx);
        let bounds = Bounds::new(available.origin, size);
        let prepared = self.prepaint(None, None, bounds, &mut px(0.), window, cx);
        (bounds, prepared)
    }

    /// Scroll the line `reveal` starts on into view during prepaint.
    pub(super) fn reveal(mut self, reveal: Option<RevealAt>) -> Self {
        self.reveal = reveal;
        self
    }

    /// Ask the enclosing list to scroll the line of the pending reveal into
    /// view, and report where it is and whether it is inside the visible
    /// area.
    fn request_reveal(reveal: Option<&RevealAt>, text_layout: &TextLayout, window: &mut Window) {
        let Some(reveal) = reveal else {
            return;
        };
        let bounds = text_layout.bounds();
        let line_height = text_layout.line_height();
        let glyphs = glyph_boxes(
            text_layout,
            window.text_style().text_align,
            bounds.size.width,
        );
        // The glyph drawing the text at the offset, or, for text with no
        // glyph of its own such as a line break, the next glyph, or the last.
        let offset = reveal.offset();
        let (row, left, right) = range_boxes(&glyphs, offset..offset + 1)
            .first()
            .copied()
            .or_else(|| {
                glyphs
                    .iter()
                    .find(|glyph| glyph.text.start >= offset)
                    .or(glyphs.last())
                    .map(|glyph| (glyph.row, glyph.left, glyph.right))
            })
            .unwrap_or((0, Pixels::ZERO, Pixels::ZERO));
        let line = Bounds::from_corners(
            point(
                bounds.left() + left,
                bounds.top() + line_height * row as f32,
            ),
            point(
                bounds.left() + right.max(left + px(1.)),
                bounds.top() + line_height * (row + 1) as f32,
            ),
        );
        window.request_autoscroll(line);
        // A list scrolls the line to its edge, which layout may miss by a
        // fraction of a pixel.
        let visible = window.content_mask().bounds.dilate(px(0.5));
        reveal.report(
            line,
            line.top() >= visible.top() && line.bottom() <= visible.bottom(),
        );
    }

    /// Paint selected bounds for debug.
    #[allow(unused)]
    fn paint_selected_bounds(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        window.paint_quad(gpui::PaintQuad {
            bounds,
            background: gpui::hsla(0.58, 0.85, 0.62, 0.01).into(),
            corner_radii: Corners::default(),
            border_color: gpui::transparent_black(),
            border_style: BorderStyle::default(),
            border_widths: gpui::Edges::all(px(0.)),
        });
    }

    fn layout_selections(
        &self,
        text_layout: &TextLayout,
        bounds: &Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> (bool, bool, Option<Selection>) {
        let Some(text_view_state) = GlobalState::global(cx).text_view_state() else {
            return (false, false, None);
        };

        let text_view_state = text_view_state.read(cx);
        let is_selectable = text_view_state.is_selectable();
        if !is_selectable {
            return (false, false, None);
        }

        if text_view_state.is_all_selected() {
            return (is_selectable, true, Some((0..self.text.len()).into()));
        }

        if text_view_state.preserve_inline_selection {
            let selection = if let Some((source, range)) = &self.selection_source {
                source
                    .lock()
                    .ok()
                    .and_then(|state| state.selection)
                    .and_then(|selection| {
                        let start = selection.start.max(range.start);
                        let end = selection.end.min(range.end);
                        (start < end)
                            .then(|| Selection::new(start - range.start, end - range.start))
                    })
            } else {
                self.state.lock().ok().and_then(|state| state.selection)
            };
            return (true, selection.is_some(), selection);
        }

        if let Some(selection) = text_view_state.multi_click_selection() {
            if selection.kind == TextViewMultiClickKind::Line {
                return (
                    true,
                    true,
                    selection
                        .line_bounds
                        .filter(|row| row.contains(&bounds.center()))
                        .map(|_| Selection::new(0, self.text.len())),
                );
            }
            return (
                is_selectable,
                true,
                selection_for_multi_click(
                    &self.text,
                    text_layout,
                    *bounds,
                    selection.pos,
                    selection.kind,
                )
                .map(Selection::from),
            );
        }

        let Some((selection_start, selection_end)) = text_view_state.selection_points(cx) else {
            return (is_selectable, false, None);
        };
        let line_height = window.line_height();

        // Use for debug selection bounds
        // self.paint_selected_bounds(Bounds::from_corners(selection_start, selection_end), window, cx);

        // NOTE: the selection is computed purely from the geometric band
        // (`selection_start`..`selection_end`), NOT from what is currently
        // visible. Every glyph of a *painted* element is laid out (its
        // `position_for_index` is valid) even when it is scrolled out of, or
        // clipped by, an ancestor's viewport — the content mask only clips the
        // painted pixels. Because the copied text is derived from
        // `InlineState.selection`, gating the selection on `content_mask` here
        // used to drop scrolled-out-but-selected glyphs, so a selection taller
        // than the viewport (e.g. a long chat message, or a drag with
        // auto-scroll) copied only the portion that happened to be on screen.
        //
        // This does not resurrect the #2156 clipped-hit-testing behavior: a
        // selection can only START on visible text (window selection resolves
        // endpoints with hitbox hover testing against visible Inline bounds),
        // so the band's endpoints are always anchored to on-screen text.
        // Content that is merely `overflow_hidden`
        // (not scrolled) lies outside that band and is still excluded, while
        // the highlight quads painted for off-screen glyphs are clipped away by
        // GPUI's content mask as before.
        //
        // Each character is tested with its row's top and height, so an inline
        // whose rows all miss the band, or all lie strictly inside it with no
        // endpoint on any row, has the same answer for every character. Decide
        // those without the walk below, which scans the layout twice per
        // character: one long code block alone made every paint of a held
        // selection cost tens of milliseconds.
        if self.text.is_empty() {
            return (true, true, None);
        }
        let (rows_top, rows_bottom) = match self.selection_bounds {
            Some(bounds) => (bounds.top(), bounds.top() + bounds.size.height),
            None => text_rows_extent(text_layout, line_height),
        };
        let band_top = selection_start.y.min(selection_end.y);
        let band_bottom = selection_start.y.max(selection_end.y);
        if rows_bottom <= band_top || rows_top > band_bottom {
            return (true, true, None);
        }
        if band_top < rows_top && band_bottom >= rows_bottom && text_layout.len() >= self.text.len()
        {
            return (true, true, Some((0..self.text.len()).into()));
        }

        let mut selection: Option<Selection> = None;
        let mut offset = 0;
        let mut chars = self.text.chars().peekable();
        while let Some(c) = chars.next() {
            let Some(pos) = text_layout.position_for_index(offset) else {
                offset += c.len_utf8();
                continue;
            };

            let next_offset = offset + c.len_utf8();
            let mut char_width = line_height.half();
            if let Some(next_pos) = text_layout.position_for_index(next_offset) {
                if next_pos.y == pos.y {
                    char_width = next_pos.x - pos.x;
                }
            }

            let selection_pos = self
                .selection_bounds
                .map_or(pos, |bounds| point(pos.x, bounds.top()));
            let selection_height = self
                .selection_bounds
                .map_or(line_height, |bounds| bounds.size.height);
            if point_in_text_selection(
                selection_pos,
                char_width,
                selection_start,
                selection_end,
                selection_height,
            ) {
                if selection.is_none() {
                    selection = Some((offset..offset).into());
                }

                if let Some(selection) = selection.as_mut() {
                    selection.end = next_offset;
                }
            }

            offset = next_offset;
        }

        (true, true, selection)
    }

    /// One box per laid-out row, from the row's start to its last character,
    /// clipped to `mask_bounds`.
    ///
    /// Walks the wrapped line layouts rather than every character:
    /// [`TextLayout::position_for_index`] scans a line's rows and glyphs on
    /// each call, so a per-character walk cost O(chars × glyphs) for every
    /// selectable inline on every frame — the largest single cost of painting
    /// a long chat message while it scrolls.
    ///
    /// A row followed by another row (a wrap or a newline) is extended by half
    /// a line height past its last glyph: the character walk gave that width
    /// to a character whose successor sits on the next row, and the selection
    /// geometry was tuned against it.
    fn text_line_bounds(
        text_layout: &TextLayout,
        line_height: Pixels,
        mask_bounds: Bounds<Pixels>,
    ) -> Vec<Bounds<Pixels>> {
        let origin = text_layout.bounds().origin;
        let lines = text_layout.line_layouts();
        let row_count: usize = lines
            .iter()
            .map(|line| line.wrap_boundaries.len() + 1)
            .sum();
        let mut line_bounds = Vec::new();
        let mut row_ix = 0;
        let mut y = origin.y;
        for line in &lines {
            let layout = &line.unwrapped_layout;
            let mut row_start = 0;
            let row_ends = line
                .wrap_boundaries
                .iter()
                .map(|boundary| layout.runs[boundary.run_ix].glyphs[boundary.glyph_ix].index)
                .chain([line.len()]);
            for row_end in row_ends {
                let start = std::mem::replace(&mut row_start, row_end);
                let row_y = y;
                y += line_height;
                row_ix += 1;
                if row_y >= mask_bounds.bottom() || y <= mask_bounds.top() {
                    continue;
                }
                let mut width = layout.x_for_index(row_end) - layout.x_for_index(start);
                if row_ix < row_count {
                    width += line_height.half();
                }
                let bounds = Bounds::new(point(origin.x, row_y), size(width, line_height))
                    .intersect(&mask_bounds);
                if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
                    if line_bounds.is_empty() {
                        // A partially visible row can intersect either edge.
                        let visible = ((mask_bounds.size.height / line_height).ceil() as usize)
                            .saturating_add(1);
                        line_bounds.reserve_exact(row_count.min(visible));
                    }
                    line_bounds.push(bounds);
                }
            }
        }
        line_bounds
    }

    /// The caret line boxes at the two ends of a painted selection, where the
    /// touch handles are drawn.
    fn selection_edges(
        selection: &Selection,
        text_layout: &TextLayout,
    ) -> Option<(Bounds<Pixels>, Bounds<Pixels>)> {
        let (start, end) = (
            selection.start.min(selection.end),
            selection.start.max(selection.end),
        );
        let line_height = text_layout.line_height();
        Some((
            crate::touch_selection::caret_line_box(
                text_layout.position_for_index(start)?,
                line_height,
            ),
            crate::touch_selection::caret_line_box(
                text_layout.position_for_index(end)?,
                line_height,
            ),
        ))
    }

    /// Paint the selection background.
    fn paint_selection(
        selection: &Selection,
        text_layout: &TextLayout,
        bounds: &Bounds<Pixels>,
        window: &mut Window,
        color: gpui::Hsla,
    ) {
        let mut start = selection.start;
        let mut end = selection.end;
        if end < start {
            std::mem::swap(&mut start, &mut end);
        }
        let Some(start_position) = text_layout.position_for_index(start) else {
            return;
        };
        let Some(end_position) = text_layout.position_for_index(end) else {
            return;
        };

        let line_height = text_layout.line_height();
        if start_position.y == end_position.y {
            window.paint_quad(quad(
                Bounds::from_corners(
                    start_position,
                    point(end_position.x, end_position.y + line_height),
                ),
                px(0.),
                color,
                Edges::default(),
                gpui::transparent_black(),
                BorderStyle::default(),
            ));
        } else {
            window.paint_quad(quad(
                Bounds::from_corners(
                    start_position,
                    point(bounds.right(), start_position.y + line_height),
                ),
                px(0.),
                color,
                Edges::default(),
                gpui::transparent_black(),
                BorderStyle::default(),
            ));

            if end_position.y > start_position.y + line_height {
                window.paint_quad(quad(
                    Bounds::from_corners(
                        point(bounds.left(), start_position.y + line_height),
                        point(bounds.right(), end_position.y),
                    ),
                    px(0.),
                    color,
                    Edges::default(),
                    gpui::transparent_black(),
                    BorderStyle::default(),
                ));
            }

            window.paint_quad(quad(
                Bounds::from_corners(
                    point(bounds.left(), end_position.y),
                    point(end_position.x, end_position.y + line_height),
                ),
                px(0.),
                color,
                Edges::default(),
                gpui::transparent_black(),
                BorderStyle::default(),
            ));
        }
    }

    /// Paint each range highlight behind the text of its range.
    fn paint_range_highlights(&self, text_layout: &TextLayout, window: &mut Window) {
        let glyphs = glyph_boxes(
            text_layout,
            window.text_style().text_align,
            text_layout.bounds().size.width,
        );
        let origin = text_layout.bounds().origin;
        let line_height = text_layout.line_height();
        for (range, color) in &self.range_backgrounds {
            for (row, left, right) in range_boxes(&glyphs, range.clone()) {
                window.paint_quad(gpui::fill(
                    Bounds::from_corners(
                        point(origin.x + left, origin.y + line_height * row as f32),
                        point(origin.x + right, origin.y + line_height * (row + 1) as f32),
                    ),
                    *color,
                ));
            }
        }
    }
}

impl IntoElement for Inline {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

pub(super) enum InlinePrepaint {
    Visible(Hitbox),
    Clipped(Bounds<Pixels>),
}

impl Element for Inline {
    type RequestLayoutState = Pixels;
    type PrepaintState = InlinePrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.prepare_layout(window.text_style());
        let mut style = Style::default();
        style.padding.bottom = self.bottom_padding.into();
        let padding = window.pixel_snap(self.bottom_padding.to_pixels(window.rem_size()));
        let layout = self
            .layout
            .as_mut()
            .expect("prepared layout")
            .styled_text
            .request_layout_with_style(style, window);
        (layout, padding)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        mut bounds: Bounds<Pixels>,
        padding: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        // The gap belongs to layout, outside the text clip and hitbox.
        bounds.size.height = (bounds.size.height - *padding).max(Pixels::ZERO);
        let layout = self
            .layout
            .as_mut()
            .expect("request_layout precedes prepaint");
        layout
            .styled_text
            .prepaint(id, inspector_id, bounds, &mut (), window, cx);

        // Report this element's laid-out extent so an ancestor TextView with
        // `max_lines` can snap its clip to a whole-line boundary. The state
        // stack only holds an entry during prepaint when that view set
        // `max_lines`, so this is a no-op otherwise.
        if let Some(text_view_state) = GlobalState::global(cx).text_view_state().cloned() {
            let state = text_view_state.read(cx);
            if state.max_lines.is_some()
                && let Ok(mut line_spans) = state.line_spans.lock()
            {
                line_spans.push(LineSpan {
                    top: bounds.top(),
                    bottom: bounds.bottom(),
                    line_height: window.line_height(),
                });
            }
        }

        Self::request_reveal(self.reveal.as_ref(), layout.styled_text.layout(), window);

        self.retain_styled_text();
        // This private hitbox cannot participate in GPUI's frame hit test when masked.
        if bounds.intersect(&window.content_mask().bounds).is_empty() {
            InlinePrepaint::Clipped(bounds)
        } else {
            InlinePrepaint::Visible(window.insert_hitbox(bounds, HitboxBehavior::Normal))
        }
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let bounds = match prepaint {
            InlinePrepaint::Visible(hitbox) => hitbox.bounds,
            InlinePrepaint::Clipped(bounds) => *bounds,
        };
        if self.layout.is_none() {
            self.layout = take_retained_layout(&self.state);
        }
        let Some(layout) = &self.layout else {
            return;
        };
        let text_layout = layout.styled_text.layout().clone();
        if !self.range_backgrounds.is_empty() {
            self.paint_range_highlights(&text_layout, window);
        }
        self.layout
            .as_mut()
            .expect("retained layout was just restored")
            .styled_text
            .paint(global_id, None, bounds, &mut (), &mut (), window, cx);

        // layout selections
        let (is_selectable, is_selection, selection) =
            self.layout_selections(&text_layout, &bounds, window, cx);

        let Ok(mut state) = self.state.lock() else {
            return;
        };

        state.selection = selection;
        if let Some((source, range)) = &self.selection_source
            && let Some(selection) = selection
            && let Ok(mut source) = source.lock()
        {
            let start = range.start + selection.start;
            let end = range.start + selection.end;
            source.selection = Some(match source.selection {
                Some(previous) => Selection::new(previous.start.min(start), previous.end.max(end)),
                None => Selection::new(start, end),
            });
        }

        if let Some(selection) = &state.selection {
            let color = GlobalState::global(cx)
                .text_view_state()
                .map(|state| state.read(cx).text_view_style.selection())
                .unwrap_or_else(|| crate::Theme::global(cx).tokens.colors.selection);
            Self::paint_selection(selection, &text_layout, &bounds, window, color);
            if let Some((start, end)) = Self::selection_edges(selection, &text_layout)
                && let Some(text_view_state) = GlobalState::global(cx).text_view_state().cloned()
            {
                text_view_state.update(cx, |state, _| {
                    state.selection_adapter.register_selection_edges(start, end);
                });
            }
        }

        if is_selectable
            && let Some(text_view_state) = GlobalState::global(cx).text_view_state().cloned()
        {
            let text_bounds = Self::text_line_bounds(
                &text_layout,
                text_layout.line_height(),
                window.content_mask().bounds,
            );
            text_view_state.update(cx, |state, _| {
                state.selection_adapter.register_inline(text_bounds);
                state
                    .selection_adapter
                    .register_text_run(crate::TextSelectionRun::new(
                        self.text.clone(),
                        text_layout.clone(),
                        bounds,
                    ));
            });
        }

        if let InlinePrepaint::Visible(hitbox) = prepaint {
            InlinePointer {
                hitbox,
                text_layout: &text_layout,
                inline_state: &self.state,
                text: &self.text,
                links: &self.links,
                link_click_handler: &self.link_click_handler,
                line_bounds: self.selection_bounds,
            }
            .register(is_selectable, is_selection, window, cx);
        }

        drop(state);
        self.retain_styled_text();
    }
}

#[cfg(test)]
mod fade_highlights_tests;
#[cfg(test)]
mod line_bounds_tests;
#[cfg(test)]
mod range_highlight_tests;
#[cfg(test)]
pub(super) mod test_draw;
#[cfg(test)]
pub(super) mod test_fonts;
#[cfg(test)]
mod tests;
