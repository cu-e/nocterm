use super::*;
use crate::{SessionSpec, test_support::SessionProbe};
use std::io::Write as _;

pub(super) fn spec(index: usize) -> SessionSpec {
    SessionSpec {
        options: Default::default(),
        title: format!("Terminal {index}").into(),
        profile: None,
        target: nocterm_session::Target::parse("user@example.test", None).unwrap(),
        auth: Default::default(),
        launch: None,
        credential: None,
        jumps: Vec::new(),
    }
}

fn populate(
    workspace: &Entity<Workspace>,
    count: usize,
    window: &mut Window,
    cx: &mut App,
) -> Vec<Entity<SessionProbe>> {
    workspace.update(cx, |workspace, cx| {
        let items: Vec<_> = (0..count)
            .map(|index| {
                let item = SessionProbe::new(spec(index), true, cx);
                if index % 8 == 7 {
                    item.update(cx, |item, cx| item.set_local(true, cx));
                    workspace.add_local_terminal(item.clone(), window, cx);
                } else {
                    workspace.add_item(item.clone(), window, cx);
                }
                item
            })
            .collect();
        for index in [4, 12, 24, 48] {
            if let Some(item) = items.get(index) {
                workspace.split_item(item.entity_id(), Placement::Right, window, cx);
            }
        }
        assert!(workspace.activate_item_by_id(items[0].entity_id(), window, cx));
        items
    })
}

#[gpui_kit::test]
#[ignore = "manual release profile of full tab and terminal projections"]
fn measure_workspace_tab_projections(cx: &mut TestAppContext) {
    let count = std::env::var("NOCTERM_PROFILE_TAB_COUNT")
        .map_or(Ok(128), |count| count.parse::<usize>())
        .unwrap();
    let (window, workspace) = fixture(cx);
    let items = cx
        .update_window(window, |_, window, cx| {
            populate(&workspace, count, window, cx)
        })
        .unwrap();
    cx.run_until_parked();
    for mode in ["terminals", "snapshots", "panes", "active"] {
        for sample in 0..7 {
            let start = std::time::Instant::now();
            cx.update(|cx| {
                for _ in 0..128 {
                    let workspace = workspace.read(cx);
                    match mode {
                        "terminals" => {
                            assert_eq!(std::hint::black_box(workspace.terminals(cx)).len(), count)
                        }
                        "snapshots" => {
                            assert_eq!(std::hint::black_box(workspace.tabs(cx)).len(), count)
                        }
                        "panes" => assert_eq!(
                            std::hint::black_box(workspace.tab_panes(DockPlacement::Center, cx))
                                .iter()
                                .map(|pane| pane.items().len())
                                .sum::<usize>()
                                + workspace
                                    .tab_panes(DockPlacement::Bottom, cx)
                                    .iter()
                                    .map(|pane| pane.items().len())
                                    .sum::<usize>(),
                            count
                        ),
                        _ => assert_eq!(
                            std::hint::black_box(workspace.active_terminal(cx)),
                            Some(items[0].entity_id())
                        ),
                    }
                }
            });
            writeln!(
                std::io::stdout().lock(),
                "mode={mode} sample={sample} tabs={count} elapsed_ns={}",
                start.elapsed().as_nanos()
            )
            .unwrap();
        }
    }
}

#[gpui_kit::test]
fn projections_keep_native_pane_membership_alias_and_background_identity(cx: &mut TestAppContext) {
    let (window, workspace) = fixture(cx);
    let items = cx
        .update_window(window, |_, window, cx| populate(&workspace, 16, window, cx))
        .unwrap();
    let background = cx
        .update_window(window, |_, window, cx| {
            workspace.update(cx, |workspace, cx| {
                let item = SessionProbe::new(spec(16), true, cx);
                workspace.add_background_item(item.clone(), window, cx);
                workspace.rename_active_tab(window, cx);
                item
            })
        })
        .unwrap();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.press("ctrl-a", cx);
        window.input("Renamed", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let ws = workspace.read(cx);
        let terminals = ws.terminals(cx);
        assert_eq!(terminals.len(), 17);
        assert_eq!(terminals[0].item, items[0].entity_id());
        assert_eq!(terminals[0].title.as_ref(), "Renamed");
        assert!(terminals[0].active);
        assert_eq!(ws.active_terminal(cx), Some(items[0].entity_id()));
        assert!(
            terminals
                .iter()
                .find(|entry| entry.item == items[7].entity_id())
                .unwrap()
                .bottom
        );
        assert!(terminals.last().unwrap().background);
        assert_eq!(terminals.last().unwrap().item, background.entity_id());
        let tabs = ws.tabs(cx);
        assert_eq!(tabs[0].alias(), Some("Renamed"));
        assert_pane_locations(ws, &tabs, cx);
    });
    cx.update_window(window, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            assert!(workspace.show_background_session(background.entity_id(), window, cx));
            workspace.toggle_local_terminal(window, cx);
        })
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let ws = workspace.read(cx);
        let terminals = ws.terminals(cx);
        let promoted = terminals
            .iter()
            .find(|entry| entry.item == background.entity_id())
            .unwrap();
        assert!(!promoted.background);
        assert!(promoted.active);
        assert_eq!(ws.active_terminal(cx), Some(background.entity_id()));
        assert!(
            terminals
                .iter()
                .find(|entry| entry.item == items[7].entity_id())
                .unwrap()
                .bottom
        );
        assert!(
            !ws.tabs(cx)
                .iter()
                .find(|tab| tab.id() == items[7].entity_id())
                .unwrap()
                .is_visible()
        );
    });
}

fn assert_pane_locations(ws: &Workspace, tabs: &[crate::TabSnapshot], cx: &App) {
    for placement in [DockPlacement::Center, DockPlacement::Bottom] {
        for pane in ws.tab_panes(placement, cx) {
            for item in pane.items() {
                let tab = tabs.iter().find(|tab| tab.id() == *item).unwrap();
                assert_eq!(tab.location(), Some((placement, pane.node())));
            }
        }
    }
}
