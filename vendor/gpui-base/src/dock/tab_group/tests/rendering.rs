// Modified by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.

use super::super::*;
use super::record_events;
use crate::dock::test_support::log_of;
use gpui::{
    AnyElement, AnyView, AppContext as _, Div, Entity, Modifiers, MouseButton, Stateful,
    StatefulInteractiveElement as _, TestAppContext, VisualTestContext, div, point, size,
};
use std::cell::RefCell;

/// Where `RecordingRenderer` puts its content frame. Deliberately not the
/// window's own origin or size, so a listener on the outer frame would
/// report different bounds.
fn skin_content() -> Bounds<Pixels> {
    Bounds {
        origin: point(px(100.), px(50.)),
        size: size(px(400.), px(300.)),
    }
}

/// A skin that records which hooks base calls, and lays its two frames out
/// at known coordinates so a test can tell them apart by hit geometry.
struct RecordingRenderer {
    calls: Rc<RefCell<Vec<&'static str>>>,
    foreign_drag: Option<DragPanel>,
}

impl RecordingRenderer {
    fn saw(&self, call: &'static str) {
        self.calls.borrow_mut().push(call);
    }
}

impl TabGroupRenderer for RecordingRenderer {
    fn frame(&self, _: &TabGroupContext, _: &mut Window, _: &mut App) -> Stateful<Div> {
        self.saw("frame");
        div().id("skin-frame").relative().size_full()
    }

    fn content_frame(&self, _: &TabGroupContext, _: &mut Window, _: &mut App) -> Stateful<Div> {
        self.saw("content_frame");
        div()
            .id("skin-content")
            .absolute()
            .left(skin_content().origin.x)
            .top(skin_content().origin.y)
            .w(skin_content().size.width)
            .h(skin_content().size.height)
    }

    fn render_tab_bar(&self, group: &TabGroupContext, _: &mut Window, cx: &mut App) -> AnyElement {
        self.saw("tab_bar");
        div()
            .id("skin-tab")
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(80.))
            .h(px(24.))
            .when_some(
                self.foreign_drag
                    .clone()
                    .or_else(|| group.drag_panel(0, cx)),
                |this, drag| {
                    this.on_drag(drag, |drag, offset, _, cx| {
                        drag.set_drag_offset(offset);
                        cx.new(|_| drag.clone())
                    })
                },
            )
            .into_any_element()
    }

    fn render_active_panel(
        &self,
        panel: AnyView,
        _: &TabGroupContext,
        _: &mut Window,
        _: &mut App,
    ) -> AnyElement {
        self.saw("active_panel");
        panel.into_any_element()
    }

    fn render_empty(&self, _: &TabGroupContext, _: &mut Window, _: &mut App) -> Option<AnyElement> {
        self.saw("empty");
        None
    }

    fn render_drop_indicator(
        &self,
        _: DropIndicator,
        _: &mut Window,
        _: &mut App,
    ) -> Option<AnyElement> {
        self.saw("drop_indicator");
        None
    }
}

fn build_skinned_group<'a>(
    names: &[&'static str],
    foreign_drag: Option<DragPanel>,
    cx: &'a mut TestAppContext,
) -> (
    Entity<TabGroup>,
    Rc<RefCell<Vec<&'static str>>>,
    &'a mut VisualTestContext,
) {
    let calls: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let renderer = Rc::new(RecordingRenderer {
        calls: calls.clone(),
        foreign_drag,
    });
    let (group, cx) = cx.add_window_view(|_, cx| {
        TabGroup::new(NodeId::from_u64(1), Some(cx.entity_id()), cx).with_renderer(renderer)
    });

    let names = names.to_vec();
    let log = log_of();
    cx.update(|window, cx| {
        let views: Vec<Arc<dyn PanelView>> = names
            .iter()
            .map(|name| {
                Arc::new(crate::dock::test_support::TestPanel::logging(
                    name, &log, cx,
                )) as _
            })
            .collect();
        group.update(cx, |group, cx| {
            group.set_constraints(TabGroupConstraints::in_split(false), window, cx);
            group.sync_from_tree(views, 0, window, cx);
        });
    });
    cx.run_until_parked();
    calls.borrow_mut().clear();

    (group, calls, cx)
}

