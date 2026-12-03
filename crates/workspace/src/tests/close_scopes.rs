//! Close scopes follow the clicked native pane and visual order.
use super::*;
use std::io::Write as _;

#[gpui_kit::test]
fn close_scopes_follow_reordered_pane_tabs_and_do_not_close_other_panes(cx: &mut TestAppContext) {
    use crate::TabCloseScope;
    let (window, workspace) = fixture(cx);
    let closes = Rc::new(Cell::new(0));
    cx.update_window(window, |_, window, cx| {
        let a = probe(cx, closes.clone());
        let b = probe(cx, closes.clone());
        let c = probe(cx, closes.clone());
        let isolated = probe(cx, closes.clone());
        workspace.update(cx, |workspace, cx| {
            for item in [&a, &b, &c, &isolated] {
                workspace.add_item(item.clone(), window, cx);
            }
            workspace.split_active(Placement::Right, window, cx);
            workspace.activate_item_by_id(c.entity_id(), window, cx);
            workspace.move_active_tab(-1, window, cx); // a, c, b
            workspace.activate_item_by_id(isolated.entity_id(), window, cx);
            assert_eq!(
                workspace.tabs_to_close(c.entity_id(), TabCloseScope::Left, cx),
                [a.entity_id()]
            );
            assert_eq!(
                workspace.tabs_to_close(c.entity_id(), TabCloseScope::Right, cx),
                [b.entity_id()]
            );
            assert_eq!(
                workspace.tabs_to_close(c.entity_id(), TabCloseScope::Others, cx),
                [a.entity_id(), b.entity_id()]
            );
            workspace.close_tabs(c.entity_id(), TabCloseScope::Others, window, cx);
            assert_eq!(
                workspace.active_item(cx).unwrap().item_id(),
                isolated.entity_id()
            );
            assert_eq!(workspace.tabs(cx).len(), 2);
            assert_eq!(groups(workspace, cx), 2);
            assert_eq!(closes.get(), 2);
            let local = probe(cx, Rc::new(Cell::new(0)));
            workspace.set_local_terminal(local, window, cx);
            workspace.close_tabs(c.entity_id(), TabCloseScope::All, window, cx);
            assert!(workspace.items(cx).next().is_none());
            assert!(workspace.selected_local_terminal(cx).is_some());
            assert!(workspace.dock_region_present(DockPlacement::Bottom, cx));
            assert_eq!(closes.get(), 4);
        });
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        closes.get(),
        4,
        "native deferred removal must not close twice"
    );
}

#[gpui_kit::test]
fn closing_other_tabs_preserves_the_neighboring_pane_and_focused_tab(cx: &mut TestAppContext) {
    close_other_tabs_in_split(cx, 4);
}

#[gpui_kit::test]
#[ignore = "release profile for Close Others beside a second populated pane"]
fn measure_close_others_in_two_dense_panes(cx: &mut TestAppContext) {
    let count = std::env::var("NOCTERM_PROFILE_TAB_COUNT")
        .map_or(Ok(96), |count| count.parse::<usize>())
        .unwrap();
    assert!(count >= 2);
    let mut samples = std::array::from_fn::<_, 5, _>(|_| close_other_tabs_in_split(cx, count));
    samples.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "tabs_per_pane={count} close_others_p50={:?} close_others_max={:?}",
        samples[2],
        samples[4],
    )
    .unwrap();
}

fn close_other_tabs_in_split(cx: &mut TestAppContext, count: usize) -> std::time::Duration {
    let (window, workspace) = fixture(cx);
    let closes = Rc::new(Cell::new(0));
    let (keep, neighbor_ids) = cx
        .update_window(window, |_, window, cx| {
            let left: Vec<_> = (0..count).map(|_| probe(cx, closes.clone())).collect();
            let right: Vec<_> = (0..count).map(|_| probe(cx, closes.clone())).collect();
            let keep = left[0].clone();
            let neighbor_ids: Vec<_> = right.iter().map(Entity::entity_id).collect();
            workspace.update(cx, |workspace, cx| {
                for tab in left.into_iter().chain(right) {
                    let split = tab.entity_id() == neighbor_ids[0];
                    workspace.add_item(tab, window, cx);
                    if split {
                        workspace.split_active(Placement::Right, window, cx);
                    }
                }
                assert!(workspace.activate_item_by_id(keep.entity_id(), window, cx));
            });
            window.render_frame(cx);
            (keep, neighbor_ids)
        })
        .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        let panes = workspace.read(cx).tab_panes(DockPlacement::Center, cx);
        assert_eq!(panes[0].items().len(), count);
        assert_eq!(panes[1].items(), neighbor_ids);
        assert!(keep.read(cx).focus_handle(cx).is_focused(window));
    })
    .unwrap();

    let started = std::time::Instant::now();
    cx.update_window(window, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.close_tabs(keep.entity_id(), crate::TabCloseScope::Others, window, cx);
        });
    })
    .unwrap();
    let elapsed = started.elapsed();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let panes = workspace.read(cx).tab_panes(DockPlacement::Center, cx);
        assert_eq!(panes.len(), 2);
        assert_eq!(panes[0].items(), [keep.entity_id()]);
        assert_eq!(panes[1].items(), neighbor_ids);
        assert!(keep.read(cx).focus_handle(cx).is_focused(window));
        window.remove_window();
    })
    .unwrap();
    assert_eq!(closes.get(), count - 1);
    elapsed
}
