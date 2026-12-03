// Moved by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.

use std::cell::RefCell;

use gpui::{Entity, TestAppContext, VisualTestContext, point, size};

use super::*;
use crate::dock::test_support::{PanelSignal, build_group, drain, drain_active, log_of, panel_id};

/// The node `build_group` gives its group.
fn group_node() -> NodeId {
    NodeId::from_u64(1)
}

fn elsewhere() -> NodeId {
    NodeId::from_u64(7)
}

fn content_bounds() -> Bounds<Pixels> {
    Bounds {
        origin: point(px(0.), px(0.)),
        size: size(px(400.), px(300.)),
    }
}

/// Collect the group's outgoing intents as readable strings, so an
/// assertion reads as the sentence the event means.
fn record_events(group: &Entity<TabGroup>, cx: &mut VisualTestContext) -> Rc<RefCell<Vec<String>>> {
    let events: Rc<RefCell<Vec<String>>> = Rc::default();
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(group, move |_, event: &TabGroupEvent, _| {
            sink.borrow_mut().push(describe(event));
        })
        .detach();
    });
    events
}

fn describe(event: &TabGroupEvent) -> String {
    match event {
        TabGroupEvent::Drop {
            panel,
            source,
            target,
        } => match target {
            InsertTarget::Tabs { node, ix, activate } => format!(
                "drop panel {} from {} into tabs {} at {:?} activate={}",
                panel.as_u64(),
                source.as_u64(),
                node.as_u64(),
                ix,
                activate
            ),
            InsertTarget::Split {
                node, placement, ..
            } => format!(
                "drop panel {} from {} split {} {}",
                panel.as_u64(),
                source.as_u64(),
                node.as_u64(),
                placement
            ),
        },
        TabGroupEvent::DragDrop { target, .. } => format!(
            "item onto {} at {:?}",
            target.node().as_u64(),
            target.placement()
        ),
        TabGroupEvent::ClosePanel { panel } => format!("close {}", panel.as_u64()),
        TabGroupEvent::ActiveChanged { ix } => format!("active {ix}"),
        TabGroupEvent::ZoomIn { .. } => "zoom in".into(),
        TabGroupEvent::ZoomOut { .. } => "zoom out".into(),
    }
}

#[gpui::test]
fn a_group_announces_its_first_panel_active(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, panels, cx) = build_group(&log, &["a"], cx);
    cx.run_until_parked();

    assert_eq!(drain_active(&log), vec![("a", true)]);
    let _ = (group, panels);
}

#[gpui::test]
fn selecting_another_tab_deactivates_then_activates(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a", "b"], cx);
    cx.run_until_parked();
    drain_active(&log);

    cx.update(|window, cx| {
        group.update(cx, |group, cx| group.select_tab(1, window, cx));
    });
    cx.run_until_parked();

    assert_eq!(drain_active(&log), vec![("a", false), ("b", true)]);
}

#[gpui::test]
fn the_context_snapshots_the_group_state(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a", "b"], cx);

    let seen = cx.update(|_, cx| {
        group.update(cx, |group, cx| {
            let context = group.context(cx);
            (
                context.panels().len(),
                context.active_ix(),
                context.is_zoomed(),
            )
        })
    });

    assert_eq!(seen, (2, 0, false));
}

/// A panel hidden while it holds the displayed slot is still the panel
/// told it is active; only what gets drawn falls back to a visible one.
#[gpui::test]
fn a_hidden_displayed_panel_is_still_the_active_one(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, panels, cx) = build_group(&log, &["a", "b"], cx);
    cx.update(|_, cx| {
        panels[0].update(cx, |panel, cx| panel.set_visible(false, cx));
    });
    cx.run_until_parked();

    assert_eq!(drain_active(&log), vec![("a", true)]);
    assert_eq!(
        cx.update(|_, cx| group.read(cx).active_panel(cx).unwrap().panel_name(cx)),
        "b",
        "rendering falls back to the first visible panel"
    );
}

/// `on_removed` is a departing panel's deactivation signal, so the group
/// must not also announce `false` to it.
#[gpui::test]
fn a_panel_dropped_from_the_group_is_never_told_it_went_inactive(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, panels, cx) = build_group(&log, &["a", "b"], cx);
    cx.run_until_parked();
    drain(&log);

    cx.update(|window, cx| {
        let remaining: Vec<Arc<dyn PanelView>> = vec![Arc::new(panels[1].clone())];
        group.update(cx, |group, cx| {
            group.sync_from_tree(remaining, 0, window, cx)
        });
    });
    cx.run_until_parked();

    assert_eq!(drain_active(&log), vec![("b", true)]);
}

