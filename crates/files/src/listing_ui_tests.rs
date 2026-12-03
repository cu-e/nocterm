//! What the Explorer lists: folder statistics, listing failures and fresh
//! listings after transfers.
use super::*;

#[path = "drag_ui_tests.rs"]
mod drag_ui;

#[path = "path_ui_tests.rs"]
mod path_ui;

#[gpui_kit::test]
fn a_local_workspace_uses_the_local_filesystem_and_allows_parent_navigation(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("folder's code");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("inside.txt"), b"inside").unwrap();
    std::fs::write(directory.path().join("outside.txt"), b"outside").unwrap();
    let (handle, workspace, _, _general, installed) = panel_fixture_with_installation(
        cx,
        Arc::new(PendingFs::default()),
        fixture_deps_at(directory.path()).0,
    );
    cx.run_until_parked();
    let panel = cx
        .update_window(handle, |_, window, cx| {
            let source = ExplorerSource::local_folder(
                nocterm_project_model::ProjectId::from_bytes([1; 16]),
                nocterm_project_model::RootPath::parse(folder.to_str().unwrap()).unwrap(),
            );
            cx.new(|cx| FilesPanel::new_presented(installed, workspace, Some(source), window, cx))
        })
        .unwrap();
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.remote_access(cx), RemoteAccess::NoSession);
        assert_eq!(
            panel.local_listing(cx).path().as_deref(),
            Some(folder.as_path())
        );
        assert_eq!(panel.local_listing(cx).names(), ["inside.txt"]);
    });
    panel.update(cx, |panel, cx| {
        panel.navigate_local(directory.path().into(), cx)
    });
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.local_listing(cx).path().as_deref(),
            Some(directory.path())
        );
        assert!(
            panel
                .local_listing(cx)
                .names()
                .iter()
                .any(|name| name == "outside.txt")
        );
    });
}

#[gpui_kit::test]
fn a_workspace_folder_is_the_initial_location_and_does_not_block_absolute_navigation(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(nocterm_session::testing::InMemoryFs::default());
    for directory in ["/home", "/home/test", "/home/test/folder's code"] {
        block_on(fs.create_dir(directory)).unwrap();
    }
    fs.set_home("/home/test").unwrap();
    fs.seed_file("/home/test/folder's code/inside.txt", b"inside".to_vec())
        .unwrap();
    fs.seed_file("/outside.txt", b"outside".to_vec()).unwrap();
    let (handle, workspace, _, _general, installed) =
        panel_fixture_with_installation(cx, fs, fixture_deps());
    cx.run_until_parked();
    let panel = cx
        .update_window(handle, |_, window, cx| {
            let session = workspace.read(cx).active_session(cx).unwrap();
            let source = ExplorerSource::folder(
                nocterm_project_model::ProjectId::from_bytes([1; 16]),
                nocterm_project_model::RootPath::parse("/home/test/folder's code").unwrap(),
                session,
            );
            cx.new(|cx| FilesPanel::new_presented(installed, workspace, Some(source), window, cx))
        })
        .unwrap();
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.remote_listing(cx).path().as_deref(),
            Some("/home/test/folder's code")
        );
        assert_eq!(panel.remote_listing(cx).names(), ["inside.txt"]);
    });
    panel.update(cx, |panel, cx| panel.navigate_remote(Some("/".into()), cx));
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.remote_listing(cx).path().as_deref(), Some("/"));
        assert!(
            panel
                .remote_listing(cx)
                .names()
                .iter()
                .any(|name| name == "outside.txt")
        );
    });
}

