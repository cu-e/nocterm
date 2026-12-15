use super::*;
use nocterm_ai::model::content::Content;
use nocterm_ai::model::controls::{ConfigChoice, ConfigOption};
use nocterm_ai::model::session::{PromptOutcome, SessionNotice, SessionUpdate, StopReason};
use nocterm_ai::model::usage::{ContextUsage, TokenTotals};

mod context_usage;
mod image_selection;
mod menu_stability;

#[gpui_kit::test]
fn attach_menu_lists_servers_under_their_folders(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let server = |id: &str, group: Option<&str>| nocterm_workspace::ConnectionSummary {
        id: id.to_owned().into(),
        name: id.to_owned().into(),
        group: group.map(|group| group.to_owned().into()),
        description: Default::default(),
        target: serde_json::from_value(
            serde_json::json!({"host":"example.test", "port":22, "user":"user"}),
        )
        .unwrap(),
        icon: None,
        flag: None,
    };
    let directory = Rc::new(Directory::new(std::cell::RefCell::new(vec![
        server("proxmox", Some("homelab")),
        server("backup", None),
        server("ai-server", Some("homelab")),
    ])));
    cx.update(|cx| {
        f.workspace.update(cx, |workspace, _| {
            workspace.set_connection_directory(directory.clone())
        })
    });
    new_chat(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("agent-attach-context", cx);
        window.render_frame(cx);
        let bounds = |id: &str| window.find(id.to_owned()).bounds();
        let backup = bounds("attach-connection-backup");
        let folder = bounds("attach-group-homelab");
        let ai = bounds("attach-connection-ai-server");
        let proxmox = bounds("attach-connection-proxmox");
        assert!(backup.origin.y < folder.origin.y);
        assert!(folder.origin.y < ai.origin.y && ai.origin.y < proxmox.origin.y);
        // Servers in a folder sit indented under it.
        assert!(ai.origin.x > folder.origin.x + gpui_kit::px(8.));
        assert_eq!(proxmox.origin.x, ai.origin.x);
        assert_eq!(backup.origin.x, folder.origin.x);
        window.click("attach-group-homelab", cx);
        let thread = f.panel.read(cx).current().unwrap();
        assert!(
            thread
                .read(cx)
                .composer()
                .attachments()
                .contains(&Attachment::Group("homelab".into()))
        );
    })
    .unwrap();
}

#[test]
fn implicit_markdown_images_are_disabled_and_config_labels_show_selection() {
    assert_eq!(
        crate::panel::widgets::safe_markdown("![secret](file:///hidden)<img src='x'>"),
        "[secret](file:///hidden)&lt;img src='x'>"
    );
    let option = ConfigOption::select(
        "model",
        "Model",
        "one",
        vec![ConfigChoice::new("one", "First")],
    );
    assert_eq!(crate::thread::config_label(&option), "First");
}

#[test]
fn markdown_preserves_ordinary_text_and_neutralizes_each_image_syntax() {
    use crate::panel::widgets::safe_markdown;
    for (source, expected) in [
        ("λ! (x < y) ![", "λ! (x < y) ["),
        ("普通! a < b <im", "普通! a < b <im"),
        ("![[cat]]", "[[cat]]"),
        ("<img src='λ'><img>", "&lt;img src='λ'>&lt;img>"),
        ("<![λ]<img![中]", "<[λ]&lt;img[中]"),
    ] {
        assert_eq!(safe_markdown(source), expected);
    }
}

#[test]
#[ignore = "manual measurement of agent Markdown image neutralization"]
fn measure_markdown_preparation() {
    use crate::panel::widgets::safe_markdown;
    use std::{hint::black_box, io::Write as _, time::Instant};
    for (name, unit, expected) in [
        ("plain", "λ! a < b\n", "λ! a < b\n"),
        ("markdown", "![λ](x)\n", "[λ](x)\n"),
        ("html", "<img src='x'>\n", "&lt;img src='x'>\n"),
        ("mixed", "![λ](x)<img>\n", "[λ](x)&lt;img>\n"),
    ] {
        let repeats = 1024 * 1024 / unit.len();
        let input = unit.repeat(repeats);
        assert_eq!(safe_markdown(&input), expected.repeat(repeats));
        let start = Instant::now();
        for _ in 0..32 {
            black_box(safe_markdown(black_box(&input)));
        }
        writeln!(std::io::stdout().lock(), "{name}: {:?}", start.elapsed()).unwrap();
    }
}

