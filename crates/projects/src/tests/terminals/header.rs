//! The header edits the captured workspace without replacing a running terminal.
use super::*;

#[gpui_kit::test]
fn the_header_keeps_its_size_and_applies_the_folder_to_future_terminals(cx: &mut TestAppContext) {
    let f = FolderFixture::new(cx);
    f.open(1, cx);
    cx.update_window(f.rig.window, |_, window, cx| {
        window.render_frame(cx);
        let path = window.find("project-path").bounds();
        let button = window.find("project-terminal-new").bounds();
        window.click("project-path", cx);
        window.render_frame(cx);
        let input = window.find("project-path-editor");
        assert_eq!(input.focused(), Some(true));
        assert_eq!(input.value(), Some("/srv/project-1"));
        assert_eq!(input.bounds(), path);
        assert_eq!(window.find("project-terminal-new").bounds(), button);
        window.input("/資料 folder", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(f.rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("project-path").label(),
            Some("/srv/project-1/資料 folder")
        );
        assert_eq!(f.rig.workspace.read(cx).terminals(cx).len(), 1);
        window.click("project-terminal-new", cx);
    })
    .unwrap();
    let attempts = f.terminals.attempts();
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[0].1.as_str(), "/srv/project-1");
    assert_eq!(attempts[1].1.as_str(), "/srv/project-1/資料 folder");
    assert!(f.terminals.resolutions().is_empty());
}