#[gpui_kit::test]
fn hidden_explorer_reports_partial_statistics_once_and_stale_action_cannot_navigate(
    cx: &mut TestAppContext,
) {
    use {gpui_kit::test::TestWindowExt as _, nocterm_ui::notice};
    let source = tempfile::tempdir().unwrap();
    let current = tempfile::tempdir().unwrap();
    let (deps, local) = fixture_deps_at(source.path());
    local.seed_native_directory(current.path()).unwrap();
    local
        .seed_native_directory(&source.path().join("locked"))
        .unwrap();
    local.fail_next_local(
        nocterm_session::testing::FsOperation::List,
        source.path().join("locked"),
        nocterm_session::local_fs::LocalFsError::PermissionDenied(source.path().join("locked")),
    );
    let (handle, _, _, panel) = panel_fixture_with(cx, Arc::new(PendingFs::default()), deps);
    let other_window = cx.add_window(|_, _| gpui_kit::Empty).into();
    panel.update(cx, |panel, cx| {
        panel.navigate_local(source.path().into(), cx)
    });
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            nocterm_ui::notice::count(window, cx),
            1,
            "hidden Panel still publishes warning"
        );
        assert!(
            window.try_find("local-browser").is_none(),
            "Explorer is not rendered in fixture"
        );
    })
    .unwrap();
    cx.update_window(other_window, |_, window, cx| {
        assert_eq!(
            notice::count(window, cx),
            0,
            "warning belongs to the original window"
        );
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(
            nocterm_ui::notice::count(window, cx),
            1,
            "same scan emits one warning"
        );
        panel.update(cx, |panel, cx| {
            panel.navigate_local(current.path().into(), cx)
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(notice::run_action(window, cx, "files-partial-statistics"));
    })
    .unwrap();
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.local_listing(cx).requested().as_deref(),
            Some(current.path())
        );
        assert_eq!(
            panel.local_listing(cx).path().as_deref(),
            Some(current.path()),
            "stale Recalculate cannot restore an old folder"
        );
    });
}

#[gpui_kit::test]
fn local_listing_failure_posts_deduplicated_retry_for_the_requested_directory(
    cx: &mut TestAppContext,
) {
    use {gpui_kit::test::TestWindowExt as _, nocterm_ui::notice};
    let directory = tempfile::tempdir().unwrap();
    let requested = directory.path().join("missing");
    let (deps, local) = fixture_deps_at(directory.path());
    let (handle, _, _, panel) = panel_fixture_with(cx, Arc::new(PendingFs::default()), deps);
    panel.update(cx, |panel, cx| panel.navigate_local(requested.clone(), cx));
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(nocterm_ui::notice::count(window, cx), 1);
        window.render_frame(cx);
    })
    .unwrap();
    panel.update(cx, |panel, cx| panel.navigate_local(requested.clone(), cx));
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(
            nocterm_ui::notice::count(window, cx),
            1,
            "same operation replaces its notice"
        );
    })
    .unwrap();
    local.seed_native_directory(&requested).unwrap();
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(notice::run_action(window, cx, "files-local-list"));
    })
    .unwrap();
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.local_listing(cx).path().as_ref(), Some(&requested));
        assert!(panel.local_listing(cx).error().is_none());
    });
}

struct SizedFs;
impl RemoteFs for SizedFs {
    fn home(&self) -> FsFuture<String> {
        async { Ok("/home/test".into()) }.boxed()
    }
    fn read_dir(&self, directory: &str) -> FsFuture<Vec<DirEntry>> {
        let entries = match directory {
            "/home/test" => vec![entry("srv", EntryKind::Directory)],
            "/home/test/srv" => vec![
                DirEntry {
                    size: Some(2048),
                    ..entry("data.bin", EntryKind::File)
                },
                entry("logs", EntryKind::Directory),
            ],
            _ => vec![DirEntry {
                size: Some(1024),
                ..entry("app.log", EntryKind::File)
            }],
        };
        async move { Ok(entries) }.boxed()
    }
}

#[gpui_kit::test]
fn remote_folders_are_counted_except_the_home_folder(cx: &mut TestAppContext) {
    let (_, _, _, panel) = panel_fixture(cx, Arc::new(SizedFs));
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.remote_listing(cx).path().as_deref(),
            Some("/home/test")
        );
        assert_eq!(
            panel.remote_listing(cx).statistics(),
            "0 files · 1 folders · home folder size not counted"
        );
    });
    panel.update(cx, |panel, cx| {
        panel.navigate_remote(Some("/home/test/srv".into()), cx)
    });
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.remote_listing(cx).statistics(),
            "1 files · 1 folders · 3.0 KiB"
        );
    });
}

