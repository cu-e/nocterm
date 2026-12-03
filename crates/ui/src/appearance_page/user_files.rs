//! User-file notes inside the existing Appearance scroll.
use crate::form;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, Font, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, SharedString, Style, TextStyle, WhiteSpace, Window,
    point, prelude::*, px, size,
};
use nocterm_themes::{ThemeCatalog, ThemeSource};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    rc::Rc,
    sync::{Arc, Weak},
};

#[derive(Default)]
pub(super) struct UserFiles {
    catalog: Weak<ThemeCatalog>,
    rows: Rc<Rows>,
}

#[derive(Default)]
struct Rows {
    labels: Vec<SharedString>,
    geometry: RefCell<Option<Geometry>>,
}

impl UserFiles {
    pub(super) fn prepare(&mut self, catalog: &Arc<ThemeCatalog>) {
        let source = Arc::downgrade(catalog);
        if self.catalog.ptr_eq(&source) {
            return;
        }
        let paths = catalog
            .entries()
            .iter()
            .filter_map(|entry| match &entry.source {
                ThemeSource::User(path) => Some(path),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        self.rows = Rc::new(Rows {
            labels: paths
                .into_iter()
                .map(|path| {
                    format!(
                        "User file: {}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )
                    .into()
                })
                .collect(),
            geometry: RefCell::default(),
        });
        self.catalog = source;
    }

    pub(super) fn element(&self) -> Option<AnyElement> {
        (!self.rows.labels.is_empty())
            .then(|| VisibleUserFiles(self.rows.clone()).into_any_element())
    }
}

#[derive(PartialEq)]
struct Metrics {
    width: Pixels,
    scale: f32,
    font: Font,
    font_size: Pixels,
    line_height: Pixels,
    pad: Pixels,
    border: Pixels,
    wrap: bool,
    line_clamp: Option<usize>,
}

struct Geometry {
    metrics: Metrics,
    // The normal layout snaps each note's text, padding and border separately.
    // Accumulate the same device-pixel lengths to keep the last row aligned.
    offsets: Vec<f32>,
}

impl Geometry {
    fn height(&self) -> Pixels {
        let device_height = *self.offsets.last().unwrap();
        let scale = self.metrics.scale;
        let logical = device_height / scale;
        // A leaf's measured height is ceiled to device pixels by GPUI.
        // Division can round to a value whose round trip is just above the edge.
        px(if logical * scale > device_height {
            logical.next_down()
        } else {
            logical
        })
    }
}

impl Rows {
    fn measure(&self, width: Pixels, style: &TextStyle, window: &mut Window) {
        let rem = window.rem_size();
        let font_size = style.font_size.to_pixels(rem);
        let metrics = Metrics {
            width,
            scale: window.scale_factor(),
            font: style.font(),
            font_size,
            line_height: window.pixel_snap(style.line_height.to_pixels(font_size.into(), rem)),
            pad: window.pixel_snap(form::NOTE_PADDING.to_pixels(rem)) * 2.,
            border: window
                .pixel_snap(form::SECTION_DIVIDER)
                .max(px(1. / window.scale_factor())),
            wrap: style.white_space == WhiteSpace::Normal,
            line_clamp: style.line_clamp,
        };
        let mut geometry = self.geometry.borrow_mut();
        if geometry
            .as_ref()
            .is_some_and(|previous| previous.metrics == metrics)
        {
            return;
        }
        let mut offsets = Vec::with_capacity(self.labels.len() + 1);
        offsets.push(0.);
        let wrap_width = metrics.wrap.then_some(width);
        let scale = metrics.scale;
        let padding = (f32::from(metrics.pad) * scale).round();
        let border = (f32::from(metrics.border) * scale).round();
        let mut bottom = 0.;
        for (index, label) in self.labels.iter().enumerate() {
            let text_height: Pixels = window
                .text_system()
                .shape_text(
                    label.clone(),
                    font_size,
                    &[style.to_run(label.len())],
                    wrap_width,
                    metrics.line_clamp,
                )
                .iter()
                .flatten()
                .map(|line| line.size(metrics.line_height).height)
                .sum();
            bottom += padding + (f32::from(text_height) * scale).ceil();
            if index > 0 {
                bottom += border;
            }
            offsets.push(bottom);
        }
        *geometry = Some(Geometry { metrics, offsets });
    }
}

struct VisibleUserFiles(Rc<Rows>);
impl IntoElement for VisibleUserFiles {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for VisibleUserFiles {
    type RequestLayoutState = TextStyle;
    type PrepaintState = Vec<AnyElement>;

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
    ) -> (LayoutId, TextStyle) {
        let rows = self.0.clone();
        let mut style = window.text_style();
        style.font_size = form::NOTE_FONT_SIZE.into();
        let text_style = style.clone();
        let layout =
            window.request_measured_layout(Style::default(), move |known, available, window, _| {
                let width = known
                    .width
                    .or(match available.width {
                        AvailableSpace::Definite(width) => Some(width),
                        _ => None,
                    })
                    .unwrap_or_else(|| window.viewport_size().width);
                rows.measure(width, &text_style, window);
                let geometry = rows.geometry.borrow();
                size(width, geometry.as_ref().unwrap().height())
            });
        (layout, style)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut TextStyle,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let visible = bounds
            .intersect(&window.content_mask().bounds)
            .intersect(&Bounds::new(Default::default(), window.viewport_size()));
        if visible.size.height <= Pixels::ZERO || visible.size.width <= Pixels::ZERO {
            return Vec::new();
        }
        self.0.measure(bounds.size.width, style, window);
        let geometry = self.0.geometry.borrow();
        let geometry = geometry.as_ref().unwrap();
        let offsets = &geometry.offsets;
        let scale = geometry.metrics.scale;
        let top = f32::from(visible.top() - bounds.top()) * scale;
        let bottom = f32::from(visible.bottom() - bounds.top()) * scale;
        let start = offsets[1..].partition_point(|end| *end <= top);
        let end = offsets[..self.0.labels.len()].partition_point(|start| *start < bottom);
        (start..end)
            .map(|index| {
                let mut row =
                    form::section_row(form::note(self.0.labels[index].clone(), cx), index > 0, cx);
                let origin = point(bounds.left(), bounds.top() + px(offsets[index] / scale));
                row.prepaint_as_root(
                    origin,
                    size(
                        AvailableSpace::Definite(bounds.size.width),
                        AvailableSpace::MinContent,
                    ),
                    window,
                    cx,
                );
                row
            })
            .collect()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut TextStyle,
        rows: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for row in rows {
            row.paint(window, cx);
        }
    }
}
