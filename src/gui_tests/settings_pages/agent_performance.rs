//! Composed AI settings page performance and retained field behavior.
use super::*;
use nocterm_ai::AgentServerSettings;
use std::{io::Write as _, time::Instant};

fn configured_agents(count: usize) -> SettingsDocument {
    let mut document = SettingsDocument::default();
    document.register::<AiSettings>();
    let mut ai = AiSettings::default();
    for index in 0..count {
        ai.agents.insert(
            format!("custom-{index:04}"),
            AgentServerSettings {
                name: Some(format!("Custom agent {index}")),
                command: Some("/opt/example/agent".into()),
                args: Some(vec!["acp".into()]),
                ..Default::default()
            },
        );
    }
    document.set(ai);
    document
}

fn open_fixture(
    fixture: &SettingsFixture,
    cx: &mut TestAppContext,
) -> (gpui_kit::AnyWindowHandle, Entity<SettingsView>) {
    cx.update(|cx| {
        gpui_kit::open_window(test_window_options(), cx, |window, cx| {
            cx.new(|cx| {
                SettingsView::with_pages(
                    fixture.pages.clone(),
                    fixture.settings.clone(),
                    window,
                    cx,
                )
            })
        })
        .unwrap()
    })
}

#[gpui_kit::test]
#[ignore = "release profile of configured AI settings page construction and draw"]
fn measure_ai_settings_page(cx: &mut TestAppContext) {
    let count = std::env::var("NOCTERM_PROFILE_AGENT_COUNT")
        .map_or(Ok(32), |count| count.parse::<usize>())
        .unwrap();
    assert!(count <= 512);
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(count)), cx));
    let mut creation = Vec::new();
    let mut selection = Vec::new();
    for _ in 0..7 {
        let start = Instant::now();
        let (handle, view) = open_fixture(&fixture, cx);
        creation.push(start.elapsed());
        cx.run_until_parked();
        let start = Instant::now();
        cx.update_window(handle, |_, window, cx| {
            select_field_page("ai.enabled", window, cx);
            assert_eq!(view.read(cx).selected_page_id(), "ai");
        })
        .unwrap();
        selection.push(start.elapsed());
        cx.update_window(handle, |_, window, _| {
            assert!(window.try_find("ai-agent-claude").is_some());
            if count > 0 {
                assert!(window.try_find("ai-agent-custom-0000").is_some());
            }
            assert!(
                window
                    .try_find("settings-field-agent.claude.command")
                    .is_none()
            );
        })
        .unwrap();
        cx.update_window(handle, |_, window, _| window.remove_window())
            .unwrap();
        drop(view);
        cx.run_until_parked();
    }
    creation.sort_unstable();
    selection.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "agents={count} creation_p50={:?} creation_max={:?} selection_p50={:?} selection_max={:?}",
        creation[3],
        creation[6],
        selection[3],
        selection[6]
    )
    .unwrap();
}

fn args_row_height(window: &Window) -> gpui_kit::Pixels {
    window
        .find("settings-field-agent.custom-0000.args")
        .bounds()
        .size
        .height
}

#[gpui_kit::test]
fn agent_details_follow_current_settings_and_keep_an_invalid_draft_when_collapsed(
    cx: &mut TestAppContext,
) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(1)), cx));
    let (handle, view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        select_field_page("ai.enabled", window, cx);
        assert!(
            window
                .try_find("settings-field-agent.custom-0000.command")
                .is_none()
        );
        fixture
            .settings
            .update::<AiSettings>(cx, |settings| {
                settings.agents.get_mut("custom-0000").unwrap().command =
                    Some("/opt/new-agent".into());
            })
            .detach();
    })
    .unwrap();
    cx.run_until_parked();
    let clean_height = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("ai-agent-custom-0000", cx);
            window.render_frame(cx);
            assert_eq!(
                window.find("agent.custom-0000.command").value(),
                Some("/opt/new-agent")
            );
            args_row_height(window)
        })
        .unwrap();
    type_and_leave(cx, handle, &view, "agent.custom-0000.args", "not JSON");
    let invalid_height = cx
        .update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let height = args_row_height(window);
            assert!(
                height > clean_height,
                "the stacked field shows its diagnostic"
            );
            window.click("ai-agent-custom-0000", cx);
            window.render_frame(cx);
            assert!(
                window
                    .try_find("settings-field-agent.custom-0000.args")
                    .is_none()
            );
            height
        })
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("ai-agent-custom-0000", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("agent.custom-0000.args").value(),
            Some("not JSON")
        );
        assert_eq!(args_row_height(window), invalid_height);
        assert_eq!(
            fixture.settings.setting::<AiSettings>(cx).agents["custom-0000"].args,
            Some(vec!["acp".into()])
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn removing_an_agent_retires_its_opened_fields_before_the_id_returns(cx: &mut TestAppContext) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(1)), cx));
    let (handle, view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        select_field_page("ai.enabled", window, cx);
        window.click("ai-agent-custom-0000", cx);
        window.render_frame(cx);
    })
    .unwrap();
    type_and_leave(cx, handle, &view, "agent.custom-0000.args", "not JSON");
    cx.update_window(handle, |_, window, cx| {
        window.click("ai-agent-custom-0000", cx);
        fixture
            .settings
            .update::<AiSettings>(cx, |settings| {
                settings.agents.remove("custom-0000");
            })
            .detach();
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("ai-agent-custom-0000").is_none());
        fixture
            .settings
            .update::<AiSettings>(cx, |settings| {
                settings.agents.insert(
                    "custom-0000".into(),
                    AgentServerSettings {
                        command: Some("/opt/another-agent".into()),
                        ..Default::default()
                    },
                );
            })
            .detach();
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("agent.custom-0000.args").is_none());
        window.click("ai-agent-custom-0000", cx);
        window.render_frame(cx);
        assert_eq!(window.find("agent.custom-0000.args").value(), Some(""));
        assert_eq!(
            window.find("agent.custom-0000.command").value(),
            Some("/opt/another-agent")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn many_default_agent_choices_are_searchable_and_can_return_to_ask(cx: &mut TestAppContext) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(32)), cx));
    let (handle, _view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        select_field_page("ai.enabled", window, cx);
        window.click("ai-default-agent-choose", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_input(handle, "Custom agent 31");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(
            fixture
                .settings
                .setting::<AiSettings>(cx)
                .default_agent
                .as_deref(),
            Some("custom-0031")
        );
        window.render_frame(cx);
        window.click("ai-default-agent-choose", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_input(handle, "Ask");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            fixture.settings.setting::<AiSettings>(cx).default_agent,
            None
        )
    });
}