#[gpui_kit::test]
fn a_retained_explorer_with_completed_scans_adds_no_idle_work(cx: &mut TestAppContext) {
    let (_, _, _, panel, installed) =
        panel_fixture_with_installation(cx, Arc::new(SizedFs), fixture_deps());
    cx.run_until_parked();
    panel.update(cx, |panel, cx| {
        panel.navigate_remote(Some("/home/test/srv".into()), cx);
    });
    cx.run_until_parked();
    let executor = cx.executor();
    let scheduler = executor.dispatcher().as_test().unwrap().scheduler();
    let clock = scheduler.clock();
    let scheduler_steps = |intervals| {
        let mut steps = 0;
        for _ in 0..intervals {
            clock.advance(Duration::from_millis(150));
            while scheduler.tick() {
                steps += 1;
            }
        }
        steps
    };
    // Settle scan completion and any independent startup timers before counting.
    scheduler_steps(10);
    let with_explorer = scheduler_steps(400);
    drop(panel);
    cx.run_until_parked();
    let without_explorer = scheduler_steps(400);
    // Keep the installation-scoped transfer projection alive in both samples.
    drop(installed);
    assert_eq!(with_explorer, without_explorer);
}

fn remote_scan_reply(
    panel: &Entity<FilesPanel>,
    fs: &PendingFs,
    directory: &str,
    cx: &mut TestAppContext,
) -> ListingReply {
    panel.update(cx, |panel, cx| {
        panel.navigate_remote(Some(directory.into()), cx)
    });
    cx.run_until_parked();
    fs.take_request(directory)
        .send(Ok(vec![entry("nested", EntryKind::Directory)]))
        .unwrap();
    cx.run_until_parked();
    fs.take_request(&format!("{directory}/nested"))
}

#[gpui_kit::test]
fn a_late_remote_scan_cannot_change_the_accepted_listing(cx: &mut TestAppContext) {
    let fs = Arc::new(PendingFs::default());
    let (_, _, _, panel) = panel_fixture(cx, fs.clone());
    cx.run_until_parked();
    fs.take_request("/home/test").send(Ok(Vec::new())).unwrap();
    cx.run_until_parked();
    let stale = remote_scan_reply(&panel, &fs, "/old", cx);
    let current = remote_scan_reply(&panel, &fs, "/new", cx);
    current
        .send(Ok(vec![DirEntry {
            size: Some(2_048),
            ..entry("current.bin", EntryKind::File)
        }]))
        .unwrap();
    cx.run_until_parked();
    let _ = stale.send(Ok(vec![DirEntry {
        size: Some(1_024),
        ..entry("old.bin", EntryKind::File)
    }]));
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        let listing = panel.remote_listing(cx);
        assert_eq!(listing.path().as_deref(), Some("/new"));
        assert_eq!(listing.statistics(), "0 files · 1 folders · 2.0 KiB");
    });
}

#[gpui_kit::test]
fn failed_remote_navigation_keeps_the_accepted_directory_count(cx: &mut TestAppContext) {
    let fs = Arc::new(PendingFs::default());
    let (_, _, _, panel) = panel_fixture(cx, fs.clone());
    cx.run_until_parked();
    fs.take_request("/home/test").send(Ok(Vec::new())).unwrap();
    cx.run_until_parked();
    let scan = remote_scan_reply(&panel, &fs, "/accepted", cx);

    panel.update(cx, |panel, cx| {
        panel.navigate_remote(Some("/missing".into()), cx)
    });
    cx.run_until_parked();
    fs.take_request("/missing")
        .send(Err(FsError::Other("missing".into())))
        .unwrap();
    cx.run_until_parked();
    scan.send(Err(FsError::Other("unreadable".into()))).unwrap();
    cx.run_until_parked();

    panel.read_with(cx, |panel, cx| {
        let listing = panel.remote_listing(cx);
        assert_eq!(listing.path().as_deref(), Some("/accepted"));
        assert!(listing.error().is_some());
        assert_eq!(
            listing.statistics(),
            "0 files · 1 folders · 0 B · incomplete"
        );
    });
}

