// Modified by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.
use super::appearance::clamp_thumb_radius;
use super::element::PrepaintState;
use super::*;
use std::cell::RefCell;

use gpui::{
    Background, Context, Element, GlobalElementId, InspectorElementId, LayoutId, Modifiers,
    MouseButton, ParentElement as _, Render, Styled as _, TestAppContext, TouchDragEvent,
    TouchPhase, VisualTestContext, div, size,
};

#[test]
fn thumb_radius_is_limited_by_its_actual_bounds() {
    let vertical_thumb = Bounds::new(Point::default(), size(px(8.), px(80.)));
    let horizontal_thumb = Bounds::new(Point::default(), size(px(80.), px(6.)));

    assert_eq!(clamp_thumb_radius(px(6.), vertical_thumb), px(4.));
    assert_eq!(clamp_thumb_radius(px(6.), horizontal_thumb), px(3.));
    assert_eq!(
        clamp_thumb_radius(Pixels::ZERO, vertical_thumb),
        Pixels::ZERO
    );
}

#[derive(Clone)]
struct TestHandle {
    offset: Rc<Cell<Point<Pixels>>>,
    content_size: Size<Pixels>,
    drag_starts: Rc<Cell<usize>>,
    drag_ends: Rc<Cell<usize>>,
}

impl TestHandle {
    fn new(content_size: Size<Pixels>) -> Self {
        Self {
            offset: Rc::new(Cell::new(Point::default())),
            content_size,
            drag_starts: Rc::new(Cell::new(0)),
            drag_ends: Rc::new(Cell::new(0)),
        }
    }
}

impl ScrollbarHandle for TestHandle {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        Bounds::new(Point::default(), size(px(100.), px(100.)))
    }

    fn offset(&self) -> Point<Pixels> {
        self.offset.get()
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        self.offset.set(offset);
    }

    fn content_size(&self) -> Size<Pixels> {
        self.content_size
    }

    fn start_drag(&self) {
        self.drag_starts.set(self.drag_starts.get() + 1);
    }

    fn end_drag(&self) {
        self.drag_ends.set(self.drag_ends.get() + 1);
    }
}

struct ScrollbarHarness {
    handle: TestHandle,
    axis: ScrollbarAxis,
    mode: ScrollbarMode,
}

impl Render for ScrollbarHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size(px(100.))
            .child(Scrollbar::new(&self.handle).axis(self.axis).mode(self.mode))
    }
}

fn harness(
    cx: &mut TestAppContext,
    axis: ScrollbarAxis,
    mode: ScrollbarMode,
    content_size: Size<Pixels>,
) -> (&mut VisualTestContext, TestHandle) {
    let handle = TestHandle::new(content_size);
    let (_, cx) = cx.add_window_view({
        let handle = handle.clone();
        move |_, _| ScrollbarHarness { handle, axis, mode }
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (cx, handle)
}

#[test]
fn explicit_viewport_bounds_override_handle_bounds() {
    let expected = Bounds::new(point(px(12.), px(24.)), size(px(240.), px(96.)));
    let scrollbar =
        Scrollbar::vertical(&TestHandle::new(size(px(240.), px(480.)))).viewport_bounds(expected);

    assert_eq!(
        scrollbar.resolved_viewport_bounds(Bounds::default()),
        expected
    );
}

#[test]
fn layout_viewport_uses_current_element_bounds() {
    let expected = Bounds::new(point(px(20.), px(30.)), size(px(180.), px(12.)));
    let scrollbar =
        Scrollbar::horizontal(&TestHandle::new(size(px(600.), px(12.)))).viewport_from_layout();

    assert_eq!(scrollbar.resolved_viewport_bounds(expected), expected);
}

#[gpui::test]
fn unstyled_thumb_follows_the_theme_rather_than_a_fixed_colour(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let scrollbar = Scrollbar::new(&TestHandle::new(Size::default()));

        let light = gpui::hsla(0., 0., 0.04, 1.0);
        crate::Theme::global_mut(cx).tokens.colors.foreground = light;
        let (on_light, ..) = scrollbar.styles.style_for_normal(cx);

        let dark = gpui::hsla(0., 0., 0.98, 1.0);
        crate::Theme::global_mut(cx).tokens.colors.foreground = dark;
        let (on_dark, ..) = scrollbar.styles.style_for_normal(cx);

        assert_eq!(on_light, Background::from(light.alpha(0.35)));
        assert_eq!(on_dark, Background::from(dark.alpha(0.35)));
        // The point of the change: a thumb that never moved with the
        // palette was invisible on one of the two surfaces.
        assert_ne!(on_light, on_dark);
    });
}