#[test]
fn streamed_markdown_disables_images_at_every_chunk_boundary() {
    use crate::panel::widgets::{safe_markdown, safe_markdown_extension};
    let source = "текст ![secret](file:///hidden)<img src='x'> end";
    for (boundary, _) in source.char_indices() {
        let prefix = safe_markdown(&source[..boundary]);
        let streamed = safe_markdown_extension(source, boundary)
            .map(|extension| prefix + &extension)
            .unwrap_or_else(|| safe_markdown(source));
        assert_eq!(
            streamed,
            "текст [secret](file:///hidden)&lt;img src='x'> end"
        );
    }
    assert_eq!(safe_markdown_extension(source, 1), None);
    assert_eq!(
        safe_markdown_extension(source, source.len() - 4).as_deref(),
        Some(" end")
    );
}
#[gpui_kit::test]
fn image_preparation_runs_once_and_renders_a_cached_small_static_preview(cx: &mut TestAppContext) {
    let codec = image_codec();
    let f = fixture_with_width(
        cx,
        26.,
        workspace_resolver(),
        crate::ImageDeps::new(codec.clone(), codec.clone()),
    );
    f.connector.support_images();
    new_chat(&f, cx);
    let data = image_bytes();
    let expected = Arc::new(gpui_kit::Image::from_bytes(
        gpui_kit::ImageFormat::Png,
        data,
    ));
    cx.update(|cx| assert!(!expected.is_asset_cached(cx)));
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        thread
            .accept_composer_images(vec![prompt_image()], cx)
            .unwrap();
    });
    cx.update_window(f.handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(codec.requests().len(), 1);
    cx.update_window(f.handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.draw(cx).clear(cx);
        assert!(window.find(("remove-image", 0usize)).bounds().size.height > gpui_kit::px(0.));
        assert!(!expected.is_asset_cached(cx));
    })
    .unwrap();
    assert_eq!(codec.requests().len(), 1);
    thread.update(cx, |thread, cx| {
        thread.send(
            format!("before{}after", nocterm_ai::images::INLINE_IMAGE),
            cx,
        )
    });
    super::queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, _| {
        let bubble = window.find(("agent-user-bubble", 0usize)).bounds();
        let chip = window.find(("user-image", 1usize)).bounds();
        assert!(bubble.size.height < gpui_kit::rems(10.).to_pixels(window.rem_size()));
        assert!(chip.size.height <= gpui_kit::rems(1.5).to_pixels(window.rem_size()));
        let padding = gpui_kit::rems(1.5).to_pixels(window.rem_size());
        assert!(
            bubble.size.height <= chip.size.height + padding,
            "{bubble:?} {chip:?}"
        );
        assert!(chip.left() > bubble.left() + padding, "before the chip");
        assert!(chip.right() < bubble.right() - padding, "after the chip");
        assert!(chip.top() > bubble.top() && chip.bottom() < bubble.bottom());
        assert!(window.try_find(("remove-image", 0usize)).is_none());
    })
    .unwrap();
    assert_eq!(
        codec.requests().len(),
        1,
        "the transcript reuses the composer preview"
    );
}

