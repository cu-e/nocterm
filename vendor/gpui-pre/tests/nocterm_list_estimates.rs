// SPDX-License-Identifier: Apache-2.0
// Nocterm regression: native wheel extent retains estimates through layout invalidation.
use gpui::{
    AppContext, Context, Entity, InteractiveElement as _, IntoElement, ListAlignment, ListState,
    MouseMoveEvent, ParentElement as _, Pixels, Render, ScrollDelta, ScrollWheelEvent,
    StyleRefinement, Styled, TestAppContext, VisualTestContext, Window, div, list, point, px, size,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

struct Rows {
    state: ListState,
    rendered: Rc<RefCell<Vec<usize>>>,
}
impl Render for Rows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rendered = self.rendered.clone();
        list(self.state.clone(), move |index, _, _| {
            rendered.borrow_mut().push(index);
            div().h(px(20.)).w_full().into_any_element()
        })
        .size_full()
    }
}
fn paint(
    cx: &mut VisualTestContext,
    view: &Entity<Rows>,
    rendered: &Rc<RefCell<Vec<usize>>>,
    width: f32,
) {
    rendered.borrow_mut().clear();
    cx.draw(point(px(0.), px(0.)), size(px(width), px(100.)), |_, _| {
        view.clone().into_any_element()
    });
}
fn wheel(cx: &mut VisualTestContext, vertical: f32) {
    let position = point(px(5.), px(5.));
    cx.simulate_event(MouseMoveEvent {
        position,
        pressed_button: None,
        modifiers: Default::default(),
    });
    cx.simulate_event(ScrollWheelEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(vertical))),
        ..Default::default()
    });
}

#[gpui::test]
fn native_wheel_reaches_unseen_rows_after_first_paint_and_width_change(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let rendered = Rc::new(RefCell::new(Vec::new()));
    let state = ListState::new(256, ListAlignment::Top, px(0.)).with_uniform_item_height(px(20.));
    let observed = rendered.clone();
    let view = cx.update(|_, cx| {
        cx.new(|_| Rows {
            state,
            rendered: observed,
        })
    });
    for width in [120., 240.] {
        paint(cx, &view, &rendered, width);
        assert!(rendered.borrow().contains(&0));
        assert!(!rendered.borrow().contains(&255));
        assert!(
            rendered.borrow().len() < 16,
            "only viewport rows are rendered"
        );
        wheel(cx, -100_000.);
        paint(cx, &view, &rendered, width);
        assert!(
            rendered.borrow().contains(&255),
            "native wheel reaches the final row at width {width}: {:?}",
            rendered.borrow()
        );
        assert!(
            rendered.borrow().len() < 16,
            "the end is reached without eager measurement"
        );
        wheel(cx, 100_000.);
    }
}

struct Label {
    width: Pixels,
    renders: Rc<Cell<usize>>,
}

impl Render for Label {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        div()
            .debug_selector(|| "label".into())
            .w(self.width)
            .h(px(16.))
    }
}

struct Widget(Entity<Label>);

impl Render for Widget {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.0.clone())
    }
}

struct Bar(Entity<Widget>);

impl Render for Bar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .child(self.0.clone().cached_to_content(StyleRefinement::default()))
    }
}

#[gpui::test]
fn a_child_can_resize_a_content_cached_view_after_repeated_reuse(cx: &mut TestAppContext) {
    let renders = Rc::new(Cell::new(0));
    let label = cx.update(|cx| {
        cx.new(|_| Label {
            width: px(40.),
            renders: renders.clone(),
        })
    });
    let (bar, cx) = cx.add_window_view(|_, cx| Bar(cx.new(|_| Widget(label.clone()))));
    assert_eq!(cx.debug_bounds("label").unwrap().size.width, px(40.));
    let initial = renders.get();

    for _ in 0..16 {
        bar.update(cx, |_, cx| cx.notify());
    }
    assert_eq!(renders.get(), initial, "bar updates reuse the cached child");

    label.update(cx, |label, cx| {
        label.width = px(80.);
        cx.notify();
    });
    assert_eq!(cx.debug_bounds("label").unwrap().size.width, px(80.));
    assert_eq!(renders.get(), initial + 1, "only the new label is drawn");

    bar.update(cx, |_, cx| cx.notify());
    assert_eq!(
        renders.get(),
        initial + 1,
        "the changed view is cached again"
    );
}

