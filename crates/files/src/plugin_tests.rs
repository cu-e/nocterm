//! The Explorer registers under its descriptors and the toggle action drives that id.
use super::*;
use crate::plugin::{EXPLORER, TRANSFERS};
use gpui_kit::{AppContext as _, Focusable as _};
use nocterm_ui::contribution_icon;
use nocterm_workspace::test_support::{
    CORE_PANEL, TEST_CORE, TestPanel, Toggle, toggle_presentation,
};

fn registered(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>) {
    let (window, workspace, _, _, installed) =
        panel_fixture_with_installation(cx, Arc::new(FakeFs), fixture_deps());
    cx.update_window(window, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            crate::register(&installed, workspace, window, cx).unwrap();
        });
    })
    .unwrap();
    cx.run_until_parked();
    (window, workspace)
}

#[gpui_kit::test]
fn the_sidebar_toggle_shows_the_descriptors_title_and_icon(cx: &mut TestAppContext) {
    let (_, workspace) = registered(cx);
    cx.update(|cx| {
        let workspace = workspace.read(cx);
        assert!(workspace.is_registered(&EXPLORER.id));
        assert!(workspace.is_registered(&TRANSFERS.id));
        assert_eq!(
            toggle_presentation(workspace, Toggle::Navigation(0), cx),
            Some((EXPLORER.title.into(), contribution_icon(EXPLORER.icon)))
        );
    });
}

#[gpui_kit::test]
fn the_toggle_action_hides_the_shown_explorer_and_shows_it_again(cx: &mut TestAppContext) {
    let (window, workspace) = registered(cx);
    let dispatch = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            window.focus(&workspace.read(cx).focus_handle(cx), cx);
            window.dispatch_action(Box::new(ToggleExplorer), cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let open =
        |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).panel_is_open(&EXPLORER.id));
    assert!(open(cx), "the sidebar opens on its first panel");
    dispatch(cx);
    assert!(!open(cx));
    dispatch(cx);
    assert!(open(cx));
}

#[gpui_kit::test]
fn explorer_status_and_queue_share_one_periodic_transfer_snapshot(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (deps, _, recording) = transfer_fixture_deps_at(directory.path());
    let (window, workspace, _, _panel, installed) =
        panel_fixture_with_installation(cx, Arc::new(FakeFs), deps);
    cx.update_window(window, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            crate::register(&installed, workspace, window, cx).unwrap()
        });
        let queue = cx.new(|cx| {
            crate::transfers::TransfersView::new(
                installed.transfers().clone(),
                installed.projection().clone(),
                workspace.downgrade(),
                cx,
            )
        });
        workspace.update(cx, |workspace, cx| workspace.add_item(queue, window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    let before = recording.snapshot_count();
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    assert_eq!(
        recording.snapshot_count(),
        before + 1,
        "legacy polling is shared by all views"
    );
}

type LocalRequests = Arc<std::sync::Mutex<Vec<(nocterm_session::testing::FsOperation, PathBuf)>>>;

fn tracked_directories(
    directory: &std::path::Path,
) -> (Deps, nocterm_store::SettingsConfig, LocalRequests) {
    use nocterm_session::testing::FsOperation;
    use std::sync::Mutex;

    let (deps, local) = fixture_deps_at(directory);
    let requests = Arc::new(Mutex::new(Vec::new()));
    local.observe_local(Arc::new({
        let requests = requests.clone();
        move |operation, path: &std::path::Path| {
            if matches!(operation, FsOperation::Home | FsOperation::List) {
                requests.lock().unwrap().push((operation, path.to_owned()));
            }
        }
    }));
    let settings = nocterm_store::SettingsConfig::in_memory(Default::default())
        .with(nocterm_session::LocalShellSettings(
            nocterm_session::ShellSettings {
                cwd: Some(directory.to_string_lossy().into_owned()),
                ..Default::default()
            },
        ))
        .with(ExplorerSettings {
            indexing: IndexingSettings {
                local: false,
                remote: false,
                ..Default::default()
            },
            ..Default::default()
        });
    (deps, settings, requests)
}

#[gpui_kit::test]
fn a_hidden_explorer_lists_only_the_current_session_when_first_opened(cx: &mut TestAppContext) {
    use nocterm_session::testing::FsOperation;

    let directory = tempfile::tempdir().unwrap();
    let (deps, settings, requests) = tracked_directories(directory.path());
    let first = Arc::new(PendingFs::default());
    let next = Arc::new(PendingFs::default());
    let (window, workspace) = cx.update(|cx| {
        let (window, workspace, installed) =
            workspace_fixture(deps, settings, &[crate::plugin::CORE, TEST_CORE], cx);
        window
            .update(cx, |_, window, cx| {
                add_test_session(first.clone(), &workspace, window, cx);
                workspace.update(cx, |workspace, cx| {
                    workspace
                        .register_panel(
                            nocterm_workspace::PanelRegistration::new(CORE_PANEL, |_, _, cx| {
                                TestPanel::builder("Other").build(cx)
                            }),
                            window,
                            cx,
                        )
                        .unwrap();
                    crate::register(&installed, workspace, window, cx).unwrap();
                    assert!(workspace.panel_is_open(&CORE_PANEL.id));
                    assert!(!workspace.panel_is_open(&EXPLORER.id));
                });
            })
            .unwrap();
        (window, workspace)
    });
    cx.run_until_parked();
    window
        .update(cx, |_, window, cx| {
            add_test_session(next.clone(), &workspace, window, cx);
        })
        .unwrap();
    cx.run_until_parked();
    assert!(requests.lock().unwrap().is_empty());
    assert!(first.requests.lock().unwrap().is_empty());
    assert!(next.requests.lock().unwrap().is_empty());

    let show = |id: &nocterm_plugin_model::ContributionId, cx: &mut TestAppContext| {
        window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| workspace.open_panel(id, window, cx));
            })
            .unwrap();
        cx.run_until_parked();
    };
    show(&EXPLORER.id, cx);
    assert!(first.requests.lock().unwrap().is_empty());
    assert_eq!(next.requests.lock().unwrap().len(), 1);
    next.take_request("/home/test").send(Ok(vec![])).unwrap();
    cx.run_until_parked();
    {
        let requests = requests.lock().unwrap();
        assert_eq!(requests[0].0, FsOperation::Home);
        // One browse opens the named directory and then reads its held cursor.
        assert_eq!(
            requests[1..],
            [
                (FsOperation::List, directory.path().to_owned()),
                (FsOperation::List, directory.path().to_owned())
            ]
        );
    }

    show(&CORE_PANEL.id, cx);
    show(&EXPLORER.id, cx);
    assert!(next.requests.lock().unwrap().is_empty());
    assert_eq!(requests.lock().unwrap().len(), 3);
}