#[gpui_kit::test]
fn sent_pictures_follow_inline_text_newlines_and_natural_wrap(cx: &mut TestAppContext) {
    use nocterm_ai::images::INLINE_IMAGE as picture;

    let f = fixture_with_width(cx, 24., workspace_resolver(), image_deps());
    f.connector.support_images();
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        thread
            .accept_composer_images(vec![prompt_image(); 4], cx)
            .unwrap();
        thread.send(
            format!(
                "a{picture}{picture}b\n    {picture} {}{picture}!",
                "text ".repeat(14)
            ),
            cx,
        );
    });
    super::queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, _| {
        let bubble = window.find(("agent-user-bubble", 0usize)).bounds();
        let chip = |part: usize| window.find(("user-image", part)).bounds();
        let [first, second, indented, wrapped] = [1, 2, 4, 6].map(chip);
        assert_eq!(first.top(), second.top());
        assert!(first.right() <= second.left());
        assert!(indented.top() >= second.bottom());
        assert!(wrapped.top() >= indented.bottom());
        for bounds in [first, second, indented, wrapped] {
            assert!(bounds.left() > bubble.left() && bounds.right() < bubble.right());
            assert!(bounds.top() > bubble.top() && bounds.bottom() < bubble.bottom());
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn pasting_an_image_previews_the_inspected_decode_and_sends_the_original(cx: &mut TestAppContext) {
    let codec = image_codec();
    codec.reuse_inspected_decode();
    let f = fixture_with_width(
        cx,
        26.,
        workspace_resolver(),
        crate::ImageDeps::new(codec.clone(), codec.clone()),
    );
    f.connector.support_images();
    new_chat(&f, cx);
    super::queue_layout::settle(&f, cx);
    let (notifications, _observer) = super::invalidation::count_panel_notifications(&f, cx);
    let data = image_bytes();
    let preview = Arc::new(gpui_kit::Image::from_bytes(
        gpui_kit::ImageFormat::Png,
        data.clone(),
    ));
    f.panel
        .update(cx, |panel, cx| panel.add_image_bytes(data, cx));
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        // The footer must update in the normal cached draw.
        window.draw(cx).clear(cx);
        assert!(window.find(("remove-image", 0usize)).bounds().size.height > gpui_kit::px(0.));
        assert!(!preview.is_asset_cached(cx));
    })
    .unwrap();
    assert_eq!(notifications.get(), 0, "pasting stays in the chat's footer");

    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| thread.send("send pasted image".into(), cx));
    super::queue_layout::settle(&f, cx);
    let requests = f.commands.prompts.lock().unwrap();
    assert!(requests[0].content.contains(&prompt_image().content()));
    assert!(matches!(
        codec.requests().as_slice(),
        [nocterm_ai::testing::ImageRequest::Inspect(_)]
    ));
}

#[gpui_kit::test]
fn sending_while_the_attachment_preview_loads_keeps_the_chip_in_place_until_hover(
    cx: &mut TestAppContext,
) {
    let codec = image_codec();
    let images = crate::ImageDeps::new(codec.clone(), codec.clone());
    let f = fixture_with_width(cx, 26., workspace_resolver(), images.clone());
    f.connector.support_images();
    new_chat(&f, cx);
    let permits = (0..4)
        .map(|_| images.admit_work().unwrap())
        .collect::<Vec<_>>();
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let attachment = prompt_image();
    let payload = attachment.content();
    thread.update(cx, |thread, cx| {
        thread.accept_composer_images(vec![attachment], cx).unwrap();
    });
    super::queue_layout::settle(&f, cx);
    thread.update(cx, |thread, cx| {
        thread.send("send loading image".into(), cx)
    });
    super::queue_layout::settle(&f, cx);
    assert!(codec.requests().is_empty());
    assert!(
        f.commands.prompts.lock().unwrap()[0]
            .content
            .contains(&payload)
    );
    let layout = |cx: &mut TestAppContext| {
        cx.update_window(f.handle, |_, window, _| {
            (
                window.find(("agent-user-bubble", 0usize)).bounds(),
                window.find(("user-image", 1usize)).bounds(),
            )
        })
        .unwrap()
    };
    let loading = layout(cx);
    drop(permits);
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.draw(cx).clear(cx);
    })
    .unwrap();
    assert_eq!(layout(cx), loading);
    cx.update_window(f.handle, |_, window, cx| {
        window.hover(("user-image", 1usize), cx);
    })
    .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    super::queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, _| {
        let tip = window.find("image-chip-preview").bounds();
        assert!(!tip.contains(&window.mouse_position()));
    })
    .unwrap();
    assert_eq!(layout(cx), loading);
    assert_eq!(codec.requests().len(), 1);
}

