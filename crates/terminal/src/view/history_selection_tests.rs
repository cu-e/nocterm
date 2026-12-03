use super::*;
use nocterm_workspace::{ClearSelection, FindNextSelection};

#[gpui_kit::test]
fn selecting_retained_history_enables_commands_and_copies_the_whole_text(cx: &mut TestAppContext) {
    let (handle, _, transport) = fixture(cx);
    let rows = "selected history row á 🌙";
    for _ in 0..10 {
        emit(
            cx,
            &transport,
            0,
            Event::Output(format!("{rows}\r\n").repeat(100).into_bytes()),
        );
    }
    emit(cx, &transport, 0, Event::Output(b"last line".to_vec()));
    let expected = format!("{}last line", format!("{rows}\n").repeat(1_000));

    cx.update_window(handle, |_, window, cx| {
        assert!(!window.is_action_available(&FindNextSelection, cx));
        assert!(!window.is_action_available(&ClearSelection, cx));
        window.dispatch_action(Box::new(native_input::SelectAll), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.is_action_available(&native_input::Copy, cx));
        assert!(window.is_action_available(&FindNextSelection, cx));
        assert!(window.is_action_available(&ClearSelection, cx));
        window.dispatch_action(Box::new(native_input::Copy), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some(expected.as_str())
        );
    });
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(Box::new(ClearSelection), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(!window.is_action_available(&FindNextSelection, cx));
        assert!(!window.is_action_available(&ClearSelection, cx));
    })
    .unwrap();
}
