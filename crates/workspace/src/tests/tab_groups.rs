use super::*;
use std::io::Write as _;
use std::time::{Duration, Instant};

fn populate(
    workspace: &Entity<Workspace>,
    count: usize,
    grouped: bool,
    window: &mut Window,
    cx: &mut App,
) -> Vec<Entity<Probe>> {
    let tabs: Vec<_> = (0..count)
        .map(|_| {
            let tab = probe(cx, Rc::default());
            workspace.update(cx, |workspace, cx| {
                workspace.add_item(tab.clone(), window, cx);
            });
            tab
        })
        .collect();
    if grouped {
        workspace.update(cx, |workspace, cx| {
            for group in tabs.as_chunks::<4>().0 {
                let first = group[0].entity_id();
                workspace.new_tab_group(first, window, cx);
                for tab in &group[1..] {
                    workspace.group_tab_with(tab.entity_id(), first, window, cx);
                }
            }
        });
    }
    tabs
}

fn activate(workspace: &Entity<Workspace>, tab: &Entity<Probe>, window: &mut Window, cx: &mut App) {
    workspace.update(cx, |workspace, cx| {
        assert!(workspace.activate_item_by_id(tab.entity_id(), window, cx));
    });
}

#[gpui_kit::test]
fn activating_then_ungrouping_a_tab_preserves_focus_order_and_colors(cx: &mut TestAppContext) {
    let (window, workspace) = fixture(cx);
    let tabs = cx
        .update_window(window, |_, window, cx| {
            populate(&workspace, 8, true, window, cx)
        })
        .unwrap();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(("tab-title", tabs[1].entity_id().as_u64()), cx);
    })
    .unwrap();
    cx.update_window(window, |_, window, cx| {
        let current = workspace.read(cx);
        assert_eq!(
            current.active_item(cx).unwrap().item_id(),
            tabs[1].entity_id()
        );
        assert!(tabs[1].read(cx).focus_handle(cx).is_focused(window));
        let colors: Vec<_> = current
            .tabs(cx)
            .iter()
            .map(crate::TabSnapshot::group_color)
            .collect();
        assert!(colors[0].is_some());
        assert!(colors[4].is_some());
        assert_ne!(colors[0], colors[4]);
        assert_eq!(
            colors,
            [colors[0]; 4]
                .into_iter()
                .chain([colors[4]; 4])
                .collect::<Vec<_>>()
        );
        workspace.update(cx, |workspace, cx| {
            workspace.ungroup_tab(tabs[1].entity_id(), window, cx)
        });
        let current = workspace.read(cx);
        let pane = &current.tab_panes(DockPlacement::Center, cx)[0];
        let ids = [0, 2, 3, 1, 4, 5, 6, 7].map(|index| tabs[index].entity_id());
        assert_eq!(pane.items(), ids);
        assert_eq!(
            current.active_item(cx).unwrap().item_id(),
            tabs[1].entity_id()
        );
        assert!(tabs[1].read(cx).focus_handle(cx).is_focused(window));
        let snapshots = current.tabs(cx);
        assert_eq!(snapshots[1].group_color(), None);
        assert_eq!(snapshots[2].group_color(), colors[0]);
        assert_eq!(snapshots[4].group_color(), colors[4]);
    })
    .unwrap();
}

#[gpui_kit::test]
#[ignore = "release profile for tab activation with ordinary and densely grouped docks"]
fn measure_activation_and_draw_in_large_tab_bars(cx: &mut TestAppContext) {
    let (window, workspace) = fixture(cx);
    let grouped = std::env::var_os("NOCTERM_PROFILE_GROUPED_TABS").is_some();
    let size = std::env::var("NOCTERM_PROFILE_TAB_COUNT")
        .map_or(Ok(96), |count| count.parse())
        .unwrap();
    let tabs = cx
        .update_window(window, |_, window, cx| {
            let tabs = populate(&workspace, size, grouped, window, cx);
            window.render_frame(cx);
            tabs
        })
        .unwrap();
    let mut activation = [Duration::ZERO; 301];
    let mut draw = [Duration::ZERO; 301];
    for (index, (activate_time, draw_time)) in activation.iter_mut().zip(&mut draw).enumerate() {
        let tab = &tabs[index % tabs.len()];
        let started = Instant::now();
        cx.update_window(window, |_, window, cx| {
            activate(&workspace, tab, window, cx)
        })
        .unwrap();
        *activate_time = started.elapsed();
        cx.update_window(window, |_, window, cx| {
            let started = Instant::now();
            window.render_frame(cx);
            *draw_time = started.elapsed();
            assert_eq!(
                workspace.read(cx).active_item(cx).unwrap().item_id(),
                tab.entity_id()
            );
            assert!(tab.read(cx).focus_handle(cx).is_focused(window));
        })
        .unwrap();
    }
    activation.sort_unstable();
    draw.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "tabs={size} grouped={grouped} activation_p50={:?} activation_p95={:?} draw_p50={:?} draw_p95={:?}",
        activation[150], activation[285], draw[150], draw[285],
    )
    .unwrap();
}