#[gpui::test]
fn a_styled_thumb_still_beats_the_theme_derived_default(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let chosen = gpui::hsla(0.6, 0.5, 0.5, 1.0);
        crate::Theme::global_mut(cx).tokens.colors.foreground = gpui::hsla(0., 0., 0.98, 1.0);

        let scrollbar = Scrollbar::new(&TestHandle::new(Size::default()))
            .styles(|styles| styles.thumb(|style| style.bg(chosen)));
        let (thumb, ..) = scrollbar.styles.style_for_normal(cx);

        assert_eq!(thumb, Background::from(chosen));
    });
}

#[gpui::test]
fn instance_styles_override_theme_scrollbar_defaults(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let theme_track = gpui::hsla(0.1, 0.2, 0.3, 1.0);
        let theme_thumb = gpui::hsla(0.2, 0.3, 0.4, 1.0);
        let instance_thumb = gpui::hsla(0.3, 0.4, 0.5, 1.0);

        crate::Theme::global_mut(cx).scrollbar = crate::ScrollbarTheme::new()
            .with_mode(ScrollbarMode::Always)
            .with_motion(ScrollbarMotion::default())
            .with_styles(
                ScrollbarStyles::default()
                    .track(|style| style.width(px(13.)).bg(theme_track))
                    .thumb(|style| style.width(px(7.)).bg(theme_thumb)),
            );

        let scrollbar = Scrollbar::new(&TestHandle::new(Size::default()))
            .styles(|styles| styles.thumb(|style| style.bg(instance_thumb)));
        let (thumb, track, _, width, _, _, _) = scrollbar.styles.style_for_normal(cx);

        assert_eq!(thumb, Background::from(instance_thumb));
        assert_eq!(track, theme_track);
        assert_eq!(width, px(7.));
        assert_eq!(scrollbar.styles.track_width(cx), px(13.));
    });
}

#[gpui::test]
fn auto_hide_modes_use_a_six_pixel_resting_thumb(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let handle = TestHandle::new(Size::default());
        let scrolling = Scrollbar::new(&handle).mode(ScrollbarMode::Scrolling);
        let always = Scrollbar::new(&handle).mode(ScrollbarMode::Always);

        assert_eq!(scrolling.styles.style_for_normal(cx).3, px(6.));
        assert_eq!(always.styles.style_for_normal(cx).3, px(6.));
    });
}

#[gpui::test]
fn every_mode_expands_only_for_thumb_hover(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let handle = TestHandle::new(Size::default());
        for mode in [
            ScrollbarMode::Scrolling,
            ScrollbarMode::Hover,
            ScrollbarMode::Always,
        ] {
            let scrollbar = Scrollbar::new(&handle).mode(mode);
            assert_eq!(scrollbar.styles.style_for_normal(cx).3, px(6.));
            assert_eq!(scrollbar.styles.style_for_hovered_bar(cx).3, px(6.));
            assert_eq!(scrollbar.styles.style_for_hovered_thumb(cx).3, px(8.));
        }
    });
}

#[gpui::test]
fn vertical_track_click_updates_vertical_offset(cx: &mut TestAppContext) {
    let (cx, vertical) = harness(
        cx,
        ScrollbarAxis::Vertical,
        ScrollbarMode::Always,
        size(px(100.), px(500.)),
    );
    cx.simulate_click(point(px(95.), px(80.)), Modifiers::default());
    assert!(vertical.offset().y < px(0.));
    assert_eq!(vertical.offset().x, px(0.));
}

#[gpui::test]
fn horizontal_track_click_updates_horizontal_offset(cx: &mut TestAppContext) {
    let (cx, horizontal) = harness(
        cx,
        ScrollbarAxis::Horizontal,
        ScrollbarMode::Always,
        size(px(500.), px(100.)),
    );
    cx.simulate_click(point(px(80.), px(95.)), Modifiers::default());
    assert!(horizontal.offset().x < px(0.));
    assert_eq!(horizontal.offset().y, px(0.));
}

