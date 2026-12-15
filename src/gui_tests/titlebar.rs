//! Titlebar commands follow focus and act on the right window.
use super::*;

#[gpui_kit::test]
fn titlebar_find_and_settings_keep_their_field_focus(cx: &mut TestAppContext) {
    let (handle, workspace, terminal, _) = fixture(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for (index, label) in ["Session", "Edit", "Search", "Window", "Help"]
            .iter()
            .enumerate()
        {
            assert_eq!(
                window
                    .within("app-menu-bar")
                    .within(index)
                    .find("menu")
                    .label(),
                Some(*label)
            );
        }
        window
            .within("app-menu-bar")
            .within(2usize)
            .click("menu", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("find-previous").is_some());
        assert!(terminal.read(cx).focus_handle(cx).is_focused(window));
        window
            .within("app-menu-bar")
            .within(0usize)
            .click("menu", cx);
        window.render_frame(cx);
        window.within("popup-menu").hover(6usize, cx);
        window.render_frame(cx);
        window
            .within("submenu")
            .within("popup-menu")
            .click(0usize, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let settings = workspace
            .read(cx)
            .find_item::<nocterm_settings_ui::SettingsView>(cx)
            .unwrap();
        assert!(settings.read(cx).focus_handle(cx).is_focused(window));
    })
    .unwrap();
}