#[gpui_kit::test]
#[ignore = "release profile for closing a grouped dock while checking focus-handle teardown"]
fn measure_closing_tab_batches_and_releasing_focus(cx: &mut TestAppContext) {
    const BATCH_SIZE: usize = 4;
    let (window, workspace) = fixture(cx);
    let count = std::env::var("NOCTERM_PROFILE_TAB_COUNT")
        .map_or(Ok(96), |count| count.parse::<usize>())
        .unwrap();
    assert!(count >= BATCH_SIZE * 2 && count.is_multiple_of(BATCH_SIZE));
    let (mut tabs, weak_handles) = cx
        .update_window(window, |_, window, cx| {
            let tabs = populate(&workspace, count, true, window, cx);
            window.render_frame(cx);
            let weak_handles: Vec<_> = tabs
                .iter()
                .map(|tab| tab.read(cx).focus_handle(cx).downgrade())
                .collect();
            (tabs, weak_handles)
        })
        .unwrap();
    let mut close_samples = Vec::with_capacity(count / BATCH_SIZE);

    while !tabs.is_empty() {
        let end = tabs.len();
        let start = end - BATCH_SIZE;
        let started = Instant::now();
        tabs.truncate(start);
        cx.update_window(window, |_, window, cx| {
            workspace.update(cx, |workspace, cx| {
                for index in (start..end).rev() {
                    workspace.close_item(index, window, cx);
                }
            });
        })
        .unwrap();
        close_samples.push(started.elapsed());
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
        assert_closed_tab_batch(cx, &workspace, &weak_handles[start..end], start);
    }

    close_samples.sort_unstable();
    let median = close_samples[close_samples.len() / 2];
    let tail = close_samples[(close_samples.len() * 95).div_ceil(100) - 1];
    writeln!(
        std::io::stdout().lock(),
        "tabs={count} batch_size={BATCH_SIZE} close_batch_p50={median:?} close_batch_p95={tail:?}"
    )
    .unwrap();
}

fn assert_closed_tab_batch(
    cx: &mut TestAppContext,
    workspace: &Entity<Workspace>,
    closed: &[gpui_kit::WeakFocusHandle],
    remaining: usize,
) {
    cx.update(|cx| {
        assert_eq!(workspace.read(cx).tabs(cx).len(), remaining);
        assert!(closed.iter().all(|handle| handle.upgrade().is_none()));
    });
}

#[gpui_kit::test]
fn closing_the_focused_tab_group_releases_its_members_and_focuses_the_survivor(
    cx: &mut TestAppContext,
) {
    close_focused_tab_group(cx, 4);
}

#[gpui_kit::test]
#[ignore = "release profile for the native dock's Close Group command"]
fn measure_closing_a_large_tab_group(cx: &mut TestAppContext) {
    let count = std::env::var("NOCTERM_PROFILE_TAB_COUNT")
        .map_or(Ok(96), |count| count.parse::<usize>())
        .unwrap();
    assert!(count >= 2);
    let mut samples = std::array::from_fn::<_, 9, _>(|_| close_focused_tab_group(cx, count));
    samples.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "grouped_tabs={count} close_group_p50={:?} close_group_p95={:?}",
        samples[4],
        samples[8],
    )
    .unwrap();
}

fn close_focused_tab_group(cx: &mut TestAppContext, count: usize) -> Duration {
    let (window, workspace) = fixture(cx);
    let (survivor, group, weak_handles) = cx
        .update_window(window, |_, window, cx| {
            let mut tabs = populate(&workspace, count + 1, false, window, cx);
            let survivor = tabs.remove(0);
            let group = tabs[0].entity_id();
            workspace.update(cx, |workspace, cx| {
                workspace.new_tab_group(group, window, cx);
                for tab in &tabs[1..] {
                    workspace.group_tab_with(tab.entity_id(), group, window, cx);
                }
            });
            activate(&workspace, &tabs[count - 1], window, cx);
            window.render_frame(cx);
            assert!(tabs[count - 1].read(cx).focus_handle(cx).is_focused(window));
            let weak_handles: Vec<_> = tabs
                .iter()
                .map(|tab| tab.read(cx).focus_handle(cx).downgrade())
                .collect();
            (survivor, group, weak_handles)
        })
        .unwrap();
    cx.run_until_parked();

    let started = Instant::now();
    cx.update_window(window, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.close_tab_group(group, window, cx)
        });
    })
    .unwrap();
    let elapsed = started.elapsed();
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    assert_closed_tab_batch(cx, &workspace, &weak_handles, 1);
    cx.update_window(window, |_, window, cx| {
        assert_eq!(
            workspace.read(cx).active_item(cx).unwrap().item_id(),
            survivor.entity_id()
        );
        assert!(survivor.read(cx).focus_handle(cx).is_focused(window));
        window.remove_window();
    })
    .unwrap();
    elapsed
}