#[gpui_kit::test]
fn a_flat_remote_listing_is_counted_without_requesting_it_again(cx: &mut TestAppContext) {
    let fs = Arc::new(PendingFs::default());
    let (_, _, _, panel) = panel_fixture(cx, fs.clone());
    cx.run_until_parked();
    fs.take_request("/home/test").send(Ok(Vec::new())).unwrap();
    cx.run_until_parked();
    panel.update(cx, |panel, cx| {
        panel.navigate_remote(Some("/project".into()), cx)
    });
    cx.run_until_parked();
    fs.take_request("/project")
        .send(Ok(vec![DirEntry {
            size: Some(2_048),
            ..entry("payload.bin", EntryKind::File)
        }]))
        .unwrap();
    cx.run_until_parked();
    assert!(fs.requests.lock().unwrap().is_empty());
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.remote_listing(cx).statistics(),
            "1 files · 0 folders · 2.0 KiB"
        );
    });
}

#[path = "open_ui_tests.rs"]
mod open_ui;

#[gpui_kit::test]
fn empty_directory_upload_refreshes_the_shown_remote_destination(cx: &mut TestAppContext) {
    use gpui_kit::{FileDropEvent, InputEvent as _, test::TestWindowExt as _};
    let directory = tempfile::tempdir().unwrap();
    let empty = directory.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let fs = transfer_remote(false);
    fs.script_listings();
    let (deps, _, recording) = transfer_fixture_deps_at(directory.path());
    let service = deps.transfers.clone();
    let (handle, workspace, _, panel) = panel_fixture_with(cx, fs.clone(), deps);
    cx.update_window(handle, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            add_explorer(workspace, panel.clone(), window, cx)
        });
    })
    .unwrap();
    cx.simulate_window_resize(handle, gpui_kit::size(px(1400.), px(1000.)));
    cx.run_until_parked();
    fs.take_pending_listing()
        .unwrap()
        .send(Ok(Vec::new()))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let toolbar = window.find("files-home").bounds();
        let position = gpui_kit::point(toolbar.center().x, toolbar.bottom() + px(36.));
        window.dispatch_event(
            FileDropEvent::Entered {
                position,
                paths: ExternalPaths([empty.clone()].into_iter().collect()),
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(FileDropEvent::Submit { position }.to_platform_input(), cx);
    })
    .unwrap();
    let id = service.snapshot()[0].id;
    assert_eq!(recorded_upload(&recording, id).sources, [empty]);
    block_on(fs.create_dir("/home/test/empty")).unwrap();
    recording
        .advance(id, nocterm_transfers::TransferEvent::DirectoryPrepared)
        .unwrap();
    complete_recorded(&recording, id);
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    let progress = service.snapshot().remove(0);
    assert_eq!(progress.state, nocterm_transfers::TransferState::Completed);
    assert_eq!(progress.completed_files, 0);
    let refreshed = fs
        .take_pending_listing()
        .expect("Empty-directory upload refreshes its destination");
    assert_eq!(refreshed.path(), "/home/test");
    refreshed
        .send(Ok(vec![entry("empty", EntryKind::Directory)]))
        .unwrap();
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.remote_listing(cx).names(), ["empty"])
    });
}