#[gpui_kit::test]
fn default_agent_picker_rechecks_availability_when_a_choice_disappears(cx: &mut TestAppContext) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(8)), cx));
    let (handle, _view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        select_field_page("ai.enabled", window, cx);
        window.click("ai-default-agent-choose", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_input(handle, "Custom agent 7");
    cx.update(|cx| {
        fixture
            .settings
            .update::<AiSettings>(cx, |settings| {
                settings.agents.remove("custom-0007");
            })
            .detach();
    });
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            fixture.settings.setting::<AiSettings>(cx).default_agent,
            None
        )
    });
}

#[gpui_kit::test]
fn the_builtin_default_agent_choices_remain_inline(cx: &mut TestAppContext) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(0)), cx));
    let (handle, _view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        select_field_page("ai.enabled", window, cx);
        assert!(window.try_find("ai-default-agent-choose").is_none());
        window.click(("ai-default-agent", 1usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(
            fixture
                .settings
                .setting::<AiSettings>(cx)
                .default_agent
                .as_deref(),
            Some("claude")
        );
        window.render_frame(cx);
        window.click(("ai-default-agent", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            fixture.settings.setting::<AiSettings>(cx).default_agent,
            None
        )
    });
}

#[gpui_kit::test]
#[ignore = "release profile of opening and searching the dense default-agent picker"]
fn measure_default_agent_picker(cx: &mut TestAppContext) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(512)), cx));
    let (handle, _view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        select_field_page("ai.enabled", window, cx)
    })
    .unwrap();
    let mut opened = Vec::new();
    let mut searched = Vec::new();
    for _ in 0..7 {
        let start = Instant::now();
        cx.update_window(handle, |_, window, cx| {
            window.click("ai-default-agent-choose", cx);
            window.render_frame(cx);
        })
        .unwrap();
        opened.push(start.elapsed());
        let start = Instant::now();
        cx.simulate_input(handle, "Custom agent 511");
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
        searched.push(start.elapsed());
        cx.update_window(handle, |_, window, cx| window.press("enter", cx))
            .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            assert_eq!(
                fixture
                    .settings
                    .setting::<AiSettings>(cx)
                    .default_agent
                    .as_deref(),
                Some("custom-0511")
            );
            window.render_frame(cx);
        })
        .unwrap();
    }
    opened.sort_unstable();
    searched.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "512 agents picker opening_p50={:?} opening_max={:?} search_p50={:?} search_max={:?}",
        opened[3],
        opened[6],
        searched[3],
        searched[6]
    )
    .unwrap();
}

fn scroll_to_agent_control(target: &'static str, delta: f32, window: &mut Window, cx: &mut App) {
    for _ in 0..160 {
        window.render_frame(cx);
        if window
            .try_find(target)
            .is_some_and(|element| element.visible())
        {
            return;
        }
        window.scroll(
            "ai-settings-list",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(delta))),
            cx,
        );
    }
    panic!("could not scroll to {target}");
}