#[gpui::test]
fn no_overflow_has_no_interactive_track(cx: &mut TestAppContext) {
    let (cx, handle) = harness(
        cx,
        ScrollbarAxis::Both,
        ScrollbarMode::Always,
        size(px(100.), px(100.)),
    );
    cx.simulate_click(point(px(95.), px(80.)), Modifiers::default());
    assert_eq!(handle.offset(), Point::default());
}

#[gpui::test]
fn hidden_hover_scrollbar_ignores_track_click(cx: &mut TestAppContext) {
    let (cx, handle) = harness(
        cx,
        ScrollbarAxis::Vertical,
        ScrollbarMode::Hover,
        size(px(100.), px(500.)),
    );
    cx.simulate_click(point(px(95.), px(80.)), Modifiers::default());
    assert_eq!(handle.offset(), Point::default());
}

#[gpui::test]
fn hidden_hover_scrollbar_ignores_thumb_drag(cx: &mut TestAppContext) {
    let (cx, handle) = harness(
        cx,
        ScrollbarAxis::Vertical,
        ScrollbarMode::Hover,
        size(px(100.), px(500.)),
    );
    cx.simulate_mouse_down(
        point(px(95.), px(20.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(px(95.), px(70.)),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(px(95.), px(70.)),
        MouseButton::Left,
        Modifiers::default(),
    );

    assert_eq!(handle.drag_starts.get(), 0);
    assert_eq!(handle.drag_ends.get(), 0);
    assert_eq!(handle.offset(), Point::default());
}

#[gpui::test]
fn hovering_reveals_scrollbar_for_track_interaction(cx: &mut TestAppContext) {
    let (cx, handle) = harness(
        cx,
        ScrollbarAxis::Vertical,
        ScrollbarMode::Hover,
        size(px(100.), px(500.)),
    );
    // Base ships no motion, so the reveal is immediate.
    cx.simulate_mouse_move(point(px(95.), px(50.)), None, Modifiers::default());
    cx.run_until_parked();

    cx.simulate_click(point(px(95.), px(80.)), Modifiers::default());
    assert!(handle.offset().y < px(0.));
}

#[gpui::test]
fn drag_notifications_are_throttled_and_deliver_the_latest_offset(cx: &mut TestAppContext) {
    let handle = TestHandle::new(size(px(100.), px(1000.)));
    let (view, cx) = cx.add_window_view({
        let handle = handle.clone();
        move |_, _| ScrollbarHarness {
            handle,
            axis: ScrollbarAxis::Vertical,
            mode: ScrollbarMode::Always,
        }
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let observed = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let observed = observed.clone();
        let handle = handle.clone();
        cx.observe(&view, move |_, _| {
            observed.borrow_mut().push(handle.offset().y)
        })
    });
    let state = ScrollbarState::default();
    let now = Instant::now();
    let interval = Duration::from_secs_f64(1. / 30.);
    let mut inner = state.get().with_drag_pos(Axis::Vertical, Point::default());
    inner.last_update = now;
    state.set(inner);
    let update = |offset, elapsed, cx: &mut VisualTestContext| {
        handle.set_offset(point(px(0.), px(offset)));
        cx.update(|window, cx| {
            state.notify_drag(now + elapsed, interval, view.entity_id(), window, cx)
        });
        cx.run_until_parked();
    };
    update(-10., Duration::ZERO, cx);
    cx.executor().advance_clock(Duration::from_millis(16));
    update(-20., Duration::from_millis(16), cx);
    update(-30., Duration::from_millis(16), cx);
    // Rendering at 120 Hz must not bypass the configured 30 Hz timer.
    cx.update(|window, cx| {
        window.simulate_next_frame(cx);
    });
    cx.run_until_parked();
    assert!(observed.borrow().is_empty());
    cx.executor().advance_clock(Duration::from_millis(16));
    cx.run_until_parked();
    assert!(observed.borrow().is_empty());
    cx.executor().advance_clock(Duration::from_millis(2));
    cx.run_until_parked();
    assert_eq!(
        *observed.borrow(),
        vec![px(-30.)],
        "one trailing notification must see the newest offset even when movement stops"
    );

    // A second burst gets its own interval, and release invalidates its timer.
    let next = state.get().last_update;
    handle.set_offset(point(px(0.), px(-40.)));
    cx.update(|window, cx| state.notify_drag(next, interval, view.entity_id(), window, cx));
    cx.run_until_parked();
    state.set(state.get().with_unset_drag_pos(Instant::now()));
    handle.set_offset(point(px(0.), px(-50.)));
    cx.update(|_, cx| cx.notify(view.entity_id()));
    assert_eq!(*observed.borrow(), vec![px(-30.), px(-50.)]);
    cx.executor().advance_clock(interval);
    cx.run_until_parked();
    assert_eq!(
        *observed.borrow(),
        vec![px(-30.), px(-50.)],
        "release must not leave a stale trailing notification"
    );
}

#[test]
fn full_track_thumb_does_not_reset_the_scroll_offset() {
    let geometry = ThumbGeometry::new(px(20.), px(40.), px(500.), px(0.), px(4.), px(64.));
    let offset = point(px(0.), px(-100.));
    assert_eq!(
        geometry.drag_offset(
            Axis::Vertical,
            point(px(0.), px(50.)),
            point(px(0.), px(8.)),
            offset
        ),
        offset
    );
}

#[gpui::test]
fn repeated_touch_and_mouse_drags_keep_the_painted_grab_point(cx: &mut TestAppContext) {
    struct Probe {
        scrollbar: Scrollbar,
        painted: Rc<Cell<Bounds<Pixels>>>,
    }
    impl IntoElement for Probe {
        type Element = Self;
        fn into_element(self) -> Self {
            self
        }
    }
    impl Element for Probe {
        type RequestLayoutState = ();
        type PrepaintState = PrepaintState;
        fn id(&self) -> Option<ElementId> {
            Element::id(&self.scrollbar)
        }
        fn source_location(&self) -> Option<&'static Location<'static>> {
            None
        }
        fn request_layout(
            &mut self,
            id: Option<&GlobalElementId>,
            inspector: Option<&InspectorElementId>,
            window: &mut Window,
            cx: &mut App,
        ) -> (LayoutId, ()) {
            self.scrollbar.request_layout(id, inspector, window, cx)
        }
        fn prepaint(
            &mut self,
            id: Option<&GlobalElementId>,
            inspector: Option<&InspectorElementId>,
            bounds: Bounds<Pixels>,
            layout: &mut (),
            window: &mut Window,
            cx: &mut App,
        ) -> PrepaintState {
            let state = self
                .scrollbar
                .prepaint(id, inspector, bounds, layout, window, cx);
            self.painted.set(state.states[0].thumb_fill_bounds);
            state
        }
        fn paint(
            &mut self,
            id: Option<&GlobalElementId>,
            inspector: Option<&InspectorElementId>,
            bounds: Bounds<Pixels>,
            layout: &mut (),
            state: &mut PrepaintState,
            window: &mut Window,
            cx: &mut App,
        ) {
            self.scrollbar
                .paint(id, inspector, bounds, layout, state, window, cx);
        }
    }
    struct Root {
        handle: TestHandle,
        painted: Rc<Cell<Bounds<Pixels>>>,
        axis: ScrollbarAxis,
        viewport: Bounds<Pixels>,
    }
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size(px(400.)).child(Probe {
                scrollbar: Scrollbar::new(&self.handle)
                    .axis(self.axis)
                    .mode(ScrollbarMode::Always)
                    .viewport_bounds(self.viewport)
                    .styles(|style| {
                        style
                            .thumb(|style| style.inset(px(6.)).min_length(px(64.)))
                            .thumb_active(|style| style.inset(px(3.)).min_length(px(72.)))
                    }),
                painted: self.painted.clone(),
            })
        }
    }
    for touch in [true, false] {
        for vertical in [true, false] {
            for (origin, viewport_size, content_size) in [
                (Point::default(), 200., 1000.),
                (point(px(30.), px(40.)), 240., 500.),
            ] {
                let handle = TestHandle::new(size(px(content_size), px(content_size)));
                handle.set_offset(point(px(-100.), px(-100.)));
                let painted = Rc::new(Cell::new(Bounds::default()));
                let (_, cx) = cx.add_window_view({
                    let handle = handle.clone();
                    let painted = painted.clone();
                    move |_, _| Root {
                        handle,
                        painted,
                        axis: if vertical {
                            ScrollbarAxis::Vertical
                        } else {
                            ScrollbarAxis::Both
                        },
                        viewport: Bounds::new(origin, size(px(viewport_size), px(viewport_size))),
                    }
                });
                cx.update(|window, cx| window.draw(cx).clear(cx));
                let initial = painted.get();
                let start = initial.center();
                let grab = if vertical {
                    start.y - initial.origin.y
                } else {
                    start.x - initial.origin.x
                };
                let axis_delta = |value| {
                    if vertical {
                        point(px(0.), px(value))
                    } else {
                        point(px(value), px(0.))
                    }
                };
                let axis_value = |point: Point<Pixels>| if vertical { point.y } else { point.x };
                let started_position = if touch { start + axis_delta(5.) } else { start };
                if touch {
                    cx.simulate_event(TouchDragEvent {
                        phase: TouchPhase::Started,
                        start_position: start,
                        position: started_position,
                    });
                } else {
                    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
                }
                cx.update(|window, cx| window.draw(cx).clear(cx));
                assert!(
                    (axis_value(painted.get().origin) + grab - axis_value(started_position)).abs()
                        < px(0.1),
                    "starting must preserve the grab point and first displacement"
                );
                let mut reference_offset = px(0.);
                let mut offset_per_pixel = 0.;
                for delta in [0., 24., -8., 32., -10., 8., 0.] {
                    let position = start + axis_delta(delta);
                    if touch {
                        cx.simulate_event(TouchDragEvent {
                            phase: TouchPhase::Moved,
                            start_position: start,
                            position,
                        });
                    } else {
                        cx.simulate_mouse_move(
                            position,
                            Some(MouseButton::Left),
                            Modifiers::default(),
                        );
                    }
                    cx.update(|window, cx| window.draw(cx).clear(cx));
                    if delta == 0. {
                        reference_offset = axis_value(handle.offset());
                    }
                    if delta == 24. {
                        offset_per_pixel =
                            (axis_value(handle.offset()) - reference_offset) / px(24.);
                    }
                    let actual = if vertical {
                        painted.get().origin.y + grab
                    } else {
                        painted.get().origin.x + grab
                    };
                    let expected = if vertical { position.y } else { position.x };
                    assert!(
                        (actual - expected).abs() < px(0.1),
                        "touch={touch} vertical={vertical} delta={delta}: painted grab {actual:?}, pointer {expected:?}"
                    );
                }
                // Release contains a final displacement without an intervening move.
                let expected_offset = reference_offset + px(12.) * offset_per_pixel;
                if touch {
                    cx.simulate_event(TouchDragEvent {
                        phase: TouchPhase::Ended,
                        start_position: start,
                        position: start + axis_delta(12.),
                    });
                } else {
                    cx.simulate_mouse_up(
                        start + axis_delta(12.),
                        MouseButton::Left,
                        Modifiers::default(),
                    );
                }
                assert!(
                    (axis_value(handle.offset()) - expected_offset).abs() < px(0.1),
                    "release must flush the last displacement"
                );
                let released_offset = handle.offset();
                cx.update(|window, cx| window.draw(cx).clear(cx));
                assert_eq!(
                    handle.offset(),
                    released_offset,
                    "leaving active styling must not scroll"
                );
            }
        }
    }
}

