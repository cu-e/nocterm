use super::*;

fn watch(
    cx: &mut TestAppContext,
    view: &Entity<TerminalView>,
) -> (Rc<Cell<usize>>, Rc<Cell<usize>>, Vec<Subscription>) {
    let notifications = Rc::new(Cell::new(0));
    let outputs = Rc::new(Cell::new(0));
    let subscriptions = cx.update(|cx| {
        let notifications = notifications.clone();
        let outputs = outputs.clone();
        let terminal = view.read(cx).terminal.clone();
        vec![
            cx.observe(view, move |_, _| notifications.set(notifications.get() + 1)),
            cx.subscribe(&terminal, move |_, event, _| {
                if *event == TerminalEvent::Output {
                    outputs.set(outputs.get() + 1);
                }
            }),
        ]
    });
    (notifications, outputs, subscriptions)
}

#[gpui_kit::test]
fn device_status_queries_reply_without_invalidating_the_visible_grid(cx: &mut TestAppContext) {
    let (handle, view, transport) = fixture(cx);
    let driver = scripted_driver(&transport, 0);
    emit(cx, &transport, 0, Event::Output(b"visible".to_vec()));
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    drain(&driver);
    let element = cx.update(|cx| element(&view, cx));
    let (notifications, outputs, _subscriptions) = watch(cx, &view);

    for _ in 0..32 {
        emit(cx, &transport, 0, Event::Output(b"\x1b[6".to_vec()));
        emit(cx, &transport, 0, Event::Output(b"n".to_vec()));
        assert_eq!(drain(&driver), [b"\x1b[1;8R".to_vec()]);
        cx.update(|cx| assert!(!element.refresh_frame(cx)));
    }
    assert_eq!(outputs.get(), 0);
    assert_eq!(notifications.get(), 0);

    emit(cx, &transport, 0, Event::Output(b"\x1b[H\x1b[6n".to_vec()));
    assert_eq!(drain(&driver), [b"\x1b[1;1R".to_vec()]);
    assert_eq!(outputs.get(), 1);
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    view.read_with(cx, |view, _| {
        assert_eq!(view.painted_frame().cursor.unwrap().col, 0);
        assert_eq!(view.painted_frame().row_text(0), "visible");
    });
}

#[gpui_kit::test]
fn cursor_motion_below_scrollback_replies_without_redrawing(cx: &mut TestAppContext) {
    let (handle, view, transport) = fixture(cx);
    let driver = scripted_driver(&transport, 0);
    emit(cx, &transport, 0, Event::Output(b"history\r\n".repeat(160)));
    cx.update_window(handle, |_, window, cx| {
        let terminal = view.read(cx).terminal().clone();
        terminal.update(cx, |terminal, cx| terminal.scroll(Scroll::Top, cx));
        window.render_frame(cx);
        let frame = view.read(cx).painted_frame();
        assert!(frame.display_offset > usize::from(frame.size.rows));
        assert!(frame.cursor.is_none());
    })
    .unwrap();
    drain(&driver);
    let (notifications, outputs, _subscriptions) = watch(cx, &view);

    for (command, reply) in [
        (b"\x1b[1;2H\x1b[6n", b"\x1b[1;2R"),
        (b"\x1b[1;4H\x1b[6n", b"\x1b[1;4R"),
    ] {
        emit(cx, &transport, 0, Event::Output(command.to_vec()));
        assert_eq!(drain(&driver), [reply.to_vec()]);
    }
    assert_eq!(outputs.get(), 0);
    assert_eq!(notifications.get(), 0);

    cx.update_window(handle, |_, window, cx| {
        let terminal = view.read(cx).terminal().clone();
        terminal.update(cx, |terminal, cx| terminal.scroll(Scroll::Bottom, cx));
        window.render_frame(cx);
        assert_eq!(view.read(cx).painted_frame().cursor.unwrap().col, 3);
    })
    .unwrap();
}

#[gpui_kit::test]
fn device_reply_refusal_publishes_the_input_notice_without_a_grid_change(cx: &mut TestAppContext) {
    let (handle, view, transport) = fixture(cx);
    let driver = scripted_driver(&transport, 0);
    drain(&driver);
    let (_, outputs, _subscriptions) = watch(cx, &view);
    view.read_with(cx, |view, cx| {
        assert!(view.terminal.read(cx).send(vec![b'x'; 4 * 1024 * 1024]));
    });

    emit(cx, &transport, 0, Event::Output(b"\x1b[6n".to_vec()));
    assert_eq!(outputs.get(), 0);
    cx.update_window(handle, |_, window, cx| {
        let terminal = view.read(cx).terminal.read(cx);
        assert!(terminal.text_error().unwrap().contains("queue is full"));
        assert_eq!(nocterm_ui::notice::count(window, cx), 1);
    })
    .unwrap();
    assert_eq!(drain(&driver)[0].len(), 4 * 1024 * 1024);

    emit(cx, &transport, 0, Event::Output(b"\x1b[6n".to_vec()));
    assert_eq!(drain(&driver), [b"\x1b[1;1R".to_vec()]);
    assert_eq!(outputs.get(), 0);
    view.read_with(cx, |view, cx| {
        assert!(view.terminal.read(cx).text_error().is_none());
    });
}

