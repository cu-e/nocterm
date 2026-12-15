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
