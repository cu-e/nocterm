use super::*;
use gpui_kit::{InputEvent as _, MouseMoveEvent, ScrollDelta, ScrollWheelEvent, point, px};
use nocterm_ai::{history::SavedChat, metadata::ChatMetadataSource as _};

#[gpui_kit::test]
fn history_scrolls_to_unbuilt_rows_and_keeps_search_visible(cx: &mut TestAppContext) {
    let mut f = fixture(cx);
    let chats = (0..120)
        .map(|index| {
            let identity = f._directory.metadata.new_identity();
            let mut chat = SavedChat::for_identity("codex".into(), identity.id, index);
            chat.header.name = Some(format!("Chat {index:03}"));
            chat
        })
        .collect();
    reinstall_history(&mut f, chats, cx);
    cx.run_until_parked();
    let (first, last) = cx.update(|cx| {
        let panel = f.panel.read(cx);
        let row = |title| {
            let thread = panel
                .chat_documents()
                .find(|thread| thread.read(cx).title() == title)
                .unwrap();
            ("history-thread", thread.entity_id().as_u64())
        };
        (row("Chat 119"), row("Chat 000"))
    });
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find(first).visible());
        assert!(window.try_find(last).is_none());
        let position = window.find("agent-history-list").bounds().center();
        window.dispatch_event(
            MouseMoveEvent {
                position,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            ScrollWheelEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.), px(-12_000.))),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
        assert!(window.find(last).visible());
        assert!(window.try_find(first).is_none());
        replace_textbox("agent-history-search", "Chat 119", window, cx);
        window.render_frame(cx);
        assert!(window.find(first).visible());
        assert!(window.try_find(last).is_none());
    })
    .unwrap();
}