#[gpui_kit::test]
fn ordinary_typing_waits_for_delayed_echo_without_redrawing(cx: &mut TestAppContext) {
    let (handle, view, transport) = fixture(cx);
    let driver = transport.drivers.lock().unwrap()[0].clone();
    drain(&driver);
    let (notifications, outputs, _subscriptions) = watch(cx, &view);
    cx.update_window(handle, |_, window, cx| {
        window.input("abc", cx);
        window.press("backspace", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(drain(&driver).concat(), b"abc\x7f");
    assert_eq!(outputs.get(), 0);
    assert_eq!(notifications.get(), 0);
    view.read_with(cx, |v, _| assert_eq!(v.painted_frame().row_text(0), ""));
    emit(
        cx,
        &transport,
        0,
        Event::Output("ab界e\u{301}".as_bytes().to_vec()),
    );
    assert_eq!(outputs.get(), 1);
    assert!(notifications.get() > 0);
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    view.read_with(cx, |v, cx| {
        let frame = v.painted_frame();
        assert_eq!(frame.row_text(0), "ab界e");
        assert_eq!(frame.combining, [(4, "\u{301}".to_owned())]);
        assert!(!element(&view, cx).refresh_frame(cx));
    });
}

#[gpui_kit::test]
fn unrelated_settings_leave_the_terminal_screen_and_active_find_unchanged(cx: &mut TestAppContext) {
    let (_, view, transport) = fixture(cx);
    emit(
        cx,
        &transport,
        0,
        Event::Output(b"needle\r\nneedle".to_vec()),
    );
    let terminal = view.read_with(cx, |view, _| view.terminal.clone());
    terminal.update(cx, |terminal, cx| {
        terminal.begin_find("needle".into(), SearchDirection::Next, None, cx);
    });
    complete(cx, &view);
    let settings = terminal.read_with(cx, |terminal, _| terminal.installed().settings().clone());
    let (notifications, outputs, _subscriptions) = watch(cx, &view);

    cx.update(|cx| {
        settings
            .update::<nocterm_session::LocalShellSettings>(cx, |settings| {
                settings.program = Some("settings-test-shell".into());
            })
            .now_or_never()
            .unwrap()
            .unwrap();
    });
    cx.run_until_parked();
    assert_eq!(outputs.get(), 0, "unrelated edits must not publish output");
    assert_eq!(
        notifications.get(),
        0,
        "unrelated edits must not redraw the terminal view"
    );
    terminal.read_with(cx, |terminal, _| {
        assert_eq!(terminal.find().result().count, 2);
        assert!(!terminal.find().searching());
    });

    cx.update(|cx| {
        settings
            .update::<nocterm_ui::TerminalSettings>(cx, |settings| {
                settings.cursor_shape = nocterm_ui::CursorShape::Bar;
            })
            .now_or_never()
            .unwrap()
            .unwrap();
    });
    cx.run_until_parked();
    assert!(
        outputs.get() > 0,
        "emulator option changes still publish output"
    );
    assert!(
        notifications.get() > 0,
        "emulator option changes still redraw the view"
    );
}

#[gpui_kit::test]
fn typing_clears_selection_and_returns_scrollback_before_echo(cx: &mut TestAppContext) {
    let (handle, view, transport) = fixture(cx);
    emit(
        cx,
        &transport,
        0,
        Event::Output("line\r\n".repeat(100).into_bytes()),
    );
    cx.update(|cx| {
        view.update(cx, |v, cx| {
            v.terminal.update(cx, |t, cx| {
                t.scroll(Scroll::Top, cx);
                t.begin_selection(
                    SelectionKind::Cells,
                    CellPoint { row: 0, col: 0 },
                    nocterm_vt::Side::Left,
                    cx,
                );
                t.extend_selection(CellPoint { row: 0, col: 2 }, nocterm_vt::Side::Right, 0, cx);
            });
        });
    });
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        let e = v.terminal.read(cx).emulator();
        assert!(e.display_offset() > 0);
        assert_eq!(e.selection_text().as_deref(), Some("lin"));
    });
    let (_, outputs, _subscriptions) = watch(cx, &view);
    cx.update_window(handle, |_, window, cx| window.input("x", cx))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(outputs.get(), 1);
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    view.read_with(cx, |v, cx| {
        let e = v.terminal.read(cx).emulator();
        assert_eq!(e.display_offset(), 0);
        assert!(e.selection_text().is_none());
        assert_eq!(v.painted_frame().display_offset, 0);
        assert!(!v.painted_frame().cells.iter().any(|cell| cell.selected));
    });
    cx.update_window(handle, |_, window, cx| window.input("y", cx))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(outputs.get(), 1);
}

fn advance(cx: &mut TestAppContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    cx.run_until_parked();
}

fn element(view: &Entity<TerminalView>, cx: &App) -> TerminalElement {
    let v = view.read(cx);
    v.paint_element(view.clone(), v.terminal_style(cx), false)
}

#[gpui_kit::test]
fn snapshot_cache_tracks_same_turn_selection_scroll_search_resize_and_palette(
    cx: &mut TestAppContext,
) {
    let (handle, view, transport) = fixture(cx);
    emit(
        cx,
        &transport,
        0,
        Event::Output("needle\r\n".repeat(100).into_bytes()),
    );
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    let element = cx.update(|cx| element(&view, cx));
    cx.update(|cx| {
        assert!(!element.refresh_frame(cx));
        view.update(cx, |v, cx| v.wake_cursor(cx));
        assert!(
            !element.refresh_frame(cx),
            "cursor reset copied emulator snapshot"
        );
        view.update(cx, |v, cx| {
            v.terminal.update(cx, |t, cx| {
                t.scroll(Scroll::Top, cx);
                t.begin_selection(
                    SelectionKind::Cells,
                    CellPoint { row: 0, col: 0 },
                    nocterm_vt::Side::Left,
                    cx,
                );
                t.extend_selection(CellPoint { row: 0, col: 5 }, nocterm_vt::Side::Right, 0, cx);
            });
        });
        assert!(
            element.refresh_frame(cx),
            "queued event left selection snapshot stale"
        );
        assert!(element.frame().display_offset > 0);
        assert_eq!(
            element.frame().cells.iter().filter(|c| c.selected).count(),
            6
        );
        view.update(cx, |v, cx| v.type_text("x", cx));
        assert!(element.refresh_frame(cx));
        assert_eq!(element.frame().display_offset, 0);
        assert!(!element.frame().cells.iter().any(|c| c.selected));
        view.update(cx, |v, cx| {
            v.terminal.update(cx, |t, cx| {
                t.resize(nocterm_vt::TermSize::new(40, 10, 7, 14), cx)
            });
        });
        assert!(element.refresh_frame(cx));
        assert_eq!(
            element.frame().size,
            nocterm_vt::TermSize::new(40, 10, 7, 14)
        );
        view.update(cx, |v, cx| {
            let mut style = v.terminal_style(cx);
            style.foreground.r ^= 0xff;
            v.sync_palette(&style, cx);
        });
        assert!(element.refresh_frame(cx));
        assert!(!element.refresh_frame(cx));
        view.update(cx, |v, cx| {
            v.terminal.update(cx, |t, cx| {
                t.begin_find("needle".into(), SearchDirection::Next, None, cx)
            });
        });
    });
    complete(cx, &view);
    cx.update(|cx| {
        element.refresh_frame(cx);
        assert!(element.frame().cells.iter().any(|c| c.search_hit));
        view.update(cx, |v, cx| v.terminal.update(cx, |t, cx| t.clear_find(cx)));
        assert!(element.refresh_frame(cx));
        assert!(!element.frame().cells.iter().any(|c| c.search_hit));
    });
}

#[gpui_kit::test]
fn each_key_restarts_cursor_interval_without_notifying_while_lit(cx: &mut TestAppContext) {
    let (handle, view, _) = fixture(cx);
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    advance(cx, 530);
    assert!(!view.read_with(cx, |v, _| v.cursor_visible()));
    let (notifications, _, _subscriptions) = watch(cx, &view);
    cx.update_window(handle, |_, window, cx| window.input("a", cx))
        .unwrap();
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.cursor_visible()));
    assert_eq!(notifications.get(), 1);
    advance(cx, 300);
    cx.update_window(handle, |_, window, cx| window.input("b", cx))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 1);
    advance(cx, 230);
    assert!(view.read_with(cx, |v, _| v.cursor_visible()));
    advance(cx, 299);
    assert!(view.read_with(cx, |v, _| v.cursor_visible()));
    advance(cx, 1);
    assert!(!view.read_with(cx, |v, _| v.cursor_visible()));
    assert_eq!(notifications.get(), 2);
}

