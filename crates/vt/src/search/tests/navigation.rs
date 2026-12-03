use super::*;

#[test]
fn large_searches_retain_a_bounded_span_and_exact_endpoints() {
    let cap = MAX_NAVIGATION_MATCHES as u64;
    let count = cap * 2 + 100;
    for regex in [false, true] {
        let mut e = Emulator::new(
            TermSize::new(80, 3, 0, 0),
            EmulatorOptions {
                scrollback_lines: count as usize,
                ..Default::default()
            },
        );
        e.advance(&b"target\r\n".repeat(count as usize));
        let options = SearchOptions {
            regex,
            ..Default::default()
        };
        let mut scan = e
            .search_with_options("target", options, SearchDirection::Stay, None)
            .unwrap();
        assert!(scan.take_navigation().is_none());
        let result = finish_scan(&e, &mut scan).unwrap();
        let initial = scan.take_navigation().unwrap();
        assert!(scan.take_navigation().is_none());
        assert_eq!(result.ordinal, 1);
        assert_eq!(result.count, count);
        assert_eq!(initial.get(1), result.active);
        assert!(initial.get(cap).is_some());
        assert!(initial.get(cap + 1).is_none());

        let wanted = cap + 1;
        let mut scan = SearchScan::navigate(
            &e,
            "target",
            options,
            SearchDirection::Next,
            initial.get(cap).map(|m| m.start),
            wanted,
        )
        .unwrap();
        let result = finish_scan(&e, &mut scan).unwrap();
        let span = scan.take_navigation().unwrap();
        assert_eq!((result.ordinal, result.count), (wanted, count));
        assert_eq!(span.get(wanted), result.active);
        assert_eq!(span.get(cap), initial.get(cap));
        assert_eq!(span.get(1), initial.get(1));
        assert_eq!(span.get(count), initial.get(count));
        assert_eq!(
            span.get(wanted + 1).unwrap().start.line,
            result.active.unwrap().start.line + 1
        );
        assert!(span.get(wanted - cap / 2 - 1).is_none());
        assert!(span.get(wanted + cap / 2).is_none());
        assert!(span.get(0).is_none());
        assert!(span.get(count + 1).is_none());
    }
}

#[test]
fn restarting_navigation_uses_the_anchor_and_rejects_the_old_batch() {
    let mut e = Emulator::new(TermSize::new(80, 3, 0, 0), EmulatorOptions::default());
    e.advance(b"target target target");
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let anchor = finish(&e, "target", SearchDirection::Stay, None)
        .active
        .map(|m| m.start);
    let mut scan =
        SearchScan::navigate(&e, "target", options, SearchDirection::Next, anchor, 2).unwrap();
    let SearchProgress::Work(old) = scan.step(&e, 4096) else {
        panic!("expected original work");
    };
    let completed = old.run();
    e.advance(b"\r......");
    scan.restart(&e, anchor);
    let SearchProgress::Work(current) = scan.step(&e, 4096) else {
        panic!("expected restarted work");
    };
    assert_eq!(scan.accept_work(&e, completed), SearchProgress::Invalidated);
    assert_eq!(
        scan.accept_work(&e, current.run()),
        SearchProgress::Searching
    );
    let result = finish_scan(&e, &mut scan).unwrap();
    assert_eq!((result.ordinal, result.count), (1, 2));
    assert_eq!(result.active.unwrap().start.column, 7);
}

#[test]
fn literal_fallback_and_overlapping_prefixes_keep_the_exact_columns() {
    let mut emulator = Emulator::new(TermSize::new(80, 4, 0, 0), EmulatorOptions::default());
    emulator.advance(b"aaaa x aabaabaabaab aaabaab aabaab aabaaab\r\n");
    for (whole_word, columns) in [(false, &[7, 10, 13, 21, 28][..]), (true, &[28][..])] {
        let options = SearchOptions {
            whole_word,
            ..Default::default()
        };
        let mut scan = emulator
            .search_with_options("aabaab", options, SearchDirection::Next, None)
            .unwrap();
        let result = loop {
            match scan.step(&emulator, 1) {
                SearchProgress::Complete(result) => break result,
                SearchProgress::Searching => continue,
                other => panic!("unexpected literal search progress: {other:?}"),
            }
        };
        assert_eq!(result.count as usize, columns.len());
        for (index, &column) in columns.iter().enumerate() {
            let found = scan.navigation_match(&emulator, index as u64 + 1).unwrap();
            assert_eq!((found.start.line, found.start.column), (0, column));
            assert_eq!((found.end.line, found.end.column), (0, column + 5));
        }
    }
}
