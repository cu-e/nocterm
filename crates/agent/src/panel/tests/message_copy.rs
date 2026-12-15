use super::*;
use gpui_kit::{ClipboardItem, InputEvent as _, MouseButton, MouseDownEvent, MouseUpEvent};
use nocterm_ai::thread::Entry;

fn assert_copy_label(f: &Fixture, cx: &mut TestAppContext, expected: &str) {
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(("copy-message", 0usize)).label(),
            Some(expected)
        );
    })
    .unwrap();
}

fn click_painted_copy(
    f: &Fixture,
    cx: &mut TestAppContext,
    before_click: impl FnOnce(&mut App),
) -> String {
    cx.update_window(f.handle, |_, window, cx| {
        window.hover(("agent-entry", 0usize), cx);
        window.render_frame(cx);
        let position = window.find(("copy-message", 0usize)).bounds().center();
        window.simulate_mouse_move(position, cx);
        before_click(cx);
        window.dispatch_event(
            MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        cx.read_from_clipboard().unwrap().text().unwrap()
    })
    .unwrap()
}

#[gpui_kit::test]
fn copied_feedback_expires_after_the_last_click_and_clears_on_replacement(cx: &mut TestAppContext) {
    use std::time::Duration;

    let f = fixture(cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        restore_entries(&f, thread, vec![Entry::Agent("One".into())], cx);
    });
    assert_copy_label(&f, cx, "Copy");
    for _ in 0..2 {
        assert_eq!(click_painted_copy(&f, cx, |_| {}), "One");
        assert_copy_label(&f, cx, "Copied");
        cx.executor().advance_clock(Duration::from_secs(1));
        assert_copy_label(&f, cx, "Copied");
    }
    cx.executor().advance_clock(Duration::from_secs(1));
    assert_copy_label(&f, cx, "Copy");
    assert_eq!(click_painted_copy(&f, cx, |_| {}), "One");
    thread.update(cx, |thread, cx| {
        restore_entries(&f, thread, vec![Entry::Agent("Two".into())], cx);
    });
    assert_copy_label(&f, cx, "Copy");
}

#[gpui_kit::test]
fn copy_keeps_the_painted_agent_prefix_while_an_append_is_pending(cx: &mut TestAppContext) {
    let f = fixture(cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let prefix = "Ответ 世界";
    thread.update(cx, |thread, cx| {
        restore_entries(&f, thread, vec![Entry::Agent(prefix.into())], cx);
    });
    assert_eq!(
        click_painted_copy(&f, cx, |cx| {
            thread.update(cx, |thread, cx| {
                report_control(
                    thread,
                    SessionUpdate::AgentMessageChunk(Content::text(" plus text")),
                    cx,
                );
            });
        }),
        prefix
    );
    assert_eq!(
        click_painted_copy(&f, cx, |_| {}),
        format!("{prefix} plus text")
    );
}

#[gpui_kit::test]
fn a_painted_copy_cannot_read_a_replacement_transcript(cx: &mut TestAppContext) {
    let f = fixture(cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        restore_entries(&f, thread, vec![Entry::Agent("One".into())], cx);
    });
    assert_eq!(
        click_painted_copy(&f, cx, |cx| {
            cx.write_to_clipboard(ClipboardItem::new_string("Clipboard before click".into()));
            thread.update(cx, |thread, cx| {
                let mut saved = restored_projection(thread, cx);
                saved.entries = vec![Entry::Agent("Two".into())];
                thread.restore_content(saved, cx).unwrap();
                cx.notify();
            });
        }),
        "Clipboard before click"
    );
    assert_copy_label(&f, cx, "Copy");
    assert_eq!(click_painted_copy(&f, cx, |_| {}), "Two");
}

#[gpui_kit::test]
fn copying_a_sent_prompt_preserves_the_original_text_around_pictures(cx: &mut TestAppContext) {
    let f = fixture(cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        restore_entries(
            &f,
            thread,
            vec![Entry::User(vec![
                Content::text("привет "),
                prompt_image().content(),
                Content::text("что тут?\n[Image](#prompt-image-0)"),
            ])],
            cx,
        );
    });
    super::queue_layout::settle(&f, cx);
    assert_eq!(
        click_painted_copy(&f, cx, |_| {}),
        "привет что тут?\n[Image](#prompt-image-0)"
    );
}

#[gpui_kit::test]
fn copy_keeps_user_text_parts_in_order_and_omits_attachments(cx: &mut TestAppContext) {
    use nocterm_ai::model::content::ResourceReference;

    let f = fixture(cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        let attachment = Content::ResourceReference(ResourceReference {
            annotations: None,
            description: None,
            mime_type: None,
            name: "notes.txt".into(),
            size: None,
            title: None,
            uri: "file:///notes.txt".into(),
            meta: None,
        });
        restore_entries(
            &f,
            thread,
            vec![Entry::User(vec![
                Content::text("*first*"),
                attachment,
                Content::text(""),
                Content::text("二番目"),
            ])],
            cx,
        );
    });
    assert_eq!(click_painted_copy(&f, cx, |_| {}), "*first*\n\n二番目");
}
