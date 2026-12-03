use super::*;
use gpui_kit::{ClipboardItem, InputEvent as _, MouseButton, MouseDownEvent, MouseUpEvent};
use nocterm_ai::thread::Entry;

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
    assert_eq!(click_painted_copy(&f, cx, |_| {}), "Two");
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
