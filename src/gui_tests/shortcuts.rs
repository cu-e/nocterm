//! Shortcuts pressed in a connected terminal reach the workspace.
use gpui_kit::{
    AppContext as _, Focusable as _, TestAppContext, component::WindowExt as _,
    test::TestWindowExt as _,
};

use super::fixture;

#[gpui_kit::test]
fn new_tab_shortcut_from_connected_terminal_opens_menu(cx: &mut TestAppContext) {
    let (handle, _, _, _) = fixture(cx);
    cx.update_window(handle, |_, window, cx| {
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-t"
            } else {
                "ctrl-shift-t"
            },
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("menu-new-connection").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn settings_shortcut_from_connected_terminal_opens_settings(cx: &mut TestAppContext) {
    let (handle, workspace, _, _) = fixture(cx);
    cx.update_window(handle, |_, window, cx| {
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-,"
            } else {
                "ctrl-,"
            },
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(workspace.read(cx).items(cx).count(), 2);
        let settings = workspace
            .read(cx)
            .find_item::<nocterm_settings_ui::SettingsView>(cx)
            .unwrap();
        assert!(settings.read(cx).focus_handle(cx).is_focused(window));
    })
    .unwrap();
}

#[gpui_kit::test]
fn command_palette_takes_typing_and_runs_the_command_from_the_terminal(cx: &mut TestAppContext) {
    let (handle, workspace, _, _) = fixture(cx);
    cx.update_window(handle, |_, window, cx| {
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-shift-p"
            } else {
                "ctrl-shift-p"
            },
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
    }
    cx.update_window(handle, |_, window, _| {
        assert!(window.try_find("dialog").is_some())
    })
    .unwrap();
    // Typing goes straight into the palette's search field.
    cx.simulate_input(handle, "open settings");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            workspace
                .read(cx)
                .find_item::<nocterm_settings_ui::SettingsView>(cx)
                .is_some(),
            "the command ran"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn command_palette_reopens_with_a_fresh_query_on_the_original_terminal(cx: &mut TestAppContext) {
    let (handle, _, terminal, _) = fixture(cx);
    cx.update_window(handle, |_, window, cx| {
        nocterm_workspace::command_palette::open(window, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_input(handle, "there is no command with this name");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("index-path(0,0,0)").is_none());
        window.close_dialog(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(terminal.read(cx).focus_handle(cx).is_focused(window));
        nocterm_workspace::command_palette::open(window, cx);
        window.render_frame(cx);
        assert!(window.find("index-path(0,0,0)").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "workspace::find");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("find-previous").visible());
        assert!(terminal.read(cx).focus_handle(cx).is_focused(window));
    })
    .unwrap();
}

#[gpui_kit::test]
fn command_palette_reveals_offscreen_results_during_keyboard_navigation(cx: &mut TestAppContext) {
    let (handle, _, _, _) = fixture(cx);
    cx.update_window(handle, |_, window, cx| {
        nocterm_workspace::command_palette::open(window, cx);
        window.render_frame(cx);
        assert!(
            !window
                .try_find("index-path(0,20,0)")
                .is_some_and(|row| row.visible())
        );
        for _ in 0..20 {
            window.press("down", cx);
            window.render_frame(cx);
        }
        assert!(window.find("index-path(0,20,0)").visible());
    })
    .unwrap();
    cx.simulate_input(handle, "workspace::find");
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("find-previous").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn command_palette_bounds_row_builds_after_a_broad_query(cx: &mut TestAppContext) {
    use gpui_kit::{
        ParentElement as _,
        component::command::{Command, CommandItem},
        div, px,
    };
    use std::{cell::Cell, rc::Rc};

    const MATCHES: usize = 256;
    let (handle, _, _, _) = fixture(cx);
    let builds = Rc::new(Cell::new(0));
    cx.update_window(handle, |_, window, cx| {
        let items = (0..MATCHES * 2).map(|index| {
            let name = if index % 2 == 0 { "Zoom" } else { "Apply" };
            let label = format!("{name} action {index}");
            let builds = builds.clone();
            CommandItem::new().label(label.clone()).child(move |_, _| {
                builds.set(builds.get() + 1);
                div().child(label.clone())
            })
        });
        let command = Command::new_with_lazy_row_measurement(window, cx)
            .items(items)
            .max_h(px(420.))
            .install(cx);
        let field = command.clone();
        window.open_dialog(cx, move |dialog, _, _| dialog.child(command.clone()));
        field.update(cx, |state, cx| state.focus(window, cx));
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    builds.set(0);
    cx.simulate_input(handle, "z");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("index-path(0,0,0)").visible());
        assert!(window.try_find("index-path(0,1,0)").is_none());
    })
    .unwrap();
    assert!(
        (1..MATCHES / 2).contains(&builds.get()),
        "built {} rows for {MATCHES} matches",
        builds.get()
    );
}

#[gpui_kit::test]
#[ignore = "manual command palette render cost measurement"]
fn measure_command_palette_render_cost(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    const FRAMES: usize = 30;
    let (handle, _, _, _) = fixture(cx);
    for (label, query) in [
        ("closed", None),
        ("open", Some("")),
        ("filtered", Some("open")),
    ] {
        if let Some(query) = query {
            cx.update_window(handle, |_, window, cx| {
                nocterm_workspace::command_palette::open(window, cx);
                window.render_frame(cx);
            })
            .unwrap();
            cx.simulate_input(handle, query);
        }
        cx.run_until_parked();
        let mut elapsed = [0; FRAMES];
        for sample in &mut elapsed {
            *sample = cx
                .update_window(handle, |_, window, cx| {
                    let start = Instant::now();
                    window.render_frame(cx);
                    start.elapsed().as_micros()
                })
                .unwrap();
            cx.run_until_parked();
        }
        elapsed.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{label}: p50={} µs, p95={} µs",
            elapsed[FRAMES / 2],
            elapsed[28]
        )
        .unwrap();
        if query.is_some() {
            cx.update_window(handle, |_, window, cx| window.close_dialog(cx))
                .unwrap();
        }
    }
}

#[gpui_kit::test]
fn close_shortcut_from_connected_terminal_closes_tab(cx: &mut TestAppContext) {
    let (handle, workspace, _, _) = fixture(cx);
    cx.update_window(handle, |_, window, cx| {
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-w"
            } else {
                "ctrl-shift-w"
            },
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        workspace.read_with(cx, |workspace, cx| workspace.items(cx).count()),
        0
    );
}

#[path = "themes.rs"]
mod themes;
