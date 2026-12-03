//! Core cells within the details panel's existing scroll.

use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, Pixels, Rems, Style, Window,
    component::{ActiveTheme as _, h_flex, v_flex},
    div, point,
    prelude::*,
    rems, size,
};
use nocterm_monitor::format;

use crate::graph;

const DENSE_COLUMNS: usize = 8;
const ROW_GAP: Rems = rems(0.25);

pub(super) fn grid(cores: &[f32], color: Hsla, cx: &App) -> AnyElement {
    if cores.len() > 64 {
        return VisibleCores {
            loads: cores.to_vec(),
            color,
        }
        .into_any_element();
    }
    let columns = if cores.len() > 16 { DENSE_COLUMNS } else { 4 };
    cells(cores, 0, columns, color, cx).into_any_element()
}

fn cells(cores: &[f32], first: usize, columns: usize, color: Hsla, cx: &App) -> gpui_kit::Div {
    div()
        .grid()
        .grid_cols(columns as u16)
        .gap_x_3()
        .gap_y(ROW_GAP)
        .children(
            cores
                .iter()
                .enumerate()
                .map(|(index, load)| cell(first + index, *load, color, cx)),
        )
}

fn cell(index: usize, load: f32, color: Hsla, cx: &App) -> gpui_kit::Div {
    v_flex()
        .gap_0p5()
        .child(
            h_flex()
                .text_xs()
                .child(
                    div()
                        .flex_1()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{index}")),
                )
                .child(format::percent(load)),
        )
        .child(graph::meter(load, color, cx))
}

/// The layout reserves all rows. Only rows crossing the parent's clip have elements.
struct VisibleCores {
    loads: Vec<f32>,
    color: Hsla,
}

impl IntoElement for VisibleCores {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for VisibleCores {
    type RequestLayoutState = Pixels;
    type PrepaintState = Option<AnyElement>;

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
        cx: &mut App,
    ) -> (LayoutId, Pixels) {
        let row_height = cell(0, 100., self.color, cx)
            .into_any_element()
            .layout_as_root(
                size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                window,
                cx,
            )
            .height;
        let gap = window.pixel_snap(ROW_GAP.to_pixels(window.rem_size()));
        let pitch = row_height + gap;
        let rows = self.loads.len().div_ceil(DENSE_COLUMNS);
        let mut style = Style::default();
        style.size.height = (pitch * rows - gap).into();
        (window.request_layout(style, [], cx), pitch)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        pitch: &mut Pixels,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let clip = bounds
            .intersect(&window.content_mask().bounds)
            .intersect(&Bounds::new(Default::default(), window.viewport_size()));
        if clip.size.height <= Pixels::ZERO || clip.size.width <= Pixels::ZERO {
            return None;
        }
        let first = ((clip.top() - bounds.top()) / *pitch).floor() as usize;
        let last = ((clip.bottom() - bounds.top()) / *pitch).ceil() as usize;
        let start = first * DENSE_COLUMNS;
        let end = (last * DENSE_COLUMNS).min(self.loads.len());
        let mut visible = cells(
            self.loads.get(start..end)?,
            start,
            DENSE_COLUMNS,
            self.color,
            cx,
        )
        .w(bounds.size.width)
        .into_any_element();
        visible.prepaint_as_root(
            point(bounds.left(), bounds.top() + *pitch * first),
            size(
                AvailableSpace::Definite(bounds.size.width),
                AvailableSpace::MaxContent,
            ),
            window,
            cx,
        );
        Some(visible)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Pixels,
        visible: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(visible) = visible {
            visible.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests;