#[gpui::test]
fn selecting_a_tab_that_is_not_there_changes_nothing(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a", "b"], cx);
    cx.run_until_parked();
    drain_active(&log);
    let events = record_events(&group, cx);

    cx.update(|window, cx| {
        group.update(cx, |group, cx| group.select_tab(5, window, cx));
    });
    cx.run_until_parked();

    assert_eq!(cx.update(|_, cx| group.read(cx).active_ix()), 0);
    assert!(events.borrow().is_empty());
    assert!(drain_active(&log).is_empty());
}

#[gpui::test]
fn a_locked_group_can_be_neither_dragged_nor_dropped_into(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a", "b"], cx);

    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(TabGroupConstraints::in_split(false), window, cx)
        })
    });
    let unlocked = cx.update(|_, cx| {
        let context = group.read(cx).context(cx);
        (context.is_draggable(), context.is_droppable())
    });
    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(
                TabGroupConstraints::in_split(false).dock_locked(true),
                window,
                cx,
            )
        })
    });
    let locked = cx.update(|_, cx| {
        let context = group.read(cx).context(cx);
        (context.is_draggable(), context.is_droppable())
    });

    assert_eq!(unlocked, (true, true));
    assert_eq!(locked, (false, false));
}

/// Zoom retains the same native reorder and drop affordances.
#[gpui::test]
fn a_zoomed_group_keeps_tab_drag_and_drop(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a", "b"], cx);

    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(TabGroupConstraints::in_split(false), window, cx);
            group.set_zoomed(true, window, cx);
        })
    });

    assert!(cx.update(|_, cx| group.read(cx).context(cx).is_droppable()));
    assert!(cx.update(|_, cx| group.read(cx).context(cx).is_draggable()));
    assert!(!cx.update(|_, cx| group.read(cx).context(cx).is_locked()));
}

/// Dragging the last visible panel out of the only group would leave the
/// dock empty and undroppable, so it is refused.
#[gpui::test]
fn the_only_groups_last_visible_panel_cannot_be_dragged_out(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a"], cx);

    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(TabGroupConstraints::in_split(true), window, cx)
        })
    });
    let alone = cx.update(|_, cx| group.read(cx).context(cx).is_draggable());
    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(TabGroupConstraints::in_split(false), window, cx)
        })
    });
    let beside_others = cx.update(|_, cx| group.read(cx).context(cx).is_draggable());

    assert!(!alone);
    assert!(beside_others);
}

#[gpui::test]
fn a_panel_from_another_group_lands_as_one_move(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a"], cx);
    let events = record_events(&group, cx);

    let drag = DragPanel::new(PanelId::from_u64(99), elsewhere());
    cx.update(|_, cx| {
        group.update(cx, |group, cx| group.on_drop(&drag, None, true, cx));
    });
    cx.run_until_parked();

    assert_eq!(
        *events.borrow(),
        vec!["drop panel 99 from 7 into tabs 1 at None activate=true"]
    );
}

#[gpui::test]
fn dropping_a_panel_back_onto_its_own_group_is_ignored(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, panels, cx) = build_group(&log, &["a", "b"], cx);
    let events = record_events(&group, cx);

    let panel = panel_id(&panels[0], cx);
    let drag = DragPanel::new(panel, group_node());
    cx.update(|_, cx| {
        group.update(cx, |group, cx| group.on_drop(&drag, None, true, cx));
    });
    cx.run_until_parked();

    assert!(events.borrow().is_empty());
}