#[gpui_kit::test]
fn titlebar_about_and_new_window_use_application_actions(cx: &mut TestAppContext) {
    let (first, workspace, _, transport) = fixture(cx);
    cx.update_window(first, |_, window, cx| {
        window.activate_window();
        window.render_frame(cx);
        window
            .within("app-menu-bar")
            .within(4usize)
            .click("menu", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(first, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-close").is_some());
        window.click("about-close", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(first, |_, window, cx| {
        window.render_frame(cx);
        window
            .within("app-menu-bar")
            .within(0usize)
            .click("menu", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(1usize, cx);
    })
    .unwrap();
    cx.run_until_parked();
    let second = cx.update(|cx| {
        let windows = cx.windows();
        assert_eq!(windows.len(), 2);
        assert_eq!(
            transport.drivers.lock().unwrap().len(),
            1,
            "opening a window does not start another connection"
        );
        assert!(workspace.read(cx).active_session(cx).unwrap().connected);
        *windows.iter().find(|window| **window != first).unwrap()
    });
    cx.update_window(second, |_, window, cx| {
        window.activate_window();
        window.render_frame(cx);
        window.dispatch_action(Box::new(nocterm_workspace::CloseWindow), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(cx.windows(), vec![first]);
        assert!(workspace.read(cx).active_session(cx).unwrap().connected);
    });
}

#[gpui_kit::test]
fn titlebar_opens_with_the_app_mark_before_its_menus(cx: &mut TestAppContext) {
    let (handle, _, _, _) = fixture(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let mark = window.find("workspace-app-mark").bounds();
        let first_menu = window
            .within("app-menu-bar")
            .within(0usize)
            .find("menu")
            .bounds();
        assert!(mark.size.width > gpui_kit::px(0.));
        assert!(mark.right() <= first_menu.left());
    })
    .unwrap();
}

#[gpui_kit::test]
#[expect(clippy::too_many_lines, reason = "predates the limit")]
fn titlebar_commands_follow_bottom_screen_focus_while_find_remains_open(cx: &mut TestAppContext) {
    let (handle, workspace, central, transport) = fixture_with_theme_option(cx, false, None, true);
    let bottom = cx
        .update_window(handle, |_, window, cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.toggle_local_terminal(window, cx);
            });
            window.render_frame(cx);
            workspace
                .read(cx)
                .command_item(window, cx)
                .unwrap()
                .view()
                .downcast::<TerminalView>()
                .unwrap()
        })
        .unwrap();
    cx.simulate_window_resize(
        handle,
        gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(800.)),
    );
    emit(cx, &transport, 1, Event::Connected);
    let grid_focus = bottom.read_with(cx, |bottom, cx| bottom.focus_handle(cx));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(bottom.read(cx).terminal().read(cx).is_local());
        assert_ne!(bottom.entity_id(), central.entity_id());
        assert_eq!(
            workspace.read(cx).selected_local_terminal(cx),
            Some(bottom.entity_id())
        );
        assert!(grid_focus.is_focused(window));
        window
            .within("app-menu-bar")
            .within(2usize)
            .click("menu", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(0usize, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("find-previous").is_some());
        assert!(bottom.read(cx).focus_handle(cx).is_focused(window));
        // TerminalElement is a canvas rather than an observed component. Send
        // native pointer events inside the bottom grid, above the footer.
        let position = gpui_kit::point(
            window.viewport_size().width - gpui_kit::px(100.),
            window.viewport_size().height - gpui_kit::px(70.),
        );
        window.dispatch_event(
            gpui_kit::MouseDownEvent {
                button: gpui_kit::MouseButton::Left,
                position,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            gpui_kit::MouseUpEvent {
                button: gpui_kit::MouseButton::Left,
                position,
                modifiers: Default::default(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
        assert!(
            grid_focus.is_focused(window),
            "the click must actually focus the bottom terminal screen"
        );
        assert!(
            window.try_find("find-previous").is_some(),
            "the Find bar remains mounted"
        );
        window
            .within("app-menu-bar")
            .within(1usize)
            .click("menu", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(9usize, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("Local terminal"),
            "Copy Connection Name must target the focused bottom screen despite its open Find bar"
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window
            .within("app-menu-bar")
            .within(0usize)
            .click("menu", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(3usize, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.read(|cx| {
        assert!(!bottom.read(cx).terminal().read(cx).is_connected());
        assert!(
            central.read(cx).terminal().read(cx).is_connected(),
            "Disconnect from the bottom screen must preserve the central remote session"
        );
    });
}

#[gpui_kit::test]
fn titlebar_close_window_retires_connected_session_and_releases_its_models(
    cx: &mut TestAppContext,
) {
    let (handle, workspace, terminal, transport) = fixture(cx);
    let driver = transport.drivers.lock().unwrap()[0].clone();
    let workspace_weak = workspace.downgrade();
    let terminal_weak = terminal.downgrade();
    // Keep only the references a running application owns, so closing the
    // window must dispose its entities and retire its session driver.
    drop(workspace);
    drop(terminal);
    cx.update_window(handle, |_, window, cx| {
        window.activate_window();
        window.render_frame(cx);
        window
            .within("app-menu-bar")
            .within(0usize)
            .click("menu", cx);
        window.render_frame(cx);
        window.within("popup-menu").click(10usize, cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(driver.closed().now_or_never().is_none());
    confirm_window_close(handle, cx);
    cx.update(|cx| {
        assert!(cx.windows().is_empty());
        assert!(
            workspace_weak.upgrade().is_none(),
            "the closed window must release its Workspace"
        );
        assert!(
            terminal_weak.upgrade().is_none(),
            "the closed window must release its TerminalView"
        );
    });
    assert!(
        driver.closed().now_or_never().is_some(),
        "closing the window must retire the connected session"
    );
}

fn confirm_window_close(handle: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("confirm-session-close", cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn native_close_protects_a_hidden_local_shell_but_ignores_ended_tabs(cx: &mut TestAppContext) {
    let (handle, workspace, _, transport) = fixture_with_theme_option(cx, false, None, true);
    emit(
        cx,
        &transport,
        0,
        Event::Closed(CloseReason::Exited(Some(0))),
    );
    let native_close = |cx: &mut TestAppContext| {
        gpui_kit::VisualTestContext::from_window(handle, cx).simulate_close()
    };
    assert!(native_close(cx));
    let toggle = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.toggle_local_terminal(window, cx)
            });
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    toggle(cx);
    emit(cx, &transport, 1, Event::Connected);
    toggle(cx);
    cx.update(|cx| assert!(!workspace.read(cx).local_terminal_is_visible(cx)));
    assert!(!native_close(cx));
    assert!(!native_close(cx));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("cancel-session-close", cx);
        window.render_frame(cx);
        assert!(window.try_find("cancel-session-close").is_none());
    })
    .unwrap();
    assert!(
        transport.drivers.lock().unwrap()[1]
            .closed()
            .now_or_never()
            .is_none()
    );
}

#[gpui_kit::test]
fn quit_checks_sessions_outside_the_active_window(cx: &mut TestAppContext) {
    let (first, workspace, _, _) = fixture(cx);
    cx.update_window(first, |_, window, cx| {
        window.dispatch_action(Box::new(nocterm_workspace::NewWindow), cx);
    })
    .unwrap();
    cx.run_until_parked();
    let second = other_window(cx, first);
    cx.update_window(second, |_, window, cx| {
        window.activate_window();
        window.render_frame(cx);
        window.dispatch_action(Box::new(nocterm_workspace::Quit), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(second, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("confirm-session-close").label(), Some("Quit"));
        window.click("cancel-session-close", cx);
    })
    .unwrap();
    cx.update(|cx| assert!(workspace.read(cx).active_session(cx).unwrap().connected));
}

#[gpui_kit::test]
fn turning_off_application_warnings_bypasses_the_window_prompt(cx: &mut TestAppContext) {
    let (handle, _, _, _, _, settings) = fixture_with_settings(cx, false, None, false, None);
    cx.update(|cx| {
        settings.update::<nocterm_workspace::confirmations::CloseSettings>(cx, |settings| {
            settings.application = false
        })
    })
    .now_or_never()
    .unwrap()
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(Box::new(nocterm_workspace::CloseWindow), cx)
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| assert!(cx.windows().is_empty()));
}

/// The id of the layout the window shows.
fn selected_layout(workspace: &Entity<Workspace>, cx: &gpui_kit::App) -> String {
    workspace
        .read(cx)
        .layouts()
        .into_iter()
        .find(|choice| choice.is_selected())
        .map(|choice| choice.id().as_str().to_owned())
        .expect("one layout is selected")
}

/// Chooses a layout from a window, as the Window menu does.
fn choose_layout(window: AnyWindowHandle, id: &str, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.dispatch_action(
            Box::new(nocterm_workspace::SwitchLayout {
                id: id.to_owned().into(),
            }),
            cx,
        )
    })
    .unwrap();
    cx.run_until_parked();
}

fn other_window(cx: &mut TestAppContext, than: AnyWindowHandle) -> AnyWindowHandle {
    cx.update(|cx| *cx.windows().iter().find(|window| **window != than).unwrap())
}

#[gpui_kit::test]
fn new_windows_and_surviving_windows_share_the_bootstrapped_layout(cx: &mut TestAppContext) {
    let (first, workspace, _, _) = fixture(cx);
    choose_layout(first, "swapped", cx);
    cx.update(|cx| assert_eq!(selected_layout(&workspace, cx), "swapped"));
    cx.update_window(first, |_, window, cx| {
        window.dispatch_action(Box::new(nocterm_workspace::NewWindow), cx)
    })
    .unwrap();
    cx.run_until_parked();
    let second = other_window(cx, first);
    let second_workspace = cx
        .update_window(second, |_, window, cx| window_workspace(window, cx))
        .unwrap();
    cx.update(|cx| assert_eq!(selected_layout(&second_workspace, cx), "swapped"));
    choose_layout(second, "default", cx);
    cx.update(|cx| assert_eq!(selected_layout(&workspace, cx), "default"));
    cx.update_window(first, |_, window, cx| {
        window.dispatch_action(Box::new(nocterm_workspace::CloseWindow), cx)
    })
    .unwrap();
    cx.run_until_parked();
    confirm_window_close(first, cx);
    let first_workspace = workspace.downgrade();
    drop(workspace);
    cx.update(|_| {
        assert!(
            first_workspace.upgrade().is_none(),
            "the closed window releases its shell and subscriptions"
        )
    });
    choose_layout(second, "swapped", cx);
    cx.update_window(second, |_, window, cx| {
        window.dispatch_action(Box::new(nocterm_workspace::NewWindow), cx)
    })
    .unwrap();
    cx.run_until_parked();
    let third = other_window(cx, second);
    let third_workspace = cx
        .update_window(third, |_, window, cx| window_workspace(window, cx))
        .unwrap();
    cx.update(|cx| assert_eq!(selected_layout(&third_workspace, cx), "swapped"));
}

#[gpui_kit::test]
fn surviving_and_new_windows_keep_the_installed_session_factory(cx: &mut TestAppContext) {
    let (first, _, _, transport) = fixture(cx);
    cx.update_window(first, |_, window, cx| {
        window.dispatch_action(Box::new(nocterm_workspace::NewWindow), cx);
    })
    .unwrap();
    cx.run_until_parked();
    let second = cx.update(|cx| {
        *cx.windows()
            .iter()
            .find(|window| **window != first)
            .unwrap()
    });
    cx.update_window(first, |_, window, cx| {
        window.dispatch_action(Box::new(nocterm_workspace::CloseWindow), cx);
    })
    .unwrap();
    cx.run_until_parked();
    confirm_window_close(first, cx);
    cx.update_window(second, |_, window, cx| {
        let workspace = window_workspace(window, cx);
        workspace.update(cx, |workspace, cx| {
            workspace.open_session(spec("surviving.test"), window, cx)
        });
        window.dispatch_action(Box::new(nocterm_workspace::NewWindow), cx);
    })
    .unwrap();
    cx.run_until_parked();
    let third = cx.update(|cx| {
        *cx.windows()
            .iter()
            .find(|window| **window != second)
            .unwrap()
    });
    cx.update_window(third, |_, window, cx| {
        let workspace = window_workspace(window, cx);
        workspace.update(cx, |workspace, cx| {
            workspace.open_session(spec("new.test"), window, cx)
        });
    })
    .unwrap();
    emit(cx, &transport, 1, Event::Connected);
    emit(cx, &transport, 2, Event::Connected);
    for handle in [second, third] {
        cx.update_window(handle, |_, window, cx| {
            let workspace = window_workspace(window, cx);
            assert!(workspace.read(cx).active_session(cx).unwrap().connected);
        })
        .unwrap();
    }
    assert_eq!(transport.drivers.lock().unwrap().len(), 3);
}

fn window_workspace(window: &gpui_kit::Window, cx: &gpui_kit::App) -> gpui_kit::Entity<Workspace> {
    gpui_kit::base::Root::read(window, cx)
        .view()
        .clone()
        .downcast::<Workspace>()
        .unwrap()
}

#[gpui_kit::test]
fn tab_bar_settings_open_fresh_remote_and_local_sessions_in_the_main_pane(cx: &mut TestAppContext) {
    use nocterm_workspace::tab_settings::{TabAction, TabSettings};
    let (handle, workspace, initial, transport, _, settings) =
        fixture_with_settings(cx, false, None, true, None);
    let open = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.double_click("connection-free-header", cx);
        })
        .unwrap();
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            assert!(workspace.selected_local_terminal(cx).is_none());
            assert!(!workspace.local_terminal_is_visible(cx));
            workspace
                .active_item(cx)
                .unwrap()
                .view()
                .downcast::<TerminalView>()
                .unwrap()
        })
    };
    let choose = |action, cx: &mut TestAppContext| {
        cx.update(|cx| {
            settings.update::<TabSettings>(cx, move |settings| {
                settings.double_click = action;
            })
        })
        .now_or_never()
        .unwrap()
        .unwrap();
    };

    let remote = open(cx);
    assert_ne!(remote.entity_id(), initial.entity_id());
    emit(cx, &transport, 1, Event::Connected);
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.active_item(cx).unwrap().session_spec(cx),
            Some(spec("first.test"))
        );
    });
    choose(TabAction::Local, cx);
    let local = open(cx);
    emit(cx, &transport, 2, Event::Connected);
    assert!(local.read_with(cx, |view, cx| view.terminal().read(cx).is_local()));
    choose(TabAction::Active, cx);
    let another = open(cx);
    assert_ne!(local.entity_id(), another.entity_id());
    assert!(another.read_with(cx, |view, cx| view.terminal().read(cx).is_local()));
    assert_eq!(transport.drivers.lock().unwrap().len(), 4);
}