#[gpui::test]
fn touch_thumb_drag_moves_down_and_cancel_releases_handle(cx: &mut TestAppContext) {
    let (cx, handle) = harness(
        cx,
        ScrollbarAxis::Vertical,
        ScrollbarMode::Always,
        size(px(100.), px(500.)),
    );
    let start_position = point(px(95.), px(20.));
    for (phase, position) in [
        (TouchPhase::Started, start_position),
        (TouchPhase::Moved, point(px(95.), px(45.))),
        (TouchPhase::Cancelled, point(px(95.), px(45.))),
    ] {
        cx.simulate_event(TouchDragEvent {
            phase,
            start_position,
            position,
        });
    }
    assert!(
        handle.offset().y < px(0.),
        "thumb down must scroll toward later content"
    );
    assert_eq!(handle.offset().x, px(0.));
    assert_eq!(handle.drag_starts.get(), 1);
    assert_eq!(handle.drag_ends.get(), 1);
}

#[gpui::test]
fn thumb_drag_notifies_handle_start_and_end(cx: &mut TestAppContext) {
    let (cx, handle) = harness(
        cx,
        ScrollbarAxis::Vertical,
        ScrollbarMode::Always,
        size(px(100.), px(500.)),
    );
    cx.simulate_mouse_down(
        point(px(95.), px(20.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(px(95.), px(70.)),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(px(95.), px(70.)),
        MouseButton::Left,
        Modifiers::default(),
    );

    assert_eq!(handle.drag_starts.get(), 1);
    assert_eq!(handle.drag_ends.get(), 1);
}

#[gpui::test]
fn idle_fade_coalesces_redraws_and_reaches_the_hidden_state(cx: &mut TestAppContext) {
    let tint = gpui::hsla(0.82, 0.9, 0.5, 1.);
    let idle = Duration::from_millis(80);
    cx.update(|cx| {
        crate::Theme::global_mut(cx).scrollbar = crate::ScrollbarTheme::new()
            .with_motion(
                ScrollbarMotion::default()
                    .with_idle(idle)
                    .with_exit(Duration::from_millis(51)),
            )
            .with_styles(ScrollbarStyles::default().thumb(|thumb| thumb.bg(tint)));
    });
    let handle = TestHandle::new(size(px(100.), px(500.)));
    let (view, cx) = cx.add_window_view(|_, _| ScrollbarHarness {
        handle: handle.clone(),
        axis: ScrollbarAxis::Vertical,
        mode: ScrollbarMode::Scrolling,
    });
    let notifications = Rc::new(Cell::new(0));
    let _observation = cx.update(|_, cx| {
        let notifications = notifications.clone();
        cx.observe(&view, move |_, _| {
            notifications.set(notifications.get() + 1)
        })
    });
    let executor = cx.executor();
    let advance = |duration| {
        executor.advance_clock(duration);
        while executor.tick() {}
    };
    let draw_thumb = |window: &mut Window, cx: &mut App| {
        window.draw(cx).clear(cx);
        window
            .painted_quads()
            .into_iter()
            .filter_map(|quad| quad.background.as_solid())
            .find(|color| color.h == tint.h)
            .map_or(0., |color| color.a)
    };
    handle.set_offset(point(px(0.), px(-20.)));
    assert_eq!(cx.update(draw_thumb), 1.);
    advance(idle);
    assert_eq!(cx.update(draw_thumb), 1.);
    for _ in 0..2 {
        advance(Duration::from_millis(6));
        assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 1);
        assert!((0. ..1.).contains(&cx.update(draw_thumb)));
    }
    assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 0);

    notifications.set(0);
    advance(Duration::from_millis(16));
    assert_eq!(notifications.get(), 0);
    let alpha = cx.update(draw_thumb);
    assert!((0. ..1.).contains(&alpha));
    advance(Duration::from_millis(1));
    assert_eq!(notifications.get(), 1);
    assert!(cx.update(draw_thumb) < alpha);

    advance(Duration::from_millis(17));
    assert_eq!(notifications.get(), 2);
    cx.update(draw_thumb);
    advance(Duration::from_millis(5));
    assert_eq!(notifications.get(), 3);
    assert_eq!(cx.update(draw_thumb), 0.);
    advance(Duration::from_millis(20));
    assert_eq!(notifications.get(), 3);
}

#[gpui::test]
fn an_idle_fade_uses_platform_frames_at_the_ordinary_display_rate(cx: &mut TestAppContext) {
    let idle = Duration::from_millis(70);
    cx.update(|cx| {
        crate::Theme::global_mut(cx).scrollbar = crate::ScrollbarTheme::new().with_motion(
            ScrollbarMotion::default()
                .with_idle(idle)
                .with_exit(Duration::from_millis(100)),
        );
    });
    let (cx, handle) = harness(
        cx,
        ScrollbarAxis::Vertical,
        ScrollbarMode::Scrolling,
        size(px(100.), px(500.)),
    );
    handle.set_offset(point(px(0.), px(-20.)));
    let draw = |window: &mut Window, cx: &mut App| window.draw(cx).clear(cx);
    cx.update(draw);
    cx.executor().advance_clock(idle);
    cx.update(draw);
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_millis(16));
        assert_eq!(cx.update(|window, cx| window.simulate_next_frame(cx)), 1);
        cx.update(draw);
    }
}
