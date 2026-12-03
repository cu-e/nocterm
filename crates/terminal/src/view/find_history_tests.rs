use super::*;

#[gpui_kit::test]
fn find_from_retained_selection_keeps_the_query_overflow_error(cx: &mut TestAppContext) {
    let (handle, view, transport) = fixture(cx);
    let row = "界é ordinary history";
    emit(
        cx,
        &transport,
        0,
        Event::Output(format!("{row}\r\n").repeat(1_000).into_bytes()),
    );
    let max = nocterm_vt::MAX_SEARCH_QUERY;
    let expected: String = format!("{row}\n")
        .repeat(1_000)
        .chars()
        .take(max + 1)
        .collect();
    cx.update_window(handle, |_, window, cx| {
        window.dispatch_action(Box::new(native_input::SelectAll), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.dispatch_action(Box::new(nocterm_workspace::FindNextSelection), cx);
    })
    .unwrap();
    complete(cx, &view);
    view.read_with(cx, |view, cx| {
        let find = view.terminal.read(cx).find();
        assert_eq!(find.query(), expected);
        let error = nocterm_vt::SearchError::QueryTooLong { max }.to_string();
        assert_eq!(find.error(), Some(error.as_str()));
    });
}

#[gpui_kit::test]
fn find_preserves_a_historical_match_after_scrolling_output(cx: &mut TestAppContext) {
    let (handle, view, transport) = fixture(cx);
    let mut output = b"needle first\r\n".to_vec();
    output.extend(b"padding\r\n".repeat(10));
    output.extend(b"needle second\r\n");
    output.extend(b"padding\r\n".repeat(120));
    emit(cx, &transport, 0, Event::Output(output));
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |v, cx| {
            v.open_find(Some("needle".into()), false, window, cx)
        });
    })
    .unwrap();
    complete(cx, &view);
    let current = |cx: &mut TestAppContext| {
        view.read_with(cx, |view, cx| *view.terminal.read(cx).find().result())
    };
    let before = current(cx);
    assert_eq!((before.ordinal, before.count), (1, 2));
    assert!(before.active.unwrap().start.line < 0);

    emit(cx, &transport, 0, Event::Output(b"padding\r\n".repeat(5)));
    complete(cx, &view);
    let after = current(cx);
    assert_eq!((after.ordinal, after.count), (1, 2));
    assert_eq!(
        after.active.unwrap().start.line,
        before.active.unwrap().start.line - 5
    );
    view.read_with(cx, |view, cx| {
        let mut frame = Frame::default();
        view.terminal.read(cx).emulator().snapshot(&mut frame);
        assert!(
            (0..frame.size.rows).any(|row| {
                frame.row_text(row) == "needle first" && frame.row(row)[0].search_hit
            })
        );
    });
}

#[gpui_kit::test]
fn large_find_navigates_nearby_matches_immediately_and_wraps(cx: &mut TestAppContext) {
    let (handle, view, transport) = fixture(cx);
    let count = nocterm_vt::MAX_NAVIGATION_MATCHES + 12;
    emit(
        cx,
        &transport,
        0,
        Event::Output(b"needle\r\n".repeat(count)),
    );
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |v, cx| {
            v.open_find(Some("needle".into()), false, window, cx)
        });
    })
    .unwrap();
    complete(cx, &view);
    let terminal = view.read_with(cx, |view, _| view.terminal.clone());
    for (previous, ordinal) in [(false, 2), (true, 1), (true, count), (false, 1)] {
        terminal.update(cx, |terminal, cx| {
            terminal.find_next(previous, cx);
            let find = terminal.find();
            assert!(
                !find.searching(),
                "a retained match should be shown immediately"
            );
            assert_eq!(find.result().ordinal, ordinal as u64);
            assert_eq!(find.result().count, count as u64);
        });
    }
}

#[gpui_kit::test]
fn large_find_refills_a_missing_range_and_keeps_a_direction_reversal_local(
    cx: &mut TestAppContext,
) {
    let (_, view, transport) = fixture(cx);
    let count = nocterm_vt::MAX_NAVIGATION_MATCHES as u64 + 12;
    emit(
        cx,
        &transport,
        0,
        Event::Output(b"needle\r\n".repeat(count as usize)),
    );
    let terminal = view.read_with(cx, |view, _| view.terminal.clone());
    terminal.update(cx, |terminal, cx| {
        terminal.begin_find(
            "needle".into(),
            nocterm_vt::SearchDirection::Previous,
            None,
            cx,
        )
    });
    complete(cx, &view);
    terminal.update(cx, |terminal, cx| {
        assert_eq!(terminal.find().result().ordinal, count);
        terminal.find_next(true, cx);
    });
    complete(cx, &view);
    terminal.update(cx, |terminal, cx| {
        assert_eq!(terminal.find().result().ordinal, count - 1);
        terminal.find_next(true, cx);
        assert!(!terminal.find().searching());
        assert_eq!(terminal.find().result().ordinal, count - 2);
        terminal.find_next(false, cx);
        assert!(!terminal.find().searching());
        assert_eq!(terminal.find().result().ordinal, count - 1);
        assert_eq!(terminal.find().result().count, count);
    });
}

#[gpui_kit::test]
fn live_find_keeps_the_last_count_until_the_new_grid_is_searched(cx: &mut TestAppContext) {
    let (_, view, transport) = fixture(cx);
    emit(cx, &transport, 0, Event::Output(b"needle\r\n".repeat(120)));
    let terminal = view.read_with(cx, |view, _| view.terminal.clone());
    terminal.update(cx, |terminal, cx| {
        terminal.begin_find("needle".into(), nocterm_vt::SearchDirection::Next, None, cx);
    });
    complete(cx, &view);

    emit(cx, &transport, 0, Event::Output(b"needle\r\n".repeat(5)));
    terminal.read_with(cx, |terminal, _| {
        let find = terminal.find();
        assert!(find.searching());
        assert!(find.confirmed());
        assert_eq!((find.result().ordinal, find.result().count), (1, 120));
        assert!(find.result().active.is_none());
    });
    complete(cx, &view);
    terminal.update(cx, |terminal, cx| {
        assert_eq!(terminal.find().result().count, 125);
        terminal.begin_find(
            "different".into(),
            nocterm_vt::SearchDirection::Next,
            None,
            cx,
        );
        assert!(!terminal.find().confirmed());
        assert_eq!(terminal.find().result().count, 0);
    });
}
