// SPDX-License-Identifier: Apache-2.0

use gpui::{
    AppContext, Bounds, ContentMask, Context, Entity, IntoElement, ParentElement, Pixels, Quad,
    Render, Scene, StyleRefinement, Styled, TestAppContext, UnderlineStyle, Window, bounds, canvas,
    deferred, div, fill, hsla, point, px, size,
};
use std::{cell::Cell, rc::Rc};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    bounds(point(px(x), px(y)), size(px(width), px(height)))
}

#[test]
fn standalone_scene_replays_original_paint_after_the_public_arrays_are_edited() {
    let area = rect(4., 4., 12., 12.).scale(1.);
    let original = Quad {
        bounds: area,
        content_mask: ContentMask { bounds: area },
        background: hsla(0.2, 1., 0.5, 1.).into(),
        ..Quad::default()
    };
    let mut scene = Scene::default();
    scene.insert_primitive(original);
    scene.finish();
    scene.quads.clear();

    let mut replayed = Scene::default();
    replayed.replay(0..scene.len(), &scene);
    replayed.finish();
    assert_eq!(replayed.quads.len(), 1);
    assert_eq!(replayed.quads[0].bounds, original.bounds);
    assert_eq!(replayed.quads[0].background, original.background);
}

struct CachedPaint {
    paints: Rc<Cell<usize>>,
    repeats: usize,
}

impl Render for CachedPaint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let paints = self.paints.clone();
        let repeats = self.repeats;
        let area = rect(12., 10., 70., 44.);
        div()
            .size_full()
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        paints.set(paints.get() + 1);
                        window.paint_layer(area, |window| {
                            for index in 0..repeats {
                                let x = 12. + (index % 32) as f32;
                                window.paint_quad(fill(
                                    rect(x, 10., 26., 22.),
                                    hsla(0.22, 0.75, 0.6, 0.45),
                                ));
                            }
                            window.paint_layer(area, |window| {
                                window.paint_underline(
                                    point(px(17.), px(33.)),
                                    px(48.),
                                    &UnderlineStyle {
                                        thickness: px(2.),
                                        color: Some(hsla(0.22, 0.75, 0.6, 1.)),
                                        wavy: false,
                                    },
                                );
                            });
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(deferred(
                canvas(
                    |_, _, _| {},
                    |_, _, window, _| {
                        window.paint_quad(fill(rect(16., 14., 9., 18.), hsla(0.62, 1., 0.5, 1.)));
                    },
                )
                .absolute()
                .size_full(),
            ))
    }
}

struct ReplayFixture {
    cached: Entity<CachedPaint>,
    leading_count: usize,
}

impl Render for ReplayFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let count = self.leading_count;
        div()
            .size_full()
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        for i in 0..count {
                            window.paint_quad(fill(
                                rect(8. + i as f32, 9., 22., 29.),
                                hsla(0., 1., 0.5, 1.),
                            ));
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                self.cached
                    .clone()
                    .cached(StyleRefinement::default().w(px(100.)).h(px(80.))),
            )
    }
}

fn open_fixture(
    cx: &mut TestAppContext,
    repeats: usize,
    paints: Rc<Cell<usize>>,
) -> gpui::WindowHandle<ReplayFixture> {
    let window = cx.open_window(size(px(200.), px(100.)), |_, cx| ReplayFixture {
        cached: cx.new(|_| CachedPaint { paints, repeats }),
        leading_count: 1,
    });
    cx.run_until_parked();
    window
}

#[gpui::test]
fn a_cached_layer_and_its_deferred_draw_survive_shifted_paint_ranges(cx: &mut TestAppContext) {
    let paints = Rc::new(Cell::new(0));
    let window = open_fixture(cx, 3, paints.clone());
    let sample = |cx: &mut TestAppContext| {
        window
            .update(cx, |_, window, _| {
                (window.painted_quads(), window.painted_underlines())
            })
            .unwrap()
    };

    let initial = sample(cx);
    let initial_paints = paints.get();
    assert_eq!(initial_paints, 1);
    assert_eq!(initial.0.len(), 5);
    assert_eq!(initial.1.len(), 1);
    assert!(initial.0[0].order < initial.0[1].order);
    assert!(initial.1[0].order < initial.0[4].order);
    for leading_count in [4, 2, 5, 0, 3] {
        window
            .update(cx, |fixture, _, cx| {
                fixture.leading_count = leading_count;
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        let (quads, underlines) = sample(cx);
        assert_eq!(paints.get(), initial_paints);
        assert_eq!(quads.len(), leading_count + 4);
        assert_eq!(underlines.len(), 1);
        assert!(underlines[0].order < quads[leading_count + 3].order);
        assert_eq!(underlines[0].bounds, initial.1[0].bounds);
        for (actual, expected) in quads[leading_count..].iter().zip(&initial.0[1..]) {
            assert_eq!(actual.bounds, expected.bounds);
            assert_eq!(actual.background, expected.background);
            assert_eq!(actual.content_mask, expected.content_mask);
        }
    }
}

#[gpui::test]
#[ignore = "manual dense cached-scene redraw workload"]
fn measure_rendering_and_replay_of_a_dense_cached_scene(cx: &mut TestAppContext) {
    use std::{
        io::Write as _,
        time::{Duration, Instant},
    };

    let paints = Rc::new(Cell::new(0));
    let window = open_fixture(cx, 4_096, paints.clone());
    let mut samples = [Duration::ZERO; 300];
    for (frame, sample) in samples.iter_mut().enumerate() {
        let start = Instant::now();
        window
            .update(cx, |fixture, _, cx| {
                fixture.leading_count = frame % 9;
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        *sample = start.elapsed();
    }
    assert_eq!(paints.get(), 1);
    window
        .update(cx, |_, window, _| {
            assert_eq!(window.painted_quads().len(), 4_099);
        })
        .unwrap();
    samples.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "300 replays of 4096 cached quads p50_us={} p95_us={}",
        samples[149].as_micros(),
        samples[284].as_micros(),
    )
    .unwrap();
}

#[path = "scene_replay/batch_order.rs"]
mod batch_order;