#[gpui_kit::test]
fn agent_popup_is_anchored_to_header_and_dismisses(cx: &mut TestAppContext) {
    let f = fixture(cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("agent-picker").is_none());
        let trigger = window.find("agent-new-thread").bounds();
        window.click("agent-new-thread", cx);
        let picker = window.find("agent-picker").bounds();
        assert!(picker.origin.y >= trigger.bottom());
        for agent in ["codex", "claude", "hermes"] {
            let row = window
                .find(gpui_kit::SharedString::from(format!("new-agent-{agent}")))
                .bounds();
            assert_eq!(row.origin.x, picker.origin.x);
            assert_eq!(row.size.width, picker.size.width);
        }
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("agent-picker").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn composer_popups_select_config_modes_and_context(cx: &mut TestAppContext) {
    let f = fixture_with_width(cx, 18., workspace_resolver(), image_deps());
    f.commands.config.set_options(vec![ConfigOption::select(
        "model",
        "Model",
        "one",
        vec![
            ConfigChoice::new(
                "one",
                "Very long selected model name that must fit the narrow panel",
            ),
            ConfigChoice::new("two", "Second"),
        ],
    )]);
    f.commands.config.set_modes(ask_and_code());
    new_chat(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        let composer = window.find("agent-composer").bounds();
        let send = window.find("agent-send").bounds();
        assert!(send.right() <= composer.right());
        assert!(send.origin.x >= composer.origin.x);
        let selector = window.find("config-picker-model").bounds();
        assert!(selector.right() <= send.origin.x);
        assert_eq!(window.find("mode-picker").label(), Some("Ask"));
        window.click("config-picker-model", cx);
        let picker = window.find("agent-picker").bounds();
        assert!(picker.bottom() <= selector.origin.y);
        let row = window.find("config-model-two").bounds();
        assert_eq!(row.origin.x, picker.origin.x);
        assert_eq!(row.size.width, picker.size.width);
        window.click("config-model-two", cx);
        assert!(window.try_find("agent-picker").is_none());
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.click("mode-picker", cx);
        window.click("mode-code", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("mode-picker").label(), Some("Code"));
        window.click("agent-attach-context", cx);
        window.click("attach-local-terminal", cx);
        assert!(
            f.panel
                .read(cx)
                .current()
                .unwrap()
                .read(cx)
                .composer()
                .attachments()
                .is_empty()
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(window.try_find("agent-picker").is_none());
        window.click("agent-maximize", cx);
        window.render_frame(cx);
        let composer = window.find("agent-composer").bounds();
        let send = window.find("agent-send").bounds();
        assert!(send.right() <= composer.right());
        assert!(send.origin.x >= composer.origin.x);
    })
    .unwrap();
}

#[test]
fn chat_title_and_usage_handle_empty_unicode_unknown_and_overflow() {
    use nocterm_ai::thread::{Entry, ThreadState};
    let mut state = ThreadState {
        title: Some("Provider title".into()),
        ..Default::default()
    };
    let title = crate::thread::chat_title;
    assert_eq!(title(None, &state), "New Agent");
    assert_eq!(title(Some("Mine"), &state), "Mine");
    state.entries.push(Entry::User(vec![Content::Text(
        nocterm_ai::model::content::Text::new("Привет 🌍"),
    )]));
    assert_eq!(title(None, &state), "Provider title");
    assert_eq!(title(Some("  "), &state), "Provider title");
    state.title = None;
    assert_eq!(title(None, &state), "Привет 🌍");
    assert_eq!(crate::panel::usage::usage_fraction(None), 0.);
    for (used, size, expected) in [
        (50, 100, 0.5),
        (120, 100, 1.),
        (100, 0, 0.),
        (85, 100, 0.85),
    ] {
        let usage = ContextUsage::new(used, size);
        assert_eq!(crate::panel::usage::usage_fraction(Some(&usage)), expected);
    }
}

fn ask_and_code() -> nocterm_ai::model::controls::Modes {
    use nocterm_ai::model::controls::{ModeChoice, Modes};
    Modes::new(
        "ask",
        vec![
            ModeChoice::new("ask", "Ask"),
            ModeChoice::new("code", "Code"),
        ],
    )
}

#[gpui_kit::test]
fn a_separate_mode_picker_remembers_a_selection_across_restarts(cx: &mut TestAppContext) {
    let mut f = fixture(cx);
    f.commands.config.set_modes(ask_and_code());
    new_chat(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("mode-picker", cx);
        window.click("mode-code", cx);
    })
    .unwrap();
    cx.run_until_parked();
    install_fixture(&mut f, fixture_services, cx);
    new_chat(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("mode-picker").label(), Some("Code"));
    })
    .unwrap();
}