#[gpui::test]
fn a_hovering_split_turns_a_drop_into_a_split(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a"], cx);
    let events = record_events(&group, cx);

    let drag = DragPanel::new(PanelId::from_u64(99), elsewhere());
    cx.update(|_, cx| {
        group.update(cx, |group, cx| {
            group.sync_drop_placeholder(
                content_bounds(),
                Some(Placement::Right),
                drag.drag_session_id(),
                DropPlaceholderBounds::for_placement(content_bounds(), None),
                cx,
            );
            group.on_drop(&drag, None, true, cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(*events.borrow(), vec!["drop panel 99 from 7 split 1 Right"]);
}

/// The tab bar reports the slot a drop landed on, and a slot always means
/// "into these tabs" however the content area had resolved the cursor.
#[gpui::test]
fn a_tab_slot_overrides_the_hovering_split(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a"], cx);
    let events = record_events(&group, cx);

    let drag = DragPanel::new(PanelId::from_u64(99), elsewhere());
    cx.update(|_, cx| {
        group.update(cx, |group, cx| {
            group.sync_drop_placeholder(
                content_bounds(),
                Some(Placement::Right),
                drag.drag_session_id(),
                DropPlaceholderBounds::for_placement(content_bounds(), None),
                cx,
            );
            group.on_drop(&drag, Some(0), true, cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(
        *events.borrow(),
        vec!["drop panel 99 from 7 into tabs 1 at Some(0) activate=true"]
    );
}

/// A lone panel splitting out of its own group would empty that group and
/// refill it, which is no move at all.
#[gpui::test]
fn a_lone_panel_cannot_split_out_of_its_own_group(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, panels, cx) = build_group(&log, &["a"], cx);
    let events = record_events(&group, cx);

    let drag = DragPanel::new(panel_id(&panels[0], cx), group_node());
    cx.update(|_, cx| {
        group.update(cx, |group, cx| {
            group.sync_drop_placeholder(
                content_bounds(),
                Some(Placement::Right),
                drag.drag_session_id(),
                DropPlaceholderBounds::for_placement(content_bounds(), None),
                cx,
            );
            group.on_drop(&drag, None, true, cx);
        });
    });
    cx.run_until_parked();

    assert!(events.borrow().is_empty());
}

#[gpui::test]
fn the_placeholder_replays_only_when_the_target_moves(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a"], cx);
    let bounds = content_bounds();
    let source = DropPlaceholderBounds::new(point(px(10.), px(10.)), size(px(96.), px(30.)));

    let sync = |placement: Option<Placement>, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            group.update(cx, |group, cx| {
                group.sync_drop_placeholder(bounds, placement, 42, source, cx);
                group.drop_indicator.unwrap()
            })
        })
    };

    let first = sync(Some(Placement::Left), cx);
    let again = sync(Some(Placement::Left), cx);
    let moved = sync(Some(Placement::Right), cx);

    assert_eq!(first.epoch(), 0);
    assert_eq!(first.from(), source, "the first run flies in from the drag");
    assert_eq!(again.epoch(), 0, "an unchanged target keeps animating");
    assert_eq!(again.from(), source);
    assert_eq!(moved.epoch(), 1, "a moved target replays from where it was");
    assert_eq!(moved.from(), first.to());
    assert_eq!(
        moved.to(),
        DropPlaceholderBounds::for_placement(bounds, Some(Placement::Right))
    );
}

/// The indicator is hit state, not a latch: a drag cancelled while
/// hovering must not leave the placeholder painted.
#[gpui::test]
fn the_indicator_is_withheld_when_no_drag_is_in_flight(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a"], cx);

    let (stored, published) = cx.update(|_, cx| {
        group.update(cx, |group, cx| {
            group.sync_drop_placeholder(
                content_bounds(),
                Some(Placement::Top),
                42,
                DropPlaceholderBounds::for_placement(content_bounds(), None),
                cx,
            );
            (
                group.drop_indicator.is_some(),
                group.context(cx).drop_indicator().is_some(),
            )
        })
    });

    assert!(stored);
    assert!(!published);
}

#[gpui::test]
fn a_host_drag_reports_the_group_and_the_edge_it_resolved(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a"], cx);
    let events = record_events(&group, cx);

    cx.update(|_, cx| {
        group.update(cx, |group, cx| {
            group.emit_drag_drop(&AnyDrag::new(7u32), Some(Placement::Bottom), cx)
        });
    });
    cx.run_until_parked();

    assert_eq!(*events.borrow(), vec!["item onto 1 at Some(Bottom)"]);
}

#[gpui::test]
fn closing_asks_the_container_rather_than_editing_the_group(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, panels, cx) = build_group(&log, &["a", "b"], cx);
    let events = record_events(&group, cx);
    let panel = panel_id(&panels[1], cx);

    cx.update(|_, cx| {
        group.update(cx, |group, cx| {
            group.close_panel(panel, cx);
            // A panel that is not a member is not this group's to close.
            group.close_panel(PanelId::from_u64(4242), cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(*events.borrow(), vec![format!("close {}", panel.as_u64())]);
    assert_eq!(
        cx.update(|_, cx| group.read(cx).panels().len()),
        2,
        "the group still holds both panels until the container edits the tree"
    );
}

#[gpui::test]
fn zooming_toggles_and_tells_the_displayed_panel(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a"], cx);
    let events = record_events(&group, cx);

    cx.update(|window, cx| group.update(cx, |group, cx| group.toggle_zoom(window, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| group.update(cx, |group, cx| group.toggle_zoom(window, cx)));
    cx.run_until_parked();

    assert_eq!(*events.borrow(), vec!["zoom in", "zoom out"]);
    assert!(!cx.update(|_, cx| group.read(cx).is_zoomed()));
    assert_eq!(
        drain(&log)
            .into_iter()
            .filter(|(_, signal)| matches!(signal, PanelSignal::Zoomed(_)))
            .collect::<Vec<_>>(),
        vec![
            ("a", PanelSignal::Zoomed(true)),
            ("a", PanelSignal::Zoomed(false))
        ],
        "the old TabPanel sent this to itself, where the default no-op swallowed it"
    );
}

/// `Dock::new` marks a dock's last group unclosable so the dock cannot be
/// emptied out from under itself.
#[gpui::test]
fn a_group_the_container_sealed_shut_refuses_to_close(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, panels, cx) = build_group(&log, &["a", "b"], cx);
    let events = record_events(&group, cx);
    let panel = panel_id(&panels[0], cx);

    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(
                TabGroupConstraints::in_split(false).closable(false),
                window,
                cx,
            );
            group.close_panel(panel, cx);
        })
    });
    cx.run_until_parked();

    assert!(!cx.update(|_, cx| group.read(cx).context(cx).is_closable()));
    assert!(events.borrow().is_empty());
}

/// The last visible panel of the only group has nowhere to go, so it is
/// not closable either — closing it would empty the region out from under
/// itself. Placing a sibling beside the group makes the same panel
/// closable again, which is what pins the reason to `alone` rather than to
/// something else the sealed default also forbids.
#[gpui::test]
fn the_only_groups_last_panel_is_not_closable(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a"], cx);

    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(TabGroupConstraints::in_split(true), window, cx)
        })
    });
    let alone = cx.update(|_, cx| group.read(cx).context(cx).is_closable());

    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(TabGroupConstraints::in_split(false), window, cx)
        })
    });
    let beside_a_sibling = cx.update(|_, cx| group.read(cx).context(cx).is_closable());

    assert!(!alone);
    assert!(beside_a_sibling);
}