/// Press on the skin's tab, start the drag, and move into the right-hand
/// third of `skin_content()`.
fn drag_from_the_tab_into_the_content(cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(
        point(px(20.), px(10.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.simulate_mouse_move(
        point(px(30.), px(14.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.simulate_mouse_move(
        point(px(450.), px(200.)),
        MouseButton::Left,
        Modifiers::none(),
    );
}

/// The composition contract every later renderer copies: which hooks base
/// calls, and in what order.
#[gpui::test]
fn the_renderer_composes_frame_then_tab_bar_then_content(cx: &mut TestAppContext) {
    let (_group, calls, cx) = build_skinned_group(&["a"], None, cx);

    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert_eq!(
        *calls.borrow(),
        vec!["frame", "tab_bar", "content_frame", "active_panel"],
        "the tab bar is a sibling of the content, not a child of it"
    );
}

/// With nothing to display base asks for the empty element instead of the
/// active panel, and never for both.
#[gpui::test]
fn an_empty_group_asks_the_renderer_for_its_empty_state(cx: &mut TestAppContext) {
    let (_group, calls, cx) = build_skinned_group(&[], None, cx);

    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert_eq!(
        *calls.borrow(),
        vec!["frame", "tab_bar", "content_frame", "empty"]
    );
}

/// The drop listeners must sit on the content frame, not the outer frame:
/// a drag over the group resolves against the content frame's own bounds,
/// which the skin — not base — decides.
#[gpui::test]
fn the_content_frame_is_what_a_drag_is_measured_against(cx: &mut TestAppContext) {
    let (group, calls, cx) = build_skinned_group(&["a", "b"], None, cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));

    drag_from_the_tab_into_the_content(cx);

    let indicator = cx
        .update(|_, cx| group.read(cx).drop_indicator)
        .expect("the content frame's drag-move listener ran");

    assert_eq!(
        indicator.bounds(),
        skin_content(),
        "measured against the content frame, not the full-size outer frame"
    );
    assert_eq!(indicator.placement(), Some(Placement::Right));

    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        calls.borrow().contains(&"drop_indicator"),
        "a published indicator is handed to the renderer to draw"
    );
}

#[gpui::test]
fn dragging_a_nested_tab_neither_previews_nor_requests_an_outer_split(cx: &mut TestAppContext) {
    let inner = cx.new(|_| ());
    let drag =
        DragPanel::new(PanelId::from_u64(99), super::elsewhere()).in_area(Some(inner.entity_id()));
    let (group, calls, cx) = build_skinned_group(&["a", "b"], Some(drag), cx);
    let events = record_events(&group, cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));

    drag_from_the_tab_into_the_content(cx);
    cx.update(|window, cx| {
        assert!(cx.has_active_drag());
        window.draw(cx).clear(cx);
    });
    assert!(!calls.borrow().contains(&"drop_indicator"));
    cx.simulate_mouse_up(
        point(px(450.), px(200.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert!(events.borrow().is_empty());
}

/// A drop landing on the content frame reports a move the container can
/// apply, and clears the hover state behind it.
#[gpui::test]
fn dropping_on_the_content_frame_reports_the_move(cx: &mut TestAppContext) {
    let (group, _calls, cx) = build_skinned_group(&["a", "b"], None, cx);
    let events = record_events(&group, cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));

    drag_from_the_tab_into_the_content(cx);
    cx.simulate_mouse_up(
        point(px(450.), px(200.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();

    assert_eq!(events.borrow().len(), 1, "got {:?}", events.borrow());
    assert!(
        events.borrow()[0].ends_with("split 1 Right"),
        "got {:?}",
        events.borrow()
    );
    assert!(cx.update(|_, cx| group.read(cx).drop_indicator.is_none()));
}

/// A real drag over a locked group must resolve nothing: base installs no
/// drop handling on one, so the placement is never computed and the layout
/// tree is never asked to move anything.
#[gpui::test]
fn a_drag_over_a_locked_group_resolves_nothing(cx: &mut TestAppContext) {
    let (group, _calls, cx) = build_skinned_group(&["a", "b"], None, cx);
    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(
                TabGroupConstraints::in_split(false).dock_locked(true),
                window,
                cx,
            )
        })
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    drag_from_the_tab_into_the_content(cx);

    assert!(
        cx.update(|_, cx| group.read(cx).drop_indicator.is_none()),
        "a locked group installs no drag-move listener, so nothing resolved"
    );
}