#[gpui_kit::test]
fn empty_directory_download_refreshes_the_shown_local_destination(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let directory = tempfile::tempdir().unwrap();
    let fs = transfer_remote(true);
    let (deps, local, recording) = transfer_fixture_deps_at(directory.path());
    let service = deps.transfers.clone();
    let (handle, workspace, _, panel) = panel_fixture_with(cx, fs, deps);
    cx.update_window(handle, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            add_explorer(workspace, panel.clone(), window, cx)
        });
        panel.update(cx, |panel, cx| {
            panel.navigate_local(directory.path().to_owned(), cx)
        });
    })
    .unwrap();
    cx.simulate_window_resize(handle, gpui_kit::size(px(1400.), px(1000.)));
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let toolbar = window.find("files-home").bounds();
        let position = gpui_kit::point(toolbar.center().x, toolbar.bottom() + px(36.));
        pointer_click(window, position, Default::default(), cx);
        window.render_frame(cx);
        window.click("files-download", cx);
    })
    .unwrap();
    let id = service.snapshot()[0].id;
    assert_eq!(
        recorded_download(&recording, id).sources,
        ["/home/test/incoming"]
    );
    local
        .seed_native_directory(&directory.path().join("incoming"))
        .unwrap();
    recording
        .advance(id, nocterm_transfers::TransferEvent::DirectoryPrepared)
        .unwrap();
    complete_recorded(&recording, id);
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(
        service.snapshot()[0].state,
        nocterm_transfers::TransferState::Completed
    );
    assert_eq!(service.snapshot()[0].completed_files, 0);
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.local_listing(cx).names(),
            ["incoming"],
            "Empty-directory download refreshes its destination"
        );
    });
}

#[gpui_kit::test]
fn acknowledged_directory_download_refreshes_after_later_failure(cx: &mut TestAppContext) {
    partial_directory_download_refreshes(cx, false);
}
#[gpui_kit::test]
fn acknowledged_directory_download_refreshes_after_later_cancellation(cx: &mut TestAppContext) {
    partial_directory_download_refreshes(cx, true);
}
fn partial_directory_download_refreshes(cx: &mut TestAppContext, cancelled: bool) {
    use nocterm_transfers::{
        TransferCause, TransferEvent, TransferIssue, TransferOperation, TransferState,
    };
    let directory = tempfile::tempdir().unwrap();
    let fs = transfer_remote(true);
    let (deps, local, recording) = transfer_fixture_deps_at(directory.path());
    let service = deps.transfers.clone();
    let (handle, workspace, _, panel) = panel_fixture_with(cx, fs.clone(), deps);
    cx.update_window(handle, |_, window, cx| {
        workspace.update(cx, |workspace, cx| {
            add_explorer(workspace, panel.clone(), window, cx)
        });
        panel.update(cx, |panel, cx| {
            panel.navigate_local(directory.path().to_owned(), cx)
        });
    })
    .unwrap();
    cx.run_until_parked();
    let id = service
        .enqueue_download(nocterm_transfers::DownloadRequest {
            sources: vec!["/home/test/incoming".into()],
            host: nocterm_session::HostAddress::direct(nocterm_session::Target::new(
                "test", "host", 22,
            )),
            local_destination: directory.path().to_owned(),
            fs,
            collisions: CollisionPolicy::Skip,
        })
        .unwrap();
    local
        .seed_native_directory(&directory.path().join("incoming"))
        .unwrap();
    recording
        .advance(id, TransferEvent::DirectoryPrepared)
        .unwrap();
    if cancelled {
        service.cancel(id).unwrap();
    } else {
        recording
            .advance(
                id,
                TransferEvent::FileFailed(TransferIssue::new(
                    None,
                    TransferOperation::Discover,
                    TransferCause::InvalidName,
                )),
            )
            .unwrap();
        complete_recorded(&recording, id);
    }
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    let progress = service.snapshot().remove(0);
    assert_eq!(
        progress.state,
        if cancelled {
            TransferState::Cancelled
        } else {
            TransferState::Failed
        }
    );
    assert_eq!(progress.prepared_directories, 1);
    assert_eq!(progress.completed_files, 0);
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.local_listing(cx).names(),
            ["incoming"],
            "An acknowledged directory remains visible after later failure/cancellation"
        );
    });
}

fn wait_for_home_reply(observed: &std::sync::atomic::AtomicBool, cx: &mut TestAppContext) {
    for _ in 0..1000 {
        if observed.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        assert!(cx.executor().tick(), "home query must be scheduled");
    }
    panic!("native home query did not execute");
}

