use super::*;
use gpui_kit::{
    Bounds, InputEvent, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, ScrollDelta, point, px,
};
use nocterm_ai::model::controls::{ConfigCategory, ConfigGroup};
use nocterm_workspace::WorkspaceEvent;

#[gpui_kit::test]
fn arrow_keys_move_between_filtered_models_and_enter_selects_the_highlight(
    cx: &mut TestAppContext,
) {
    let f = fixture(cx);
    let options = vec![
        ConfigGroup::new("other", "Other", vec![ConfigChoice::new("old", "5.5")]),
        ConfigGroup::new(
            "host",
            "Host",
            vec![ConfigChoice::new("remote", "OpenRouter 6.3")],
        ),
        ConfigGroup::new(
            "local",
            "Local",
            vec![ConfigChoice::new("direct", "GPT 6.3")],
        ),
    ];
    f.commands.config.set_options(vec![
        ConfigOption::select("model", "Model", "old", options).category(ConfigCategory::Model),
    ]);
    new_chat(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("config-picker-model", cx);
        window.input("6.3", cx);
    })
    .unwrap();
    cx.run_until_parked();
    for (key, selected) in [
        ("", "config-model-remote"),
        ("down", "config-model-direct"),
        ("up", "config-model-remote"),
        ("down", "config-model-direct"),
    ] {
        if !key.is_empty() {
            cx.simulate_keystrokes(f.handle, key);
        }
        cx.update_window(f.handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("config-model-old").is_none());
            let row = if selected == "config-model-remote" {
                1usize
            } else {
                3
            };
            assert!(window.within(("config-row", row)).find(selected).visible());
            assert_eq!(window.find(("config-row", row)).selected(), Some(true));
        })
        .unwrap();
    }
    assert!(f.commands.config.requests().is_empty());
    cx.simulate_keystrokes(f.handle, "enter");
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("agent-picker").is_none());
        assert_eq!(window.find("config-picker-model").label(), Some("GPT 6.3"));
    })
    .unwrap();
    assert!(f.commands.prompts.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn model_search_stays_visible_when_arrows_wrap_and_empty_results_ignore_enter(
    cx: &mut TestAppContext,
) {
    let f = fixture(cx);
    let options = (0..30)
        .map(|i| ConfigChoice::new(i.to_string(), format!("Version {i}")))
        .collect::<Vec<_>>();
    f.commands.config.set_options(vec![
        ConfigOption::select("model", "Model", "0", options).category(ConfigCategory::Model),
    ]);
    new_chat(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("config-picker-model", cx);
    })
    .unwrap();
    cx.simulate_keystrokes(f.handle, "up");
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        let last = window.find("config-model-29");
        assert_eq!(window.find(("config-row", 29usize)).selected(), Some(true));
        assert!(last.bounds().bottom() <= window.find("agent-picker").bounds().bottom());
        assert!(window.find("model-query").visible());
        window.input("No such version", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.simulate_keystrokes(f.handle, "down enter");
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("model-query").visible());
        assert!(window.try_find("config-model-29").is_none());
    })
    .unwrap();
    assert!(f.commands.config.requests().is_empty());
    assert!(f.commands.prompts.lock().unwrap().is_empty());
}

struct PanelHost(Entity<AgentPanel>);

impl gpui_kit::Render for PanelHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::div().size_full().child(self.0.clone())
    }
}

fn many_servers(f: &Fixture, cx: &mut TestAppContext) -> Rc<Directory> {
    let directory = Rc::new(Directory::new(std::cell::RefCell::new(
        (0..35)
            .map(|index| super::super::servers::summary(&format!("server-{index:02}"), None))
            .collect(),
    )));
    cx.update(|cx| {
        f.workspace.update(cx, |workspace, _| {
            workspace.set_connection_directory(directory.clone())
        });
    });
    directory
}

const ROW: &str = "attach-connection-server-10";

#[gpui_kit::test]
fn attachment_picker_only_requests_images_for_visible_servers(cx: &mut TestAppContext) {
    let f = fixture_with_width(cx, 18., workspace_resolver(), image_deps());
    let directory = many_servers(&f, cx);
    let icons = Rc::new(std::cell::RefCell::new(Vec::new()));
    let flags = Rc::new(std::cell::RefCell::new(Vec::new()));
    for (index, server) in directory.0.borrow_mut().iter_mut().enumerate() {
        for (image, requests) in [(&mut server.icon, &icons), (&mut server.flag, &flags)] {
            let requests = requests.clone();
            *image = Some(gpui_kit::ImageSource::from(
                move |_: &mut Window, _: &mut App| {
                    requests.borrow_mut().push(index);
                    None
                },
            ));
        }
    }

    new_chat(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("agent-attach-context", cx);
        window.render_frame(cx);
        for initial in [icons.take(), flags.take()] {
            assert!(initial.contains(&0));
            assert!(!initial.contains(&10));
        }

        window.scroll(
            "agent-picker",
            ScrollDelta::Pixels(point(px(0.), px(-240.))),
            cx,
        );
        icons.take();
        flags.take();
        window.refresh();
        window.render_frame(cx);
        for scrolled in [icons.take(), flags.take()] {
            assert!(scrolled.contains(&10));
            assert!(!scrolled.contains(&0));
            assert!(!scrolled.contains(&34));
        }
    })
    .unwrap();
}

fn scrolled_picker(f: &Fixture, cx: &mut TestAppContext) -> Bounds<Pixels> {
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("agent-attach-context", cx);
        let initial = window.find(ROW).bounds();
        window.scroll(
            "agent-picker",
            ScrollDelta::Pixels(point(px(0.), px(-240.))),
            cx,
        );
        let scrolled = window.find(ROW);
        assert!(scrolled.visible());
        assert!(scrolled.bounds().origin.y < initial.origin.y);
        window.hover(ROW, cx);
        scrolled.bounds()
    })
    .unwrap()
}