#[gpui_kit::test]
fn an_invalid_path_stays_editable_and_escape_or_blur_discards_the_draft(cx: &mut TestAppContext) {
    let f = FolderFixture::new(cx);
    f.open(1, cx);
    for escape in [true, false] {
        cx.update_window(f.rig.window, |_, window, cx| {
            window.render_frame(cx);
            window.click("project-path", cx);
            window.render_frame(cx);
            window.press("ctrl-a", cx);
            window.input("relative", cx);
            window.press("enter", cx);
            window.render_frame(cx);
            assert_eq!(window.find("project-path-editor").value(), Some("relative"));
            assert!(nocterm_ui::notice::count(window, cx) > 0);
            window.press("ctrl-a", cx);
            window.input("/unused", cx);
            if escape {
                window.press("escape", cx);
            } else {
                window.blur(cx);
            }
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(f.rig.window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("project-path").label(), Some("/srv/project-1"));
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn a_newer_workspace_edit_cannot_be_overwritten_by_the_header_draft(cx: &mut TestAppContext) {
    let f = FolderFixture::new(cx);
    f.open(1, cx);
    let id = definition(1).id();
    cx.update_window(f.rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-path", cx);
        window.render_frame(cx);
        window.input("/stale", cx);
        let expected = f.rig.installed.catalog(cx).get(id).unwrap().clone();
        let mut newer = expected.to_draft();
        newer.name = "Renamed elsewhere".to_owned();
        f.rig
            .model
            .save(newer.try_into().unwrap(), Some(expected), cx)
            .detach();
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(f.rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(f.rig.window, |_, window, cx| {
        window.render_frame(cx);
        let saved = f.rig.installed.catalog(cx).get(id).unwrap();
        assert_eq!(saved.name(), "Renamed elsewhere");
        assert_eq!(saved.host_folder().unwrap().1.as_str(), "/srv/project-1");
        assert!(nocterm_ui::notice::count(window, cx) > 0);
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_gear_opens_settings_for_the_edited_temporary_workspace(cx: &mut TestAppContext) {
    let f = FolderFixture::new(cx);
    click_tab_command(&f, f.parent.item.entity_id(), "Create workspace", cx);
    cx.update_window(f.rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-path", cx);
        window.render_frame(cx);
        window.input("/draft", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(f.rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("project-path").label(),
            Some("/srv/original-folder/draft")
        );
        let ContextId::Project(id) = f.rig.workspace.read(cx).selected_context(cx) else {
            panic!("expected workspace")
        };
        assert!(f.rig.model.is_temporary(id, cx));
        window.click("project-settings", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(f.rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window
                .within("dialog")
                .within("project-name")
                .find("input")
                .value(),
            Some("original-folder")
        );
        assert!(window.within("dialog").find("project-save").visible());
    })
    .unwrap();
}

fn complete_folder(
    host: HostLocator,
    fs: Arc<nocterm_session::testing::InMemoryFs>,
    cx: &mut TestAppContext,
) -> Fixture {
    let local = if host == HostLocator::Local {
        fs.clone()
    } else {
        Arc::default()
    };
    let rig = Fixture::with_installation(
        vec![on_host(1, host.clone())],
        Arc::new(|_| Box::pin(async { Ok(()) })),
        |installed| {
            installed.with_directory_readers(Arc::new(
                nocterm_explorer::testing::MemoryDirectoryReaders::new(local),
            ))
        },
        Rc::new(ProjectTerminalProbe::default()),
        cx,
    );
    if host != HostLocator::Local {
        rig.parent_with_fs(host, "Server", Some(fs), cx);
    }
    cx.update_window(rig.window, |_, window, cx| {
        nocterm_ui::directory::install_bindings(cx);
        rig.workspace.update(cx, |workspace, cx| {
            rig.installed
                .open(definition(1).id(), workspace, window, cx)
                .unwrap();
        });
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("project-path", cx);
        window.render_frame(cx);
        window.press("tab", cx);
    })
    .unwrap();
    cx.run_until_parked();
    rig
}

#[cfg(unix)]
#[gpui_kit::test]
fn first_enter_accepts_a_folder_and_second_enter_applies_it_to_the_workspace(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(nocterm_session::testing::InMemoryFs::default());
    let root = std::path::Path::new("/srv/project-1");
    fs.seed_native_directory(root.parent().unwrap()).unwrap();
    fs.seed_native_directory(root).unwrap();
    fs.seed_native_directory(&root.join("alpha")).unwrap();
    fs.seed_native_directory(&root.join("beta")).unwrap();
    let rig = complete_folder(HostLocator::Local, fs, cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        let suggestion = window.find(("path-suggestion", 0usize));
        assert_eq!(suggestion.label(), Some("alpha"));
        assert_eq!(suggestion.selected(), Some(true));
        let input = window.find("project-path-editor");
        assert_eq!(input.value(), Some("/srv/project-1/alpha/"));
        assert!(suggestion.bounds().top() >= input.bounds().bottom());
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find(("path-suggestion", 1usize)).selected(),
            Some(true)
        );
        assert_eq!(
            window.find("project-path-editor").value(),
            Some("/srv/project-1/beta/")
        );
        let saved = rig.installed.catalog(cx).get(definition(1).id()).unwrap();
        assert_eq!(saved.host_folder().unwrap().1.as_str(), "/srv/project-1");
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("path-suggestion", 0usize)).is_none());
        let input = window.find("project-path-editor");
        assert_eq!(input.focused(), Some(true));
        assert_eq!(input.value(), Some("/srv/project-1/beta/"));
        let saved = rig.installed.catalog(cx).get(definition(1).id()).unwrap();
        assert_eq!(saved.host_folder().unwrap().1.as_str(), "/srv/project-1");
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("project-path").label(),
            Some("/srv/project-1/beta")
        );
        assert!(window.try_find(("path-suggestion", 0usize)).is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn completion_reads_the_original_server_and_escape_discards_the_choice(cx: &mut TestAppContext) {
    let fs = Arc::new(nocterm_session::testing::InMemoryFs::default());
    fs.script_listings();
    let rig = complete_folder(remote(Some("server"), "a.example"), fs.clone(), cx);
    let request = fs.take_pending_listing().expect("remote completion");
    assert_eq!(request.path(), "/srv/project-1/");
    request
        .send(Ok(vec![nocterm_session::DirEntry {
            name: "remote folder".into(),
            kind: nocterm_session::EntryKind::Directory,
            is_symlink: false,
            size: None,
        }]))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("path-suggestion", 0usize)).label(),
            Some("remote folder")
        );
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("project-path").label(), Some("/srv/project-1"));
        assert!(window.try_find(("path-suggestion", 0usize)).is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn tab_after_acceptance_reads_children_and_typing_continues_at_the_end(cx: &mut TestAppContext) {
    let fs = Arc::new(nocterm_session::testing::InMemoryFs::default());
    fs.script_listings();
    let rig = complete_folder(remote(Some("server"), "a.example"), fs.clone(), cx);
    for (directory, name) in [
        ("/srv/project-1/", "nested"),
        ("/srv/project-1/nested/", "dir"),
    ] {
        let listing = fs.take_pending_listing().unwrap();
        assert_eq!(listing.path(), directory);
        listing
            .send(Ok(vec![nocterm_session::DirEntry {
                name: name.into(),
                kind: nocterm_session::EntryKind::Directory,
                is_symlink: false,
                size: None,
            }]))
            .unwrap();
        cx.run_until_parked();
        cx.update_window(rig.window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find(("path-suggestion", 0usize)).label(), Some(name));
            window.press("enter", cx);
            window.render_frame(cx);
            assert!(window.try_find(("path-suggestion", 0usize)).is_none());
            assert_eq!(window.find("project-path-editor").focused(), Some(true));
            if name == "nested" {
                window.press("tab", cx);
            } else {
                window.input("more", cx);
                window.press("enter", cx);
            }
        })
        .unwrap();
        cx.run_until_parked();
    }
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("project-path").label(),
            Some("/srv/project-1/nested/dir/more")
        );
    })
    .unwrap();
}

#[cfg(unix)]
#[gpui_kit::test]
fn workspace_settings_use_the_same_folder_completion_without_saving_on_enter(
    cx: &mut TestAppContext,
) {
    let fs = Arc::new(nocterm_session::testing::InMemoryFs::default());
    let root = std::path::Path::new("/srv/project-1");
    for folder in [
        root.parent().unwrap(),
        root,
        &root.join("first"),
        &root.join("next"),
    ] {
        fs.seed_native_directory(folder).unwrap();
    }
    let rig = complete_folder(HostLocator::Local, fs, cx);
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
        window.render_frame(cx);
        window.click("project-settings", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        window.within("dialog").click("project-path", cx);
        window.render_frame(cx);
        window.press("tab", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("path-suggestion", 0usize)).label(),
            Some("first")
        );
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find(("path-suggestion", 1usize)).selected(),
            Some(true)
        );
        let input = window.within("dialog").within("project-path").find("input");
        assert_eq!(input.value(), Some("/srv/project-1"));
        window.press("enter", cx);
        window.render_frame(cx);
        let input = window.within("dialog").within("project-path").find("input");
        assert_eq!(input.focused(), Some(true));
        assert_eq!(input.value(), Some("/srv/project-1/next/"));
        assert!(window.try_find(("path-suggestion", 0usize)).is_none());
        let saved = rig.installed.catalog(cx).get(definition(1).id()).unwrap();
        assert_eq!(saved.host_folder().unwrap().1.as_str(), "/srv/project-1");
        window.within("dialog").click("project-save", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(rig.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("project-path").label(),
            Some("/srv/project-1/next")
        );
    })
    .unwrap();
}
#[gpui_kit::test]
#[ignore = "workspace settings opening and repeated draw profile"]
fn measure_workspace_settings(cx: &mut TestAppContext) {
    use std::time::Instant;
    let f = FolderFixture::new(cx);
    click_tab_command(&f, f.parent.item.entity_id(), "Create workspace", cx);
    cx.update(|cx| cx.set_reduce_motion(false));
    let mut opens = Vec::new();
    let mut draws = Vec::new();
    let mut idle = Vec::new();
    for _ in 0..15 {
        cx.run_until_parked();
        cx.update_window(f.rig.window, |_, window, cx| {
            window.draw(cx).clear(cx);
            let start = Instant::now();
            window.draw(cx).clear(cx);
            idle.push(start.elapsed());
        })
        .unwrap();
        let start = Instant::now();
        cx.update_window(f.rig.window, |_, window, cx| {
            window.click("project-settings", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(f.rig.window, |_, window, cx| {
            window.draw(cx).clear(cx);
            opens.push(start.elapsed());
            window.render_frame(cx);
            assert!(window.within("dialog").find("project-save").visible());
            for _ in 0..8 {
                window.simulate_next_frame(cx);
                let start = Instant::now();
                window.draw(cx).clear(cx);
                draws.push(start.elapsed());
            }
            window.render_frame(cx);
            window.click("project-cancel", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(f.rig.window, |_, window, cx| {
            window.draw(cx).clear(cx);
            assert!(window.try_find("dialog").is_none());
        })
        .unwrap();
    }
    for (name, mut samples) in [("idle", idle), ("open", opens), ("draw", draws)] {
        let first = samples[0];
        samples.sort_unstable();
        use std::io::Write as _;
        writeln!(
            std::io::stdout().lock(),
            "{name} first={first:?} median={:?} p90={:?}",
            samples[samples.len() / 2],
            samples[samples.len() * 9 / 10]
        )
        .unwrap();
    }
}
