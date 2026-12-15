use super::*;
use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use nocterm_store::SettingsConfig;

#[test]
fn fields_read_and_write_the_settings_they_name() {
    let mut explorer = ExplorerSettings::default();
    Key::Args(Side::Remote)
        .write(&mut explorer, r#"-R "+set nu""#)
        .unwrap();
    assert_eq!(explorer.open.remote.args, ["-R", "+set nu"]);
    assert_eq!(Key::Args(Side::Remote).read(&explorer), r#"-R "+set nu""#);
    Key::Excluded.write(&mut explorer, "a, b").unwrap();
    assert_eq!(explorer.indexing.excluded, ["a", "b"]);
    assert!(Key::MaxRemote.write(&mut explorer, "5").is_err());
    Key::MaxRemote.write(&mut explorer, "50_000").unwrap();
    assert_eq!(explorer.indexing.max_remote_entries, 50_000);
    assert!(Key::Extensions(0).write(&mut explorer, "md").is_err());
    explorer.open.rules.push(OpenRule::default());
    Key::Extensions(0).write(&mut explorer, ".md, txt").unwrap();
    Key::RuleProgram(0, Side::Local)
        .write(&mut explorer, " typora ")
        .unwrap();
    assert_eq!(explorer.open.rules[0].extensions, ["md", "txt"]);
    assert_eq!(explorer.open.rules[0].local.program, "typora");
}

#[gpui_kit::test]
fn presets_and_file_types_save_and_rebuild_their_fields(cx: &mut TestAppContext) {
    let settings = cx.update(|cx| SettingsConfig::in_memory(Default::default()).install(cx));
    let (_page, window) = cx.add_window_view(|window, cx| {
        gpui_kit::init(cx);
        let ready = nocterm_ui::init(nocterm_ui::DesignTokens::builtin(), settings.clone(), cx);
        ready.settings().register::<crate::ExplorerSettings>(cx);
        ExplorerPage::new(ready.settings().clone(), window, cx)
    });
    window.update(|window, cx| {
        window.render_frame(cx);
        window.click("explorer-remote-preset-nvim", cx);
        window.click("explorer-rule-add", cx);
    });
    window.run_until_parked();
    window.update(|window, cx| {
        let explorer = settings.setting::<crate::ExplorerSettings>(cx);
        assert_eq!(explorer.open.remote.program, "nvim");
        assert_eq!(explorer.open.rules.len(), 1);
        window.render_frame(cx);
        assert!(window.try_find("explorer-rule-remove-0").is_some());
        window.click("explorer-rule-remove-0", cx);
    });
    window.run_until_parked();
    window.update(|window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("explorer-rule-remove-0").is_none());
        assert!(
            settings
                .setting::<crate::ExplorerSettings>(cx)
                .open
                .rules
                .is_empty()
        );
    });
}

fn settings_window(
    settings: nocterm_store::SettingsHandle,
    cx: &mut App,
) -> (gpui_kit::AnyWindowHandle, Entity<ExplorerPage>) {
    gpui_kit::open_window(Default::default(), cx, |window, cx| {
        cx.new(|cx| ExplorerPage::new(settings, window, cx))
    })
    .unwrap()
}

#[cfg(unix)]
#[gpui_kit::test]
fn local_editor_executable_can_be_chosen_with_tab(cx: &mut TestAppContext) {
    use nocterm_explorer::testing::MemoryDirectoryReader;
    use nocterm_session::testing::InMemoryFs;
    use std::path::Path;

    let fs = Arc::new(InMemoryFs::default());
    fs.seed_native_directory(Path::new("/tools")).unwrap();
    fs.seed_native_file(Path::new("/tools/edit"), vec![])
        .unwrap();
    let settings = cx.update(|cx| SettingsConfig::in_memory(Default::default()).install(cx));
    let (_page, window) = cx.add_window_view(|window, cx| {
        gpui_kit::init(cx);
        nocterm_ui::directory::install_bindings(cx);
        let ready = nocterm_ui::init(nocterm_ui::DesignTokens::builtin(), settings.clone(), cx);
        ready.settings().register::<ExplorerSettings>(cx);
        ExplorerPage::new(settings.clone(), window, cx)
            .with_local_directories(Arc::new(MemoryDirectoryReader::local(fs)))
    });
    window.update(|window, cx| {
        window.render_frame(cx);
        window.click("explorer-local-program", cx);
        window.press("ctrl-a", cx);
        window.input("/tools/ed", cx);
        window.press("tab", cx);
    });
    window.run_until_parked();
    window.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("path-suggestion", 0usize)).label(),
            Some("edit")
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("explorer-local-program").value(),
            Some("/tools/edit")
        );
        assert!(window.try_find(("path-suggestion", 0usize)).is_none());
        window.press("enter", cx);
    });
    window.run_until_parked();
    window.update(|_, cx| {
        assert_eq!(
            settings.setting::<ExplorerSettings>(cx).open.local.program,
            "/tools/edit"
        );
    });
}

