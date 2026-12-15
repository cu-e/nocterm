//! Exercise the actual right-button dispatch and the rendered popup.
use super::*;
use gpui_kit::{ClipboardItem, MouseButton, MouseDownEvent, MouseUpEvent};

#[gpui_kit::test]
fn menu_traverses_responses_not_questions_and_restores_tail_following(cx: &mut TestAppContext) {
    let f = fixture(cx);
    transcript(&f, cx);
    let choose = |index: usize, label: &str, cx: &mut TestAppContext| {
        cx.update_window(f.handle, |_, window, cx| {
            window.render_frame(cx);
            window.right_click("agent-transcript-area", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(f.handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.within("popup-menu").find(index).label(), Some(label));
            window.within("popup-menu").click(index, cx);
        })
        .unwrap();
        settle(&f, cx);
    };
    assert_eq!(top(&f, cx).item_ix, 8);
    choose(2, "Previous response", cx);
    assert_eq!(top(&f, cx).item_ix, 7);
    choose(2, "Previous response", cx);
    assert_eq!(top(&f, cx).item_ix, 3);
    choose(3, "Top of chat", cx);
    assert_eq!(top(&f, cx).item_ix, 0);
    choose(4, "Jump to latest", cx);
    assert_eq!(top(&f, cx).item_ix, 8);
}

#[gpui_kit::test]
fn menu_copies_the_clicked_response_and_rejects_replaced_content(cx: &mut TestAppContext) {
    let f = fixture(cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        restore_entries(
            &f,
            thread,
            vec![
                Entry::Agent("First response".into()),
                Entry::Agent("Second response".into()),
            ],
            cx,
        );
    });
    settle(&f, cx);
    for replace in [false, true] {
        cx.update_window(f.handle, |_, window, cx| {
            window.render_frame(cx);
            window.right_click(("agent-entry", 0usize), cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(f.handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.within("popup-menu").find(0usize).label(),
                Some("Copy response")
            );
            assert_eq!(
                window.within("popup-menu").find(2usize).label(),
                Some("Previous response")
            );
            assert!(window.within("popup-menu").try_find(4usize).is_none());
            if replace {
                cx.write_to_clipboard(ClipboardItem::new_string("Unchanged".into()));
                thread.update(cx, |thread, cx| {
                    restore_entries(&f, thread, vec![Entry::Agent("Replacement".into())], cx);
                });
            }
            window.within("popup-menu").click(0usize, cx);
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some(if replace {
                    "Unchanged"
                } else {
                    "First response"
                })
            );
        })
        .unwrap();
        settle(&f, cx);
    }
}

#[gpui_kit::test]
fn link_preview_fits_beside_pointer_and_menu_copies_the_unabridged_url(cx: &mut TestAppContext) {
    let f = fixture(cx);
    new_chat(&f, cx);
    let url = format!("https://example.org/{}?n=123", "long-path/".repeat(75));
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        restore_entries(
            &f,
            thread,
            vec![Entry::Agent(format!("[Documentation]({url}) plain text"))],
            cx,
        );
    });
    settle(&f, cx);
    let position = cx
        .update_window(f.handle, |_, window, cx| {
            window.render_frame(cx);
            let row = window.find(("agent-entry", 0usize)).bounds();
            let position = row.origin + point(px(24.), px(16.));
            window.simulate_mouse_move(position, cx);
            position
        })
        .unwrap();
    settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        let preview = window.find("agent-link-preview");
        assert!(
            preview
                .label()
                .unwrap()
                .starts_with("https://example.org/long-path/")
        );
        assert!(preview.bounds().size.width <= px(480.));
        assert!(preview.bounds().size.width > px(48.));
        assert!(!preview.bounds().contains(&position));
        window.simulate_mouse_move(position + point(px(160.), px(0.)), cx);
        window.render_frame(cx);
        assert!(window.try_find("agent-link-preview").is_none());
        // A press on a link need not be preceded by a hover on that link.
        right_click_at(window, position, cx);
    })
    .unwrap();
    settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        assert!(window.try_find("agent-link-preview").is_none());
        assert_eq!(
            window.within("popup-menu").find(0usize).label(),
            Some("Copy response")
        );
        assert_eq!(
            window.within("popup-menu").find(1usize).label(),
            Some("Copy link")
        );
        assert_eq!(
            window.within("popup-menu").find(3usize).label(),
            Some("Previous response")
        );
        window.within("popup-menu").click(1usize, cx);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some(url.as_str())
        );
    })
    .unwrap();
}

fn right_click_at(window: &mut Window, position: gpui_kit::Point<gpui_kit::Pixels>, cx: &mut App) {
    window.dispatch_event(
        MouseDownEvent {
            button: MouseButton::Right,
            position,
            click_count: 1,
            ..Default::default()
        }
        .to_platform_input(),
        cx,
    );
    window.dispatch_event(
        MouseUpEvent {
            button: MouseButton::Right,
            position,
            click_count: 1,
            ..Default::default()
        }
        .to_platform_input(),
        cx,
    );
}
