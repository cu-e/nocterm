// Added by Nocterm contributors; see NOCTERM.md. Licensed under Apache-2.0.

use std::{
    cell::Cell,
    io::Write as _,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{TestAppContext, VisualTestContext};

use crate::dock::{
    DockArea, DockLayout, DockPlacement, PaneRef, PanelId, TabGroup,
    test_support::{Log, TestPanel, drain, drain_active, log_of},
};

fn open_dock<'a>(
    names: impl IntoIterator<Item = &'static str>,
    log: &Log,
    cx: &'a mut TestAppContext,
) -> (
    gpui::Entity<DockArea>,
    Vec<gpui::Entity<TestPanel>>,
    &'a mut VisualTestContext,
) {
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("tab-selection", None, window, cx));
    let panels = cx.update(|window, cx| {
        let panels: Vec<_> = names
            .into_iter()
            .map(|name| TestPanel::logging(name, log, cx))
            .collect();
        let layout = panels
            .iter()
            .cloned()
            .fold(DockLayout::tabs(), DockLayout::panel);
        area.update(cx, |area, cx| area.set_center(layout, window, cx));
        panels
    });
    cx.run_until_parked();
    (area, panels, cx)
}

#[gpui::test]
fn a_panel_visibility_change_still_invalidates_its_group_after_selection(cx: &mut TestAppContext) {
    let log = log_of();
    let (area, panels, cx) = open_dock(["first", "second"], &log, cx);
    drain(&log);
    let second = PanelId::from(panels[1].entity_id());
    let group = cx.read(|cx| {
        panels[1]
            .read(cx)
            .group
            .as_ref()
            .and_then(|group| group.upgrade())
            .unwrap()
    });
    cx.update(|window, cx| area.update(cx, |area, cx| area.select_panel(second, window, cx)));
    cx.run_until_parked();
    assert_eq!(drain_active(&log), [("first", false), ("second", true)]);

    let invalidated = Rc::new(Cell::new(false));
    let _observation = cx.update(|_, cx| {
        let invalidated = invalidated.clone();
        cx.observe(&group, move |_: gpui::Entity<TabGroup>, _| {
            invalidated.set(true)
        })
    });
    cx.update(|_, cx| panels[1].update(cx, |panel, cx| panel.set_visible(false, cx)));
    cx.run_until_parked();
    assert!(invalidated.get());
    assert_eq!(
        cx.read(|cx| group.read(cx).active_panel(cx).unwrap().panel_name(cx)),
        "first"
    );
    assert!(drain_active(&log).is_empty());
}

#[gpui::test]
#[ignore = "release profile of native dock selection and deferred active-state delivery"]
fn measure_selecting_a_panel_in_a_large_dock(cx: &mut TestAppContext) {
    let size = std::env::var("NOCTERM_PROFILE_TAB_COUNT")
        .map_or(Ok(256usize), |value| value.parse())
        .unwrap();
    assert!(size > 1);
    let log = log_of();
    let (area, panels, cx) = open_dock(std::iter::repeat_n("tab", size), &log, cx);
    drain(&log);
    let ids: Vec<_> = panels
        .iter()
        .map(|panel| PanelId::from(panel.entity_id()))
        .collect();
    let mut selection = [Duration::ZERO; 301];
    let mut settled = [Duration::ZERO; 301];
    for (step, (selection, settled)) in selection.iter_mut().zip(&mut settled).enumerate() {
        let ix = (step + 1) % size;
        let started = Instant::now();
        cx.update(|window, cx| area.update(cx, |area, cx| area.select_panel(ids[ix], window, cx)));
        *selection = started.elapsed();
        cx.run_until_parked();
        *settled = started.elapsed();
        assert_eq!(drain_active(&log), [("tab", false), ("tab", true)]);
    }
    cx.read(|cx| {
        let layout = area.read(cx).layout(DockPlacement::Center).unwrap();
        let node = layout
            .find_node(layout.find_panel_node(ids[0]).unwrap())
            .unwrap();
        let PaneRef::Tabs { panels, active_ix } = node.kind() else {
            panic!("expected a tab group");
        };
        assert_eq!(panels, ids);
        assert_eq!(active_ix, selection.len() % size);
    });
    selection.sort_unstable();
    settled.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "tabs={size} selection_p50={:?} selection_p95={:?} settled_p50={:?} settled_p95={:?}",
        selection[150],
        selection[285],
        settled[150],
        settled[285],
    )
    .unwrap();
}