#[gpui_kit::test]
fn shared_explorer_pages_keep_policy_after_unrelated_owner_and_source_window_close(
    cx: &mut TestAppContext,
) {
    use std::{cell::Cell, rc::Rc};
    let (settings, other, first, first_page, second, second_page) = cx.update(|cx| {
        gpui_kit::init(cx);
        let ready = nocterm_ui::init(
            nocterm_ui::DesignTokens::builtin(),
            (SettingsConfig::in_memory(Default::default())).install(cx),
            cx,
        );
        let settings = ready.settings().clone();
        settings.register::<ExplorerSettings>(cx);
        let (first, a) = settings_window(settings.clone(), cx);
        let (second, b) = settings_window(settings.clone(), cx);
        let other = nocterm_store::SettingsConfig::in_memory(Default::default())
            .with(ExplorerSettings::default())
            .install(cx);
        settings_window(other.clone(), cx);
        (settings, other, first, a, second, b)
    });
    let changes = Rc::new(Cell::new(0));
    let seen = changes.clone();
    let _observation =
        cx.update(|cx| cx.observe(&second_page, move |_, _| seen.set(seen.get() + 1)));
    cx.update_window(first, |_, window, cx| {
        window.render_frame(cx);
        window.click("explorer-remote-preset-nvim", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(
        changes.get() > 0,
        "the other page observes the actual original owner"
    );
    cx.update_window(second, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("explorer-remote-program").value(), Some("nvim"));
    })
    .unwrap();
    cx.update(|cx| {
        assert_eq!(
            settings.setting::<ExplorerSettings>(cx).open.remote.program,
            "nvim"
        );
        assert_ne!(
            other.setting::<ExplorerSettings>(cx).open.remote.program,
            "nvim"
        );
    });
    let weak = first_page.downgrade();
    cx.update_window(first, |_, window, _| window.remove_window())
        .unwrap();
    drop(first_page);
    cx.run_until_parked();
    assert!(weak.upgrade().is_none());
    let (third, _third_page) = cx.update(|cx| settings_window(settings, cx));
    cx.update_window(third, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("explorer-remote-program").value(), Some("nvim"));
    })
    .unwrap();
}

#[gpui_kit::test]
#[ignore = "manual release profile of Explorer settings page snapshots"]
fn measure_explorer_rule_settings_page(cx: &mut TestAppContext) {
    use futures::FutureExt as _;
    use std::io::Write as _;
    let count = std::env::var("NOCTERM_PROFILE_RULE_COUNT")
        .map_or(Ok(128), |count| count.parse::<usize>())
        .unwrap();
    let mut explorer = ExplorerSettings::default();
    for index in 0..count {
        explorer.open.rules.push(OpenRule {
            extensions: vec![format!("ext-{index}"), format!("other-{index}")],
            local: Opener::new("editor", &["--wait", "{file}"]),
            remote: Opener::new("vim", &["-R", "{file}"]),
        });
    }
    let settings = cx.update(|cx| {
        gpui_kit::init(cx);
        let ready = nocterm_ui::init(
            nocterm_ui::DesignTokens::builtin(),
            SettingsConfig::in_memory(Default::default())
                .with(explorer)
                .install(cx),
            cx,
        );
        ready.settings().clone()
    });
    let start = std::time::Instant::now();
    let (window, page) = cx.update(|cx| settings_window(settings.clone(), cx));
    writeln!(
        std::io::stdout().lock(),
        "mode=open sample=0 rules={count} elapsed_ns={}",
        start.elapsed().as_nanos()
    )
    .unwrap();
    for mode in ["unrelated", "relevant"] {
        for sample in 0..7 {
            let start = std::time::Instant::now();
            for step in 0..32 {
                cx.update(|cx| {
                    let task = if mode == "unrelated" {
                        settings.update::<nocterm_session::LocalShellSettings>(cx, move |s| {
                            s.program = Some(if step % 2 == 0 { "bash" } else { "sh" }.into());
                        })
                    } else {
                        settings.update::<ExplorerSettings>(cx, move |s| {
                            s.open.remote.program =
                                if step % 2 == 0 { "nvim" } else { "vim" }.into();
                        })
                    };
                    task.now_or_never().unwrap().unwrap();
                });
            }
            writeln!(
                std::io::stdout().lock(),
                "mode={mode} sample={sample} rules={count} elapsed_ns={}",
                start.elapsed().as_nanos()
            )
            .unwrap();
        }
    }
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("explorer-remote-program").value(), Some("vim"));
    })
    .unwrap();
    drop(page);
}