struct Surface {
    label: Entity<Label>,
    draws: Rc<Cell<usize>>,
    shown: bool,
}

impl Render for Surface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.draws.set(self.draws.get() + 1);
        div().children(self.shown.then(|| self.label.clone()))
    }
}

#[gpui::test]
fn shared_entity_redraws_only_its_current_windows(cx: &mut TestAppContext) {
    let label = cx.new(|_| Label {
        width: px(40.),
        renders: Rc::default(),
    });
    let first_draws = Rc::new(Cell::new(0));
    let second_draws = Rc::new(Cell::new(0));
    let first = cx.add_window(|_, _| Surface {
        label: label.clone(),
        draws: first_draws.clone(),
        shown: true,
    });
    let second = cx.add_window(|_, _| Surface {
        label: label.clone(),
        draws: second_draws.clone(),
        shown: true,
    });
    let first_handle = *first;
    let second_handle = *second;
    let mut first_view = VisualTestContext::from_window(first_handle, cx);
    let mut second_view = VisualTestContext::from_window(second_handle, cx);
    let set_width = |width, cx: &mut TestAppContext| {
        label.update(cx, |label, cx| {
            label.width = px(width);
            cx.notify();
        });
    };
    let route = |cx: &mut TestAppContext| {
        cx.update(|cx| cx.with_window(label.entity_id(), |window, _| window.window_handle()))
    };

    second.update(cx, |_, _, cx| cx.notify()).unwrap();
    assert_eq!(
        route(cx).map(|window| window.window_id()),
        Some(second_handle.window_id())
    );
    set_width(60., cx);
    assert_eq!(
        first_view.debug_bounds("label").unwrap().size.width,
        px(60.)
    );
    assert_eq!(
        second_view.debug_bounds("label").unwrap().size.width,
        px(60.)
    );

    first
        .update(cx, |surface, _, cx| {
            surface.shown = false;
            cx.notify();
        })
        .unwrap();
    let hidden = first_draws.get();
    set_width(70., cx);
    assert_eq!(first_draws.get(), hidden);
    assert_eq!(
        second_view.debug_bounds("label").unwrap().size.width,
        px(70.)
    );

    first
        .update(cx, |surface, _, cx| {
            surface.shown = true;
            cx.notify();
        })
        .unwrap();
    assert_eq!(
        route(cx).map(|window| window.window_id()),
        Some(first_handle.window_id())
    );
    second
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
    let closed = second_draws.get();
    set_width(80., cx);
    assert_eq!(
        first_view.debug_bounds("label").unwrap().size.width,
        px(80.)
    );
    assert_eq!(second_draws.get(), closed);
}

struct Observations(Vec<Entity<usize>>);

impl Render for Observations {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for model in &self.0 {
            std::hint::black_box(*model.read(cx));
        }
        div()
    }
}

#[gpui::test]
#[ignore = "manual frame timing across two windows with overlapping entity reads"]
fn measure_stable_render_subscriptions(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    const FRAMES: usize = 512;
    for n in [16, 128, 1024] {
        let models = cx.update(|cx| (0..n + n / 2).map(|i| cx.new(|_| i)).collect::<Vec<_>>());
        let left = cx.add_window(|_, _| Observations(models[..n].to_vec()));
        let right = cx.add_window(|_, _| Observations(models[n / 2..].to_vec()));
        let mut times = Vec::with_capacity(FRAMES);
        for frame in 0..FRAMES {
            let handle = if frame % 2 == 0 { *left } else { *right };
            let start = Instant::now();
            cx.update_window(handle, |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
            times.push(start.elapsed());
        }
        times.sort_unstable();
        let shared = models[n / 2].entity_id();
        assert_eq!(
            cx.update(|cx| cx.with_window(shared, |window, _| window.window_handle().window_id())),
            Some(right.window_id()),
        );
        writeln!(
            std::io::stdout().lock(),
            "{n} reads per window, {FRAMES} frames, median {:?}, p95 {:?}",
            times[FRAMES / 2],
            times[FRAMES * 95 / 100],
        )
        .unwrap();
        for handle in [*left, *right] {
            cx.update_window(handle, |_, window, _| window.remove_window())
                .unwrap();
        }
    }
}
