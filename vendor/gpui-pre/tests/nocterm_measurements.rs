// SPDX-License-Identifier: Apache-2.0

use gpui::{
    App, Bounds, Context, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, ParentElement, Pixels, Render, Style, TestAppContext, Window, div, px, size,
};
use std::{cell::Cell, panic::Location, rc::Rc};

struct Capture {
    bytes: Box<[u8]>,
    living: Rc<Cell<usize>>,
}

impl Capture {
    fn new(living: Rc<Cell<usize>>, height: u8) -> Self {
        let bytes = vec![height; 512].into_boxed_slice();
        living.set(living.get() + bytes.len());
        Self { bytes, living }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.living.set(self.living.get() - self.bytes.len());
    }
}

struct Measured {
    capture: Option<Capture>,
    last_height: Rc<Cell<Pixels>>,
}

impl IntoElement for Measured {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Measured {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let capture = self.capture.take().unwrap();
        let id = window.request_measured_layout(Style::default(), move |_, _, _, _| {
            size(px(2.), px(f32::from(capture.bytes[0])))
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
        self.last_height.set(bounds.size.height);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}

struct Measurements {
    count: usize,
    height: u8,
    living: Rc<Cell<usize>>,
    last_height: Rc<Cell<Pixels>>,
}

impl Render for Measurements {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children((0..self.count).map(|row| Measured {
            capture: Some(Capture::new(
                self.living.clone(),
                self.height + (row % 2) as u8,
            )),
            last_height: self.last_height.clone(),
        }))
    }
}

#[gpui::test]
fn measurements_release_their_captures_after_layout_and_after_removing_nodes(
    cx: &mut TestAppContext,
) {
    let living = Rc::new(Cell::new(0));
    let last_height = Rc::new(Cell::new(px(0.)));
    let window = cx.open_window(size(px(600.), px(400.)), |_, _| Measurements {
        count: 5000,
        height: 21,
        living: living.clone(),
        last_height: last_height.clone(),
    });
    cx.run_until_parked();
    let after_dense = living.get();
    assert_eq!(last_height.get(), px(22.));
    window
        .update(cx, |view, _, cx| {
            view.count = 0;
            cx.notify();
        })
        .unwrap();
    cx.run_until_parked();
    let after_removal = living.get();
    window
        .update(cx, |view, _, cx| {
            view.count = 3;
            view.height = 27;
            cx.notify();
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(last_height.get(), px(27.));
    assert_eq!((after_dense, after_removal, living.get()), (0, 0, 0));
}

#[gpui::test]
#[ignore = "manual measured-layout memory and frame workload"]
fn measure_dense_and_sparse_layout_frames(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let living = Rc::new(Cell::new(0));
    let last_height = Rc::new(Cell::new(px(0.)));
    let window = cx.open_window(size(px(600.), px(400.)), |_, _| Measurements {
        count: 512,
        height: 21,
        living: living.clone(),
        last_height: last_height.clone(),
    });
    let mut samples = [std::time::Duration::ZERO; 240];
    for (i, sample) in samples.iter_mut().enumerate() {
        let height = 21 + (i % 7) as u8;
        let start = Instant::now();
        window
            .update(cx, |view, _, cx| {
                view.height = height;
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        *sample = start.elapsed();
        assert_eq!(last_height.get(), px(f32::from(height + 1)));
    }
    let dense = living.get();
    window
        .update(cx, |view, _, cx| {
            view.count = 8;
            view.height = 33;
            cx.notify();
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(last_height.get(), px(34.));

    samples.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "240 dense frames p50_us={} p95_us={} retained_dense_bytes={} retained_sparse_bytes={}",
        samples[119].as_micros(),
        samples[227].as_micros(),
        dense,
        living.get(),
    )
    .unwrap();
}

// Exercise the public layout API inside prepaint rather than reading the
// engine's maps. The second layout of the same root must invalidate both its
// own and descendant coordinates, even when only the descendant is queried.
struct RecomputedRows {
    rows: usize,
    columns: usize,
    passes: usize,
    elapsed: Rc<Cell<u128>>,
}

impl Render for RecomputedRows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui::{DefiniteLength, Display, FlexDirection, Length, canvas};
        let (rows, columns, passes) = (self.rows, self.columns, self.passes);
        let elapsed = self.elapsed.clone();
        canvas(
            move |_, window, cx| {
                let fraction = |value| Length::Definite(DefiniteLength::Fraction(value));
                let mut groups = Vec::with_capacity(rows);
                let mut leaves = Vec::with_capacity(rows * columns);
                for _ in 0..rows {
                    let start = leaves.len();
                    for _ in 0..columns {
                        leaves.push(window.request_layout(
                            Style {
                                size: size(fraction(1. / columns as f32), px(17.).into()),
                                flex_shrink: 0.,
                                ..Style::default()
                            },
                            [],
                            cx,
                        ));
                    }
                    groups.push(window.request_layout(
                        Style {
                            display: Display::Flex,
                            size: size(fraction(1.), px(20.).into()),
                            flex_shrink: 0.,
                            ..Style::default()
                        },
                        leaves[start..].iter().copied(),
                        cx,
                    ));
                }
                let root = window.request_layout(
                    Style {
                        display: Display::Flex,
                        size: size(fraction(1.), Length::Auto),
                        flex_direction: FlexDirection::Column,
                        ..Style::default()
                    },
                    groups.iter().copied(),
                    cx,
                );
                let scale = window.scale_factor();
                let device = |p: Pixels| (f32::from(p) * scale).round() as i32;
                let start = std::time::Instant::now();
                for pass in 0..passes {
                    let width = if pass % 2 == 0 { 99. } else { 151. };
                    window.compute_layout(root, size(px(width), px(1000.)).into(), cx);
                    // Descendant first: all missing ancestor origins must be
                    // resolved before snapping the current absolute edges.
                    let last = window.layout_bounds(*leaves.last().unwrap());
                    let root_bounds = window.layout_bounds(root);
                    assert_eq!(
                        device(root_bounds.size.width),
                        (width * scale - 0.5).ceil() as i32
                    );
                    for (row, children) in leaves.chunks_exact(columns).enumerate() {
                        let group = window.layout_bounds(groups[row]);
                        assert_eq!(device(group.origin.x), device(root_bounds.origin.x));
                        assert_eq!(device(group.right()), device(root_bounds.right()));
                        let mut edge = group.origin.x;
                        for &child in children {
                            let bounds = window.layout_bounds(child);
                            assert_eq!(device(bounds.origin.x), device(edge));
                            edge = bounds.right();
                            assert_eq!(device(bounds.origin.y), device(group.origin.y));
                            assert_eq!(window.layout_bounds(child), bounds);
                        }
                        assert_eq!(device(edge), device(group.right()));
                    }
                    assert_eq!(device(last.right()), device(root_bounds.right()));
                }
                elapsed.set(start.elapsed().as_nanos());
            },
            |_, _, _, _| {},
        )
    }
}

#[gpui::test]
fn fractional_nested_layout_recomputes_descendant_bounds_and_closes_edges(cx: &mut TestAppContext) {
    let elapsed = Rc::new(Cell::new(0));
    let window = cx.open_window(size(px(300.), px(250.)), |_, _| RecomputedRows {
        rows: 3,
        columns: 3,
        passes: 5,
        elapsed: elapsed.clone(),
    });
    for scale in [1., 1.25, 1.5, 2.] {
        elapsed.set(0);
        cx.simulate_window_scale_factor_change(window.into(), scale);
        window.update(cx, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
        assert!(elapsed.get() > 0);
    }
}

#[gpui::test]
#[ignore = "manual repeated-layout CPU and allocation workload"]
fn measure_recomputed_layout_bounds(cx: &mut TestAppContext) {
    let rows = std::env::var("NOCTERM_PROFILE_LAYOUT_ROWS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(32);
    let columns = std::env::var("NOCTERM_PROFILE_LAYOUT_COLUMNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(32);
    let elapsed = Rc::new(Cell::new(0));
    let window = cx.open_window(size(px(400.), px(400.)), |_, _| RecomputedRows {
        rows,
        columns,
        passes: 160,
        elapsed: elapsed.clone(),
    });
    cx.simulate_window_scale_factor_change(window.into(), 1.5);
    cx.run_until_parked();
    assert!(elapsed.get() > 0);
    eprintln!(
        "rows={rows} columns={columns} passes=160 elapsed_ns={}",
        elapsed.get()
    );
}

#[gpui::test]
fn negative_fractional_origin_is_preserved_for_nested_recomputed_layout(cx: &mut TestAppContext) {
    use gpui::{DefiniteLength, Display, Edges, Length, canvas};

    struct OffsetLayout;
    impl Render for OffsetLayout {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            canvas(
                |_, window, cx| {
                    let fraction = |value| Length::Definite(DefiniteLength::Fraction(value));
                    let leaf = |window: &mut Window, cx: &mut App| {
                        window.request_layout(
                            Style {
                                size: size(fraction(0.5), px(10.).into()),
                                ..Style::default()
                            },
                            [],
                            cx,
                        )
                    };
                    let left = leaf(window, cx);
                    let right = leaf(window, cx);
                    let group = window.request_layout(
                        Style {
                            display: Display::Flex,
                            size: size(fraction(1.), px(10.).into()),
                            inset: Edges {
                                left: fraction(-0.125),
                                ..Edges::auto()
                            },
                            ..Style::default()
                        },
                        [left, right],
                        cx,
                    );
                    let root = window.request_layout(
                        Style {
                            size: size(fraction(1.), px(10.).into()),
                            ..Style::default()
                        },
                        [group],
                        cx,
                    );
                    let scale = window.scale_factor();
                    let device = |p: Pixels| (f32::from(p) * scale).round();
                    let snap = |v: f32| (v.abs() - 0.5).ceil().copysign(v);
                    for width in [100., 132., 100.] {
                        window.compute_layout(root, size(px(width), px(50.)).into(), cx);
                        let right = window.layout_bounds(right);
                        let left = window.layout_bounds(left);
                        let group = window.layout_bounds(group);
                        let outer = -width * scale * 0.125;
                        let shared = snap(outer + width * scale * 0.5);
                        assert_eq!(device(group.origin.x), snap(outer));
                        assert_eq!(device(left.origin.x), snap(outer));
                        assert_eq!(device(left.right()), shared);
                        assert_eq!(device(right.origin.x), shared);
                        assert_eq!(device(right.right()), snap(outer + width * scale));
                    }
                },
                |_, _, _, _| {},
            )
        }
    }

    let window = cx.open_window(size(px(200.), px(150.)), |_, _| OffsetLayout);
    for scale in [1., 1.25, 1.5, 2.] {
        cx.simulate_window_scale_factor_change(window.into(), scale);
        window.update(cx, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
    }
}

#[derive(Clone, Copy, Debug)]
enum TextMeasureMode {
    Plain,
    Wrapped,
    Fitting,
    End,
    Start,
    Middle,
    Clamped,
}

impl TextMeasureMode {
    const ALL: [Self; 7] = [
        Self::Plain,
        Self::Wrapped,
        Self::Fitting,
        Self::End,
        Self::Start,
        Self::Middle,
        Self::Clamped,
    ];

    fn style(self) -> gpui::TextStyleRefinement {
        use gpui::{TextOverflow, TextStyleRefinement, WhiteSpace};
        let text_overflow = match self {
            Self::Plain | Self::Wrapped => None,
            Self::Start => Some(TextOverflow::TruncateStart("…".into())),
            Self::Middle => Some(TextOverflow::TruncateMiddle("…".into())),
            _ => Some(TextOverflow::Truncate("…".into())),
        };
        TextStyleRefinement {
            text_overflow,
            white_space: Some(if matches!(self, Self::Wrapped | Self::Clamped) {
                WhiteSpace::Normal
            } else {
                WhiteSpace::Nowrap
            }),
            line_clamp: matches!(self, Self::Clamped).then_some(2),
            ..Default::default()
        }
    }

    fn width(self) -> Pixels {
        px(match self {
            Self::Plain | Self::Fitting => 1000.,
            _ => 99.5,
        })
    }
}

const PROBE_TEXT: &str = "office Λάμδα and another word, 日本語, followed by several final words";

fn measure_text_block(
    mode: TextMeasureMode,
    text: &str,
    window: &mut Window,
    cx: &mut App,
) -> (gpui::Size<Pixels>, gpui::StyledText) {
    let mut styled = gpui::StyledText::new(gpui::SharedString::from(text.to_owned()));
    let measured = window.with_text_style(Some(mode.style()), |window| {
        styled.measure_as_block(size(mode.width(), px(1000.)), window, cx)
    });
    (measured, styled)
}

struct TextMeasurementProbe {
    mode: Option<TextMeasureMode>,
    repeats: usize,
}

impl Render for TextMeasurementProbe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode;
        let repeats = self.repeats;
        gpui::canvas(
            move |bounds, window, cx| {
                if let Some(mode) = mode {
                    let start = std::time::Instant::now();
                    let mut digest = 0_u64;
                    for _ in 0..repeats {
                        let (measured, styled) = measure_text_block(mode, PROBE_TEXT, window, cx);
                        digest = digest.wrapping_add(
                            u64::from(f32::from(measured.height).to_bits())
                                + styled.layout().len() as u64,
                        );
                    }
                    eprintln!(
                        "mode={mode:?} repeats={repeats} elapsed_ns={} digest={digest}",
                        start.elapsed().as_nanos()
                    );
                    return;
                }
                let mut plain = None;
                for mode in TextMeasureMode::ALL {
                    let (measured, mut styled) = measure_text_block(mode, PROBE_TEXT, window, cx);
                    styled.prepaint(
                        None,
                        None,
                        Bounds::new(bounds.origin, measured),
                        &mut (),
                        window,
                        cx,
                    );
                    let layout = styled.layout();
                    let actual = layout.text();
                    match mode {
                        TextMeasureMode::Plain => {
                            assert_eq!(actual, PROBE_TEXT);
                            plain = Some(measured);
                        }
                        TextMeasureMode::Fitting => {
                            assert_eq!(actual, PROBE_TEXT);
                            assert_eq!(Some(measured), plain);
                        }
                        TextMeasureMode::Wrapped => {
                            assert_eq!(actual, PROBE_TEXT);
                            assert!(measured.height > plain.unwrap().height);
                        }
                        TextMeasureMode::End => assert!(actual.ends_with('…')),
                        TextMeasureMode::Start => assert!(actual.starts_with('…')),
                        TextMeasureMode::Middle => {
                            assert!(actual.contains('…'));
                            assert!(!actual.starts_with('…'));
                            assert!(!actual.ends_with('…'));
                        }
                        TextMeasureMode::Clamped => {
                            assert!(measured.height <= layout.line_height() * 2.);
                            assert!(actual.contains('…'));
                        }
                    }
                    assert!(layout.position_for_index(0).is_some());
                    let positions = actual
                        .char_indices()
                        .map(|(index, _)| layout.position_for_index(index))
                        .collect::<Vec<_>>();
                    eprintln!("{mode:?} {measured:?} {actual:?} {positions:?}");
                }
            },
            |_, _, _, _| {},
        )
    }
}

#[gpui::test]
fn text_measurement_preserves_fitting_wrapped_and_truncated_text(cx: &mut TestAppContext) {
    let window = cx.open_window(size(px(1100.), px(400.)), |_, _| TextMeasurementProbe {
        mode: None,
        repeats: 0,
    });
    for scale in [1., 1.25, 1.5, 2.] {
        cx.simulate_window_scale_factor_change(window.into(), scale);
        window.update(cx, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
    }
}

#[gpui::test]
#[ignore = "manual text measurement CPU and allocation workload"]
fn measure_text_layout_modes(cx: &mut TestAppContext) {
    let name = std::env::var("NOCTERM_PROFILE_TEXT_MODE").unwrap_or_else(|_| "Plain".into());
    let mode = TextMeasureMode::ALL
        .into_iter()
        .find(|mode| format!("{mode:?}") == name)
        .expect("text measurement mode");
    cx.open_window(size(px(1100.), px(400.)), |_, _| TextMeasurementProbe {
        mode: Some(mode),
        repeats: 30_000,
    });
    cx.run_until_parked();
}