#[gpui_kit::test]
fn a_scrolled_attachment_picker_keeps_its_rows_and_accepts_selection_after_refresh(
    cx: &mut TestAppContext,
) {
    let f = fixture(cx);
    let directory = many_servers(&f, cx);
    new_chat(&f, cx);
    // Exercise the footer's own cache without a workspace ancestor retaining its state.
    cx.update_window(f.handle, |_, window, cx| {
        window.replace_root(cx, |_, _| PanelHost(f.panel.clone()));
    })
    .unwrap();
    let before = scrolled_picker(&f, cx);
    for event in [
        WorkspaceEvent::ItemsChanged,
        WorkspaceEvent::ActiveSessionChanged,
        WorkspaceEvent::ConnectionsChanged,
    ] {
        for _ in 0..3 {
            cx.update_window(f.handle, |_, window, cx| {
                window.draw(cx).clear(cx);
                assert_eq!(window.find(ROW).bounds(), before);
            })
            .unwrap();
        }
        cx.update(|cx| f.workspace.update(cx, |_, cx| cx.emit(event)));
        cx.run_until_parked();
        cx.update_window(f.handle, |_, window, cx| {
            window.draw(cx).clear(cx);
            assert_eq!(window.find(ROW).bounds(), before);
        })
        .unwrap();
    }
    directory
        .0
        .borrow_mut()
        .push(super::super::servers::summary("server-zz", None));
    cx.update(|cx| {
        f.workspace
            .update(cx, |_, cx| cx.emit(WorkspaceEvent::ConnectionsChanged))
    });
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.draw(cx).clear(cx);
        assert_eq!(window.find(ROW).bounds(), before);
        assert_eq!(
            window.find("attach-connection-server-zz").label(),
            Some("server-zz")
        );
        window.click(ROW, cx);
        let thread = f.panel.read(cx).current().unwrap();
        assert!(
            thread
                .read(cx)
                .composer()
                .attachments()
                .contains(&Attachment::Connection("server-10".into()))
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_attachment_click_survives_a_session_update_between_press_and_release(
    cx: &mut TestAppContext,
) {
    let f = fixture(cx);
    many_servers(&f, cx);
    new_chat(&f, cx);
    let position = scrolled_picker(&f, cx).center();
    cx.update_window(f.handle, |_, window, cx| {
        window.dispatch_event(
            MouseDownEvent {
                position,
                button: MouseButton::Left,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.update(|cx| {
        f.workspace
            .update(cx, |_, cx| cx.emit(WorkspaceEvent::ActiveSessionChanged))
    });
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.draw(cx).clear(cx);
        assert_eq!(window.find(ROW).bounds().center(), position);
        window.dispatch_event(
            MouseUpEvent {
                position,
                button: MouseButton::Left,
                modifiers: Default::default(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
        window.draw(cx).clear(cx);
        let thread = f.panel.read(cx).current().unwrap();
        assert!(
            thread
                .read(cx)
                .composer()
                .attachments()
                .contains(&Attachment::Connection("server-10".into()))
        );
        window.press("escape", cx);
        assert!(window.try_find("agent-picker").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn reopening_the_attachment_picker_starts_at_the_top(cx: &mut TestAppContext) {
    let f = fixture_with_width(cx, 18., workspace_resolver(), image_deps());
    many_servers(&f, cx);
    new_chat(&f, cx);
    scrolled_picker(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.press("escape", cx);
        window.draw(cx).clear(cx);
        window.click("agent-attach-context", cx);
        let heading = window.find("attach-local-terminal");
        assert!(heading.visible());
        assert!(heading.bounds().origin.y >= window.find("agent-picker").bounds().origin.y);
        window.click("attach-connection-server-00", cx);
        let thread = f.panel.read(cx).current().unwrap();
        assert!(
            thread
                .read(cx)
                .composer()
                .attachments()
                .contains(&Attachment::Connection("server-00".into()))
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn attachment_search_takes_focus_filters_and_restores_the_draft(cx: &mut TestAppContext) {
    let f = fixture(cx);
    many_servers(&f, cx);
    new_chat(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.focus(&f.panel.read(cx).composer_focus(cx), cx);
        window.input("draft", cx);
        window.click("agent-attach-context", cx);
        assert!(window.try_find("attachment-query").is_some());
        window.input("SERVER-10", cx);
        window.render_frame(cx);
        assert!(window.try_find("attach-connection-server-00").is_none());
        assert!(window.try_find(ROW).is_some());
        assert_eq!(f.panel.read(cx).composer_text(cx).as_ref(), "draft");
        window.click(ROW, cx);
        let thread = f.panel.read(cx).current().unwrap();
        assert!(
            thread
                .read(cx)
                .composer()
                .attachments()
                .contains(&Attachment::Connection("server-10".into()))
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("agent-picker").is_none());
        window.input(" continued", cx);
        window.render_frame(cx);
        assert_eq!(
            f.panel.read(cx).composer_text(cx).as_ref(),
            "draft continued"
        );
        window.click("agent-attach-context", cx);
        assert!(window.try_find("attach-connection-server-00").is_some());
        window.input("nothing matches", cx);
        window.render_frame(cx);
        assert!(
            window
                .try_find("No matching servers or terminals")
                .is_some()
        );
        window.click("agent-attach-context", cx);
        window.render_frame(cx);
        window.input("!", cx);
        window.render_frame(cx);
        assert_eq!(
            f.panel.read(cx).composer_text(cx).as_ref(),
            "draft continued!"
        );
    })
    .unwrap();
}