#[gpui_kit::test]
fn unfocused_and_nonblinking_terminals_stop_cursor_redraws_and_focus_resumes_blinking(
    cx: &mut TestAppContext,
) {
    let (handle, view, transport) = fixture(cx);
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    let (notifications, _, _subscriptions) = watch(cx, &view);
    cx.update_window(handle, |_, window, cx| window.blur(cx))
        .unwrap();
    cx.run_until_parked();
    let blurred = notifications.get();
    advance(cx, 2_120);
    assert_eq!(notifications.get(), blurred);
    cx.update_window(handle, |_, window, cx| {
        window.focus(&view.read(cx).focus_handle(cx), cx);
        window.render_frame(cx);
    })
    .unwrap();
    advance(cx, 530);
    assert!(!view.read_with(cx, |view, _| view.cursor_visible()));
    emit(cx, &transport, 0, Event::Output(b"\x1b[2 q".to_vec()));
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    let steady = notifications.get();
    advance(cx, 2_120);
    assert_eq!(notifications.get(), steady);
}

#[gpui_kit::test]
fn composition_commit_and_cancel_redraw_only_when_overlay_changes(cx: &mut TestAppContext) {
    let (handle, view, transport) = fixture(cx);
    let driver = transport.drivers.lock().unwrap()[0].clone();
    drain(&driver);
    let (notifications, _, _subscriptions) = watch(cx, &view);
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "界", None, window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 1);
    assert!(drain(&driver).is_empty());
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "界", None, window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 1);
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |v, cx| v.replace_text_in_range(None, "界", window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 2);
    assert_eq!(drain(&driver), ["界".as_bytes().to_vec()]);
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |v, cx| v.unmark_text(window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 2);
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, "cancel", None, window, cx);
        });
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 3);
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |v, cx| v.unmark_text(window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(notifications.get(), 4);
    assert!(drain(&driver).is_empty());
}