/// Publishes every upload at once and counts listings of each folder.
#[gpui_kit::test]
fn a_finished_upload_lists_the_shown_remote_folder_again(cx: &mut TestAppContext) {
    finished_upload_refresh(cx, false);
}

#[gpui_kit::test]
fn a_finished_upload_defers_refresh_until_the_explorer_reopens(cx: &mut TestAppContext) {
    finished_upload_refresh(cx, true);
}

fn finished_upload_refresh(cx: &mut TestAppContext, hide: bool) {
    use super::transfer_ui::{drag_row, show_local};
    use gpui_kit::test::TestWindowExt as _;
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("report.txt");
    std::fs::write(&file, b"done").unwrap();
    let fs = transfer_remote(false);
    fs.script_listings();
    let (deps, _, recording) = transfer_fixture_deps_at(directory.path());
    let service = deps.transfers.clone();
    let (handle, workspace, _, panel) = panel_fixture_with(cx, fs.clone(), deps);
    cx.run_until_parked();
    let initial = fs.take_pending_listing().unwrap();
    assert_eq!(initial.path(), "/home/test");
    initial.send(Ok(Vec::new())).unwrap();
    cx.run_until_parked();
    show_local(cx, handle, &workspace, &panel, directory.path());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        drag_row(window, "local-home", "files-home", 36., cx);
    })
    .unwrap();
    let toggle = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.toggle_panel(&crate::plugin::EXPLORER.id, window, cx);
            });
        })
        .unwrap();
        cx.run_until_parked();
    };
    if hide {
        toggle(cx);
    }
    let id = service.snapshot()[0].id;
    for event in [
        nocterm_transfers::TransferEvent::DiscoveredFile { bytes: 4 },
        nocterm_transfers::TransferEvent::FileCompleted,
    ] {
        recording.advance(id, event).unwrap();
    }
    complete_recorded(&recording, id);
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(
        service.snapshot()[0].state,
        nocterm_transfers::TransferState::Completed
    );
    if hide {
        assert!(
            !fs.has_pending_listings(),
            "hidden Explorer must defer refresh"
        );
        toggle(cx);
    }
    let refreshed = fs.take_pending_listing().unwrap();
    assert_eq!(
        refreshed.path(),
        "/home/test",
        "Finished upload refreshes the visible folder"
    );
    refreshed.send(Ok(Vec::new())).unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert!(
        !fs.has_pending_listings(),
        "One completion triggers one refresh"
    );
}
