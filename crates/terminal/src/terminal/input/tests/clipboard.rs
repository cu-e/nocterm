use super::*;
use futures::channel::oneshot;
use gpui_kit::ClipboardItem;

fn start_paste(
    terminal: &Entity<Terminal>,
    cx: &mut TestAppContext,
) -> oneshot::Sender<ClipboardRead> {
    let (send, receive) = oneshot::channel();
    terminal.update(cx, |terminal, cx| {
        let read = cx.spawn(async move |_, _| receive.await.unwrap_or(Ok(None)));
        terminal.paste_clipboard(read, cx);
    });
    cx.run_until_parked();
    send
}

#[gpui_kit::test]
fn delayed_pastes_and_keyboard_bytes_arrive_in_action_order(cx: &mut TestAppContext) {
    let (terminal, driver) = fixture(cx, false);
    terminal.update(cx, |terminal, cx| {
        terminal.handle_event(Event::Output(b"\x1b[?2004h".to_vec()), cx);
    });
    let first = start_paste(&terminal, cx);
    terminal.update(cx, |terminal, cx| {
        terminal.handle_event(Event::Output(b"\x1b[?2004l".to_vec()), cx);
        assert!(terminal.edit_text("b", cx));
    });
    let second = start_paste(&terminal, cx);
    terminal.update(cx, |terminal, _| assert!(terminal.send(b"c".to_vec())));

    second
        .send(Ok(Some(ClipboardItem::new_string("second".into()))))
        .unwrap();
    cx.run_until_parked();
    assert!(driver.next_command().now_or_never().is_none());
    first
        .send(Ok(Some(ClipboardItem::new_string("first".into()))))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(sent(&driver), b"\x1b[200~first\x1b[201~");
    assert_eq!(sent(&driver), b"b");
    assert_eq!(sent(&driver), b"second");
    assert_eq!(sent(&driver), b"c");
    assert!(driver.next_command().now_or_never().is_none());
}

#[gpui_kit::test]
fn cancelled_selection_read_does_not_block_following_keys(cx: &mut TestAppContext) {
    let (terminal, driver) = fixture(cx, false);
    let read = start_paste(&terminal, cx);
    terminal.update(cx, |terminal, cx| assert!(terminal.edit_text("b", cx)));
    read.send(Err(gpui_kit::ClipboardReadError::Unavailable))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(sent(&driver), b"b");
    assert!(driver.next_command().now_or_never().is_none());
}

#[gpui_kit::test]
fn disconnect_cancels_delayed_paste_and_queued_keyboard_bytes(cx: &mut TestAppContext) {
    let (terminal, driver) = fixture(cx, false);
    let read = start_paste(&terminal, cx);
    terminal.update(cx, |terminal, cx| {
        assert!(terminal.edit_text("b", cx));
        terminal.disconnect(cx);
    });
    cx.run_until_parked();
    assert!(read.is_canceled());
    assert!(matches!(
        driver.next_command().now_or_never().flatten(),
        Some(Command::Close) | None
    ));
}

#[gpui_kit::test]
fn terminal_replies_to_the_program_during_a_pending_clipboard_read(cx: &mut TestAppContext) {
    let (terminal, driver) = fixture(cx, false);
    let read = start_paste(&terminal, cx);
    terminal.update(cx, |terminal, cx| {
        assert!(terminal.edit_text("b", cx));
        terminal.handle_event(Event::Output(b"\x1b[5n".to_vec()), cx);
    });
    assert_eq!(sent(&driver), b"\x1b[0n");
    read.send(Ok(None)).unwrap();
    cx.run_until_parked();
    assert_eq!(sent(&driver), b"b");
}

#[gpui_kit::test]
fn clipboard_wait_bounds_queued_keys_and_keeps_accepted_bytes(cx: &mut TestAppContext) {
    let (terminal, driver) = fixture(cx, false);
    let read = start_paste(&terminal, cx);
    terminal.update(cx, |terminal, cx| {
        for _ in 0..63 {
            assert!(terminal.edit_text("a", cx));
        }
        assert!(!terminal.edit_text("b", cx));
        assert!(terminal.text_error().is_some());
    });
    read.send(Ok(Some(ClipboardItem::new_string("paste".into()))))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(sent(&driver), b"paste");
    for _ in 0..63 {
        assert_eq!(sent(&driver), b"a");
    }
    assert!(driver.next_command().now_or_never().is_none());
}