#[gpui_kit::test]
#[expect(clippy::too_many_lines, reason = "predates the limit")]
fn scrolling_notifies_and_revises_only_when_display_changes(cx: &mut TestAppContext) {
    let (_, view, transport) = fixture(cx);
    let terminal = view.read_with(cx, |v, _| v.terminal.clone());
    let (notifications, outputs, _subscriptions) = watch(cx, &view);
    let step = |cx: &mut TestAppContext, scroll: Scroll, changed: bool| {
        let revision = terminal.read_with(cx, |t, _| t.display_revision());
        let before = outputs.get();
        let before_notifications = notifications.get();
        cx.update(|cx| {
            terminal.update(cx, |t, cx| t.scroll(scroll, cx));
            assert_eq!(
                terminal.read(cx).display_revision(),
                revision + u64::from(changed)
            );
        });
        cx.run_until_parked();
        assert_eq!(outputs.get(), before + usize::from(changed));
        if !changed {
            assert_eq!(notifications.get(), before_notifications);
        }
    };
    for scroll in [
        Scroll::Top,
        Scroll::Bottom,
        Scroll::PageUp,
        Scroll::PageDown,
        Scroll::Lines(0),
        Scroll::Lines(1),
        Scroll::Lines(-1),
    ] {
        step(cx, scroll, false);
    }
    emit(
        cx,
        &transport,
        0,
        Event::Output("line\r\n".repeat(100).into_bytes()),
    );
    let history = terminal.read_with(cx, |t, _| {
        let mut frame = Frame::default();
        t.emulator().snapshot(&mut frame);
        frame.history_size
    });
    assert!(history > 0);
    while terminal.read_with(cx, |t, _| t.emulator().display_offset()) < history {
        step(cx, Scroll::PageUp, true);
    }
    cx.update(|cx| {
        terminal.update(cx, |t, cx| {
            t.begin_selection(
                SelectionKind::Cells,
                CellPoint { row: 0, col: 0 },
                nocterm_vt::Side::Left,
                cx,
            );
            t.extend_selection(CellPoint { row: 0, col: 2 }, nocterm_vt::Side::Right, 0, cx);
        });
    });
    cx.run_until_parked();
    for scroll in [
        Scroll::Top,
        Scroll::PageUp,
        Scroll::Lines(1),
        Scroll::Lines(0),
    ] {
        step(cx, scroll, false);
        assert_eq!(
            terminal
                .read_with(cx, |t, _| t.emulator().selection_text())
                .as_deref(),
            Some("lin")
        );
    }
    while terminal.read_with(cx, |t, _| t.emulator().display_offset()) > 0 {
        step(cx, Scroll::PageDown, true);
    }
    for scroll in [
        Scroll::Bottom,
        Scroll::PageDown,
        Scroll::Lines(-1),
        Scroll::Lines(0),
    ] {
        step(cx, scroll, false);
    }
    step(cx, Scroll::Top, true);
    step(cx, Scroll::Top, false);
    step(cx, Scroll::Bottom, true);
    step(cx, Scroll::Bottom, false);
}
