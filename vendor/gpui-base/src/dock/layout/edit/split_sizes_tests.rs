// Nocterm: characterize split commits and measure their dependence on tree size.

use super::{NodeId, PaneTree, PanelId, Placement};
use crate::dock::{
    DockArea, DockEvent, DockLayout, PaneRef, PanelInfo, RootKind, test_support::TestPanel,
};

use gpui::{Modifiers, MouseButton, Pixels, TestAppContext, point, px};
use std::{cell::Cell, hint::black_box, rc::Rc, time::Instant};

fn nested_split(descendants: usize) -> PaneTree {
    let mut tree = PaneTree::new(RootKind::Split);
    let anchor = PanelId::from_u64(1);
    tree.split(tree.root().id(), anchor, Placement::Right, None);
    let first = tree.find_panel_node(anchor).unwrap();
    tree.split(first, PanelId::from_u64(2), Placement::Right, None);
    for id in 0..descendants {
        tree.split(
            first,
            PanelId::from_u64(id as u64 + 3),
            Placement::Bottom,
            None,
        );
    }
    let PaneRef::Split { children, .. } = tree.root().kind() else {
        panic!("expected a root split");
    };
    assert_eq!(children.len(), 2);
    tree
}

fn slot_sizes(tree: &PaneTree, node: NodeId) -> &[Option<Pixels>] {
    let PaneRef::Split { sizes, .. } = tree.find_node(node).unwrap().kind() else {
        panic!("expected a split");
    };
    sizes
}

#[test]
fn a_split_size_write_leaves_nested_layouts_alone() {
    let mut tree = nested_split(8);
    let root = tree.root().id();
    let tabs = tree.find_panel_node(PanelId::from_u64(1)).unwrap();
    let PaneRef::Split { children, .. } = tree.root().kind() else {
        panic!("expected a root split");
    };
    let descendants = children.to_vec();
    let sizes = vec![Some(px(220.)), None];
    assert!(tree.set_sizes(root, sizes.clone()).changed());
    assert!(!tree.set_sizes(root, sizes.clone()).changed());
    assert!(!tree.set_sizes(tabs, vec![Some(px(180.))]).changed());
    let removed = PanelId::from_u64(9);
    let removed_node = tree.find_panel_node(removed).unwrap();
    assert_eq!(slot_sizes(&tree, root), &sizes);
    let PaneRef::Split { children, .. } = tree.root().kind() else {
        panic!("expected a root split");
    };
    assert_eq!(children, &descendants);
    assert!(tree.remove_panel(removed).changed());
    assert!(!tree.set_sizes(removed_node, sizes.clone()).changed());
    assert_eq!(slot_sizes(&tree, root), sizes);
}

fn dumped_split(area: &DockArea, app: &gpui::App) -> Vec<Pixels> {
    let PanelInfo::Stack { sizes, .. } = area.dump(app).center.info else {
        panic!("expected a saved split");
    };
    sizes
}

#[gpui::test]
fn dragging_a_split_commits_the_measured_sizes_on_release(cx: &mut TestAppContext) {
    cx.update(|app| {
        let _ = crate::Theme::global_mut(app);
    });
    let (area, cx) =
        cx.add_window_view(|window, cx| DockArea::new("split-commit", None, window, cx));
    cx.update(|window, app| {
        area.update(app, |area, cx| {
            area.set_center(
                DockLayout::h_split()
                    .child(
                        DockLayout::tabs().panel(TestPanel::new("First", cx)),
                        Some(px(300.)),
                    )
                    .child(
                        DockLayout::tabs().panel(TestPanel::new("Second", cx)),
                        Some(px(300.)),
                    ),
                window,
                cx,
            );
        });
    });
    cx.run_until_parked();
    let initial = cx.read(|app| dumped_split(area.read(app), app));
    let changes = Rc::new(Cell::new(0));
    let _subscription = cx.update(|window, app| {
        let changes = changes.clone();
        window.subscribe(&area, app, move |_, event: &DockEvent, _, _| {
            if matches!(event, DockEvent::LayoutChanged) {
                changes.set(changes.get() + 1);
            }
        })
    });
    let seam = initial[0];
    let y = px(72.);
    let modifiers = Modifiers::default();
    cx.simulate_mouse_down(point(seam - px(2.), y), MouseButton::Left, modifiers);
    cx.simulate_mouse_move(point(seam + px(10.), y), Some(MouseButton::Left), modifiers);
    let target = seam + px(40.);
    cx.simulate_mouse_move(point(target, y), Some(MouseButton::Left), modifiers);
    assert_eq!(changes.get(), 0);
    cx.simulate_mouse_up(point(target, y), MouseButton::Left, modifiers);
    cx.run_until_parked();
    let saved = cx.read(|app| dumped_split(area.read(app), app));
    assert_eq!(changes.get(), 1);
    assert_eq!(saved, [target, initial[1] - px(40.)]);
}

#[test]
#[ignore = "manual CPU measurement of a split size commit"]
fn measure_split_size_commits() {
    let descendants = std::env::var("NOCTERM_PROFILE_SPLIT_DESCENDANTS")
        .map(|value| value.parse::<usize>().unwrap())
        .unwrap_or(128);
    let change = std::env::var("NOCTERM_PROFILE_SPLIT_CHANGE").as_deref() != Ok("0");
    let mut tree = nested_split(descendants);
    let root = tree.root().id();
    assert!(
        tree.set_sizes(root, vec![Some(px(210.)), Some(px(300.))])
            .changed()
    );
    let mut samples = Vec::new();
    for _ in 0..101 {
        let started = Instant::now();
        for step in 0..256 {
            let first = if change && step % 2 == 0 { 220. } else { 210. };
            let values = black_box(vec![Some(px(first)), Some(px(300.))]);
            assert_eq!(tree.set_sizes(root, values).changed(), change);
        }
        samples.push(started.elapsed().as_nanos() as f64 / 256.);
    }
    samples.sort_unstable_by(f64::total_cmp);
    assert_eq!(tree.panels().count(), descendants + 2);
    assert_eq!(slot_sizes(&tree, root), &[Some(px(210.)), Some(px(300.))]);
    eprintln!(
        "descendants={descendants} change={change} commit_p50_ns={:.2} commit_p95_ns={:.2}",
        samples[50], samples[95]
    );
}