#[gpui_kit::test]
fn delayed_home_keeps_the_original_initial_directory_after_published_policy_changes(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let original = tempfile::tempdir().unwrap();
    let later = tempfile::tempdir().unwrap();
    let (deps, local) = fixture_deps_at(original.path());
    local.seed_native_directory(later.path()).unwrap();
    let queried = Arc::new(AtomicBool::new(false));
    let observed = queried.clone();
    local.observe_local(Arc::new(move |operation, _: &std::path::Path| {
        if operation == nocterm_session::testing::FsOperation::Home {
            observed.store(true, Ordering::SeqCst);
        }
    }));
    let store = nocterm_store::SettingsConfig::in_memory(Default::default()).with(
        nocterm_session::LocalShellSettings(nocterm_session::ShellSettings {
            cwd: Some(original.path().to_string_lossy().into_owned()),
            ..Default::default()
        }),
    );
    let (_, _, _, panel, installed) =
        panel_fixture_with_settings(cx, Arc::new(PendingFs::default()), deps, store);
    wait_for_home_reply(&queried, cx);
    panel.read_with(cx, |panel, cx| {
        assert!(panel.local_listing(cx).path().is_none())
    });
    cx.update(|cx| {
        let later_path = later.path().to_string_lossy().into_owned();
        installed
            .settings()
            .update::<nocterm_session::LocalShellSettings>(cx, move |s| {
                s.cwd = Some(later_path.clone());
            })
            .detach();
        let other = nocterm_store::SettingsConfig::in_memory(Default::default())
            .with(nocterm_session::LocalShellSettings(
                nocterm_session::ShellSettings {
                    cwd: Some(later.path().to_string_lossy().into_owned()),
                    ..Default::default()
                },
            ))
            .install(cx);
        crate::tests::settings_window(other, cx);
    });
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.local_listing(cx).path().as_deref(),
            Some(original.path())
        )
    });
}

#[gpui_kit::test]
fn delayed_home_cannot_replace_navigation_accepted_before_its_completion(cx: &mut TestAppContext) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let original = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let (deps, local) = fixture_deps_at(original.path());
    local.seed_native_directory(destination.path()).unwrap();
    let queried = Arc::new(AtomicBool::new(false));
    let observed = queried.clone();
    local.observe_local(Arc::new(move |operation, _: &std::path::Path| {
        if operation == nocterm_session::testing::FsOperation::Home {
            observed.store(true, Ordering::SeqCst);
        }
    }));
    let (_, _, _, panel) = panel_fixture_with(cx, Arc::new(PendingFs::default()), deps);
    wait_for_home_reply(&queried, cx);
    panel.read_with(cx, |panel, cx| {
        assert!(panel.local_listing(cx).path().is_none())
    });
    panel.update(cx, |panel, cx| {
        panel.navigate_local(destination.path().to_owned(), cx)
    });
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.local_listing(cx).requested().as_deref(),
            Some(destination.path())
        );
        assert_eq!(
            panel.local_listing(cx).path().as_deref(),
            Some(destination.path())
        );
    });
}

#[gpui_kit::test]
fn each_indexing_request_reads_latest_original_policy_after_an_unrelated_installation(
    cx: &mut TestAppContext,
) {
    let (_, _, _, panel, installed) =
        panel_fixture_with_installation(cx, Arc::new(SizedFs), fixture_deps());
    cx.run_until_parked();
    panel.update(cx, |panel, cx| {
        panel.navigate_remote(Some("/home/test/srv".into()), cx)
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.remote_listing(cx).statistics(),
            "1 files · 1 folders · 3.0 KiB"
        )
    });
    cx.update(|cx| {
        installed
            .settings()
            .update::<ExplorerSettings>(cx, |s| s.indexing.remote = false)
            .detach();
        let other = nocterm_store::SettingsConfig::in_memory(Default::default())
            .with(ExplorerSettings::default())
            .install(cx);
        crate::tests::settings_window(other, cx);
    });
    cx.run_until_parked();
    panel.update(cx, |panel, cx| {
        panel.navigate_remote(Some("/home/test/srv".into()), cx)
    });
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(
            panel.remote_listing(cx).statistics(),
            "1 files · 1 folders · size not counted"
        )
    });
}