#[gpui_kit::test]
fn the_dense_agent_list_scrolls_to_the_last_agent_and_retains_focused_input(
    cx: &mut TestAppContext,
) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(128)), cx));
    let (handle, _view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        window.resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(1100.)));
        select_field_page("ai.enabled", window, cx);
        assert!(window.try_find("ai-agent-custom-0127").is_none());
        scroll_to_agent_control("ai-agent-custom-0127", -380., window, cx);
        assert!(window.try_find("ai-agent-custom-0000").is_none());
        window.click("ai-agent-custom-0127", cx);
        scroll_to_agent_control("agent.custom-0127.args", -250., window, cx);
        window.click("agent.custom-0127.args", cx);
        window.press("ctrl-a", cx);
        scroll_to_agent_control("ai-enabled", 380., window, cx);
        window.input("not JSON", cx);
        scroll_to_agent_control("agent.custom-0127.args", -380., window, cx);
        assert_eq!(
            window.find("agent.custom-0127.args").value(),
            Some("not JSON")
        );
        scroll_to_agent_control("ai-agent-custom-0127", 250., window, cx);
        window.click("ai-agent-custom-0127", cx);
        window.render_frame(cx);
        assert!(window.try_find("agent.custom-0127.args").is_none());
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            fixture.settings.setting::<AiSettings>(cx).agents["custom-0127"].args,
            Some(vec!["acp".into()])
        )
    });
}

#[gpui_kit::test]
fn adding_and_removing_earlier_agents_does_not_shift_a_visible_tail_row(cx: &mut TestAppContext) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(128)), cx));
    let (handle, _view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        window.resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(1100.)));
        select_field_page("ai.enabled", window, cx);
        scroll_to_agent_control("ai-agent-custom-0127", -380., window, cx);
        fixture
            .settings
            .update::<AiSettings>(cx, |settings| {
                settings.agents.remove("custom-0000");
                for index in 0..6 {
                    settings.agents.insert(
                        format!("aaa-{index}"),
                        AgentServerSettings {
                            command: Some("/opt/example/agent".into()),
                            ..Default::default()
                        },
                    );
                }
            })
            .detach();
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("ai-agent-custom-0127").visible());
        window.click("ai-agent-custom-0127", cx);
        scroll_to_agent_control("agent.custom-0127.command", -250., window, cx);
        assert_eq!(
            window.find("agent.custom-0127.command").value(),
            Some("/opt/example/agent")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
#[ignore = "release profile of actual wheel events through dense agent settings"]
fn measure_dense_agent_scrolling(cx: &mut TestAppContext) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(512)), cx));
    let (handle, _view) = open_fixture(&fixture, cx);
    let elapsed = cx
        .update_window(handle, |_, window, cx| {
            window.resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(1100.)));
            select_field_page("ai.enabled", window, cx);
            let start = Instant::now();
            for _ in 0..64 {
                window.scroll(
                    "ai-settings-list",
                    gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                        gpui_kit::px(0.),
                        gpui_kit::px(-220.),
                    )),
                    cx,
                );
                window.render_frame(cx);
            }
            let elapsed = start.elapsed();
            assert!(window.try_find("ai-agent-custom-0000").is_none());
            scroll_to_agent_control("ai-agent-custom-0511", -380., window, cx);
            scroll_to_agent_control("ai-add-agent", -380., window, cx);
            elapsed
        })
        .unwrap();
    writeln!(
        std::io::stdout().lock(),
        "512 agents wheel_events=64 elapsed={elapsed:?}"
    )
    .unwrap();
}

#[gpui_kit::test]
fn membership_changes_on_both_sides_preserve_the_current_agent_scroll_anchor(
    cx: &mut TestAppContext,
) {
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(128)), cx));
    let (handle, _view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        window.resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(1100.)));
        select_field_page("ai.enabled", window, cx);
        scroll_to_agent_control("ai-agent-custom-0060", -380., window, cx);
        fixture
            .settings
            .update::<AiSettings>(cx, |settings| {
                settings.agents.remove("custom-0000");
                settings.agents.remove("custom-0127");
            })
            .detach();
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("ai-agent-custom-0060").visible());
    })
    .unwrap();
}

#[gpui_kit::test]
fn either_wheel_axis_moves_the_agent_list_by_the_same_distance(cx: &mut TestAppContext) {
    use gpui_kit::{ScrollDelta, point};
    let fixture =
        cx.update(|cx| init_with_settings(SettingsConfig::in_memory(configured_agents(128)), cx));
    let (handle, _view) = open_fixture(&fixture, cx);
    cx.update_window(handle, |_, window, cx| {
        window.resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(1100.)));
        select_field_page("ai.enabled", window, cx);
        let top = window.find("ai-enabled").bounds().top();
        window.scroll("ai-settings-list", ScrollDelta::Lines(point(0., -3.)), cx);
        assert!(window.find("ai-enabled").bounds().top() < top);
        window.scroll("ai-settings-list", ScrollDelta::Lines(point(3., 0.)), cx);
        assert_eq!(window.find("ai-enabled").bounds().top(), top);
    })
    .unwrap();
}