#[gpui_kit::test]
fn unrelated_publications_do_not_invalidate_the_explorer_page(cx: &mut TestAppContext) {
    use std::{cell::Cell, rc::Rc};
    let (settings, window, page) = cx.update(|cx| {
        gpui_kit::init(cx);
        let ready = nocterm_ui::init(
            nocterm_ui::DesignTokens::builtin(),
            SettingsConfig::in_memory(Default::default())
                .with(ExplorerSettings::default())
                .install(cx),
            cx,
        );
        let settings = ready.settings().clone();
        let (window, page) = settings_window(settings.clone(), cx);
        (settings, window, page)
    });
    let calls = Rc::new(Cell::new(0));
    let observed = calls.clone();
    let _subscription =
        cx.update(|cx| cx.observe(&page, move |_, _| observed.set(observed.get() + 1)));
    cx.update(|cx| {
        settings
            .update::<nocterm_session::LocalShellSettings>(cx, |s| s.program = Some("shell".into()))
            .detach();
    });
    cx.run_until_parked();
    assert_eq!(calls.get(), 0);
    cx.update(|cx| {
        settings
            .update::<ExplorerSettings>(cx, |s| s.open.remote.program = "nvim".into())
            .detach();
    });
    cx.run_until_parked();
    assert!(calls.get() > 0);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("explorer-remote-program").value(), Some("nvim"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn dense_rules_scroll_to_the_end_and_keep_the_focused_editor(cx: &mut TestAppContext) {
    let mut explorer = ExplorerSettings::default();
    for index in 0..32 {
        explorer.open.rules.push(OpenRule {
            extensions: vec![format!("ext-{index}")],
            local: Opener::new("editor", &[]),
            remote: Opener::new("vim", &[]),
        });
    }
    let (settings, window, _page) = cx.update(|cx| {
        gpui_kit::init(cx);
        let ready = nocterm_ui::init(
            nocterm_ui::DesignTokens::builtin(),
            SettingsConfig::in_memory(Default::default())
                .with(explorer)
                .install(cx),
            cx,
        );
        let settings = ready.settings().clone();
        let (window, page) = settings_window(settings.clone(), cx);
        (settings, window, page)
    });
    cx.update_window(window, |_, window, cx| {
        window.resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(1000.)));
        window.render_frame(cx);
        assert!(window.try_find("explorer-rule-remove-31").is_none());
        scroll_to_control("explorer-rule-local-program-31", -380., window, cx);
        assert!(window.try_find("explorer-rule-remove-0").is_none());
        window.click("explorer-rule-local-program-31", cx);
        window.press("ctrl-a", cx);
        scroll_to_control("explorer-index-local", 380., window, cx);
        window.input("new-editor", cx);
        window.press("enter", cx);
        scroll_to_control("explorer-rule-local-program-31", -380., window, cx);
        assert_eq!(
            window.find("explorer-rule-local-program-31").value(),
            Some("new-editor")
        );
        scroll_to_control("explorer-rule-add", -220., window, cx);
        window.click("explorer-rule-add", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            settings.setting::<ExplorerSettings>(cx).open.rules.len(),
            33
        )
    });
    cx.update_window(window, |_, window, cx| {
        scroll_to_control("explorer-rule-remove-32", -220., window, cx);
        window.click("explorer-rule-remove-32", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let rules = &settings.setting::<ExplorerSettings>(cx).open.rules;
        assert_eq!(rules.len(), 32);
        assert_eq!(rules[31].local.program, "new-editor");
    });
}

fn scroll_to_control(target: &'static str, delta: f32, window: &mut Window, cx: &mut App) {
    for _ in 0..160 {
        window.render_frame(cx);
        if window
            .try_find(target)
            .is_some_and(|element| element.visible())
        {
            return;
        }
        window.scroll(
            "explorer-settings-list",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(delta))),
            cx,
        );
    }
    panic!("could not scroll to {target}");
}