/// Collapsing takes the displayed panel off screen, and the active-state
/// contract counts that as no panel being displayed.
#[gpui::test]
fn collapsing_deactivates_the_displayed_panel_and_expanding_restores_it(cx: &mut TestAppContext) {
    let log = log_of();
    let (group, _panels, cx) = build_group(&log, &["a", "b"], cx);
    cx.run_until_parked();
    assert_eq!(drain_active(&log), vec![("a", true)]);

    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(
                TabGroupConstraints::in_split(false).collapsed(true),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert_eq!(drain_active(&log), vec![("a", false)]);

    cx.update(|window, cx| {
        group.update(cx, |group, cx| {
            group.set_constraints(TabGroupConstraints::in_split(false), window, cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(drain_active(&log), vec![("a", true)]);
}

mod rendering;
mod selection;

#[gpui::test]
fn dock_membership_changes_keep_only_live_panel_observations(cx: &mut TestAppContext) {
    use crate::dock::{DockArea, DockPlacement, test_support::TestPanel};
    use std::cell::Cell;

    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("observed-dock", None, window, cx));
    let (survivor, removed, notifications, _observation) = cx.update(|window, cx| {
        let survivor = TestPanel::new("survivor", cx);
        let removed = TestPanel::new("removed", cx);
        area.update(cx, |area, cx| {
            for panel in [&survivor, &removed] {
                area.add_panel(panel.clone(), DockPlacement::Center, None, window, cx);
            }
        });
        // The panel received the group handle through Panel::on_added_to.
        let group = survivor
            .read(cx)
            .group
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .unwrap();
        let notifications = Rc::new(Cell::new(0));
        let observed = notifications.clone();
        let observation = cx.observe(&group, move |_, _| observed.set(observed.get() + 1));
        (survivor, removed, notifications, observation)
    });

    cx.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.remove_panel(removed.clone(), window, cx)
        });
    });
    cx.run_until_parked();
    notifications.set(0);
    cx.update(|_, cx| removed.update(cx, |_, cx| cx.notify()));
    assert_eq!(notifications.get(), 0);
    cx.update(|_, cx| survivor.update(cx, |_, cx| cx.notify()));
    assert_eq!(notifications.get(), 1);
}