#[test]
fn transcript_activity_tracks_only_live_reasoning_and_unfinished_tools() {
    use nocterm_ai::thread::Entry;
    let tool = |status| {
        Entry::Tool(serde_json::from_value(serde_json::json!({"toolCallId":"call","title":"Read terminal","status":status,"kind":"read"})).unwrap())
    };
    let mut entries = vec![
        Entry::Thought("Earlier thought".into()),
        Entry::Agent("Answer".into()),
        Entry::Thought("Live thought".into()),
    ];
    assert!(!crate::panel::widgets::entry_is_live(&entries, 0, true));
    assert!(crate::panel::widgets::entry_is_live(&entries, 2, true));
    assert!(!crate::panel::widgets::entry_is_live(&entries, 2, false));
    entries.push(tool("in_progress"));
    assert!(!crate::panel::widgets::entry_is_live(&entries, 2, true));
    assert!(crate::panel::widgets::entry_is_live(&entries, 3, true));
    for status in ["completed", "failed"] {
        entries[3] = tool(status);
        assert!(!crate::panel::widgets::entry_is_live(&entries, 3, true));
    }
    entries[3] = tool("pending");
    assert!(crate::panel::widgets::entry_is_live(&entries, 3, true));
    assert!(!crate::panel::widgets::entry_is_live(&entries, 3, false));
}

#[gpui_kit::test]
fn compact_chips_and_live_reasoning_respect_narrow_layout_and_reduced_motion(
    cx: &mut TestAppContext,
) {
    let f = fixture_with_width(cx, 18., workspace_resolver(), image_deps());
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| thread.send("Question".into(), cx));
    cx.run_until_parked();
    thread.update(cx, |thread, cx| {
        report_control(
            thread,
            SessionUpdate::AgentThoughtChunk(Content::Text(nocterm_ai::model::content::Text::new(
                "Inspecting the current terminal carefully before running commands",
            ))),
            cx,
        )
    });
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        let chips = window.find("agent-attachment-chips").bounds();
        let chip = window.find("chip-Terminal").bounds();
        assert!(chip.size.width < chips.size.width);
        assert_eq!(chip.origin.x, chips.origin.x);
        let panel = window.find("agent-panel").bounds();
        let bubble = window.find(("agent-user-bubble", 0usize)).bounds();
        assert!(bubble.right() <= panel.right());
        let user_row = window.find(("agent-entry", 0usize)).bounds();
        assert_eq!(bubble.right(), user_row.right() - gpui_kit::px(12.));
        assert!(
            bubble.size.width < user_row.size.width * 0.5,
            "short bubble should fit its content"
        );
        let thought = window.find(("thought", 1usize)).bounds();
        assert!(
            thought.right() <= panel.right(),
            "thought {thought:?} outside panel {panel:?}; entry {:?}",
            window.find(("agent-entry", 1usize)).bounds()
        );
        assert!(
            window.simulate_next_frame(cx) > 0,
            "live reasoning must animate"
        );
        cx.set_reduce_motion(true);
        window.render_frame(cx);
        assert_eq!(
            window.simulate_next_frame(cx),
            0,
            "reduced motion must stop animation"
        );
    })
    .unwrap();
    cx.update(|cx| cx.set_reduce_motion(false));
    complete_active(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        // Deliver final publication/layout callbacks before checking sustained animation.
        window.simulate_next_frame(cx);
        window.render_frame(cx);
        assert_eq!(
            window.simulate_next_frame(cx),
            0,
            "completed reasoning must be static"
        );
        window.click("chip-Terminal", cx);
        assert!(
            f.panel
                .read(cx)
                .current()
                .unwrap()
                .read(cx)
                .composer()
                .attachments()
                .is_empty()
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn expanded_long_mcp_command_json_and_reasoning_stay_within_narrow_panel(cx: &mut TestAppContext) {
    let f = fixture_with_width(cx, 18., workspace_resolver(), image_deps());
    new_chat(&f, cx);
    let long = "very_long_unbroken_argument_".repeat(300);
    cx.update(|cx| {
        f.panel.read(cx).current().unwrap().update(cx, |thread, cx| {
            restore_entries(&f,thread,vec![nocterm_ai::thread::Entry::Tool(serde_json::from_value(serde_json::json!({"toolCallId":"mcp","title":format!("terminal.run_command {long}"),"status":"completed","kind":"execute","content":[{"type":"content","content":{"type":"text","text":long}}]})).unwrap())],cx);
            cx.notify();
        });
    });
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("tool-call", 0usize), cx);
        let panel = window.find("agent-panel").bounds();
        for id in ["agent-entry", "tool-call", "tool-output"] {
            let bounds = window.find((id, 0usize)).bounds();
            assert!(
                bounds.right() <= panel.right(),
                "{id}: {bounds:?}, panel {panel:?}"
            );
            assert!(bounds.origin.x >= panel.origin.x);
        }
        // Wrapped, the output is tall enough to push the header out of view.
        window.scroll(
            "agent-transcript-area",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                gpui_kit::px(0.),
                gpui_kit::px(1_000_000.),
            )),
            cx,
        );
        window.render_frame(cx);
        window.click(("tool-call", 0usize), cx);
        window.render_frame(cx);
        assert!(window.try_find(("tool-output", 0usize)).is_none());
    })
    .unwrap();
    cx.update(|cx| {
        f.panel
            .read(cx)
            .current()
            .unwrap()
            .update(cx, |thread, cx| {
                restore_entries(
                    &f,
                    thread,
                    vec![nocterm_ai::thread::Entry::Thought(format!(
                        "Inspecting command `{long}`\n\n```json\n{{\"command\":\"{long}\"}}\n```"
                    ))],
                    cx,
                );
                cx.notify();
            });
    });
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("thought", 0usize), cx);
        let panel = window.find("agent-panel").bounds();
        for id in ["agent-entry", "thought", "thought-output"] {
            let bounds = window.find((id, 0usize)).bounds();
            assert!(
                bounds.right() <= panel.right(),
                "{id}: {bounds:?}, panel {panel:?}"
            );
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn a_file_of_any_kind_goes_with_the_message_as_a_link_and_shows_as_a_chip(cx: &mut TestAppContext) {
    let f = fixture(cx);
    lazy_start(&f, cx);
    new_chat(&f, cx);
    let file = f._directory.path().join("report.pdf");
    std::fs::write(&file, b"%PDF").unwrap();
    cx.update(|cx| {
        f.panel
            .update(cx, |panel, cx| panel.attach_paths(vec![file.clone()], cx))
    });
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(("file-chip", 0usize)).is_some());
    })
    .unwrap();
    exchange(&f, "read it", "ok", cx);
    let prompt = f.commands.prompts.lock().unwrap()[0].clone();
    assert!(prompt.content.iter().any(|part| matches!(
        part,
        Content::ResourceReference(link) if link.name == "report.pdf" && link.uri.starts_with("file://")
    )));
    cx.update(|cx| {
        let thread = f.panel.read(cx).current().unwrap();
        assert!(thread.read(cx).composer().files().is_empty());
    });
}
