use super::*;
use crate::{EmulatorOptions, TermSize};
fn finish(
    e: &Emulator,
    query: &str,
    direction: SearchDirection,
    anchor: Option<SearchPoint>,
) -> SearchResult {
    let mut scan = e.search(query, direction, anchor).unwrap();
    loop {
        if let SearchProgress::Complete(result) = scan.step(e, 7) {
            return result;
        }
    }
}
fn finish_options(
    e: &Emulator,
    query: &str,
    options: SearchOptions,
    direction: SearchDirection,
    anchor: Option<SearchPoint>,
) -> Result<SearchResult, SearchError> {
    let mut scan = e.search_with_options(query, options, direction, anchor)?;
    finish_scan(e, &mut scan)
}

fn finish_scan(e: &Emulator, scan: &mut SearchScan) -> Result<SearchResult, SearchError> {
    loop {
        match scan.step(e, 4096) {
            SearchProgress::Complete(result) => return Ok(result),
            SearchProgress::Failed(error) => return Err(error),
            SearchProgress::Work(work) => {
                scan.accept_work(e, work.run());
            }
            SearchProgress::Invalidated => panic!("unchanged grid was invalidated"),
            SearchProgress::Searching => {}
        }
    }
}

#[test]
fn history_anchor_tracks_grid_rotation_and_expires_when_history_is_lost() {
    let size = TermSize::new(40, 4, 0, 0);
    let options = EmulatorOptions {
        scrollback_lines: 6,
        ..Default::default()
    };
    let mut e = Emulator::new(size, options);
    e.advance(b"find this\r\n\r\n\r\n\r\n");
    let point = finish(&e, "this", SearchDirection::Next, None)
        .active
        .unwrap()
        .start;
    assert_eq!((point.line, point.column), (-1, 5));
    let anchor = e.search_anchor(point);
    e.scroll(crate::Scroll::Top);

    // A top-origin scroll region moves history, even with fixed rows below it.
    e.advance(b"\x1b[1;3r\x1b[2S");
    let moved = e.resolve_search_anchor(anchor).unwrap();
    assert_eq!((moved.line, moved.column), (-3, 5));
    let found = finish(&e, "this", SearchDirection::Stay, Some(moved));
    assert_eq!(found.active.unwrap().start, moved);

    e.advance(b"\x1b[?1049h");
    assert_eq!(e.resolve_search_anchor(anchor), None);
    e.advance(b"\x1b[?1049l");
    assert_eq!(e.resolve_search_anchor(anchor), Some(moved));

    e.advance(b"\x1b[3S");
    assert_eq!(e.resolve_search_anchor(anchor).unwrap().line, -6);
    e.advance(b"\x1b[1S");
    assert_eq!(e.resolve_search_anchor(anchor), None);
    e.advance(b"another\r\n\r\n\r\n\r\n");
    let recent = finish(&e, "another", SearchDirection::Next, None)
        .active
        .unwrap()
        .start;
    assert!(recent.line < 0);
    let saved_recent = e.search_anchor(recent);
    e.advance(b"\x1b[3J\x1b[2S");
    assert_eq!(e.resolve_search_anchor(saved_recent), None);
}

#[test]
fn history_anchor_survives_pixel_resize_but_not_reflow_or_reset() {
    let size = TermSize::new(40, 4, 0, 0);
    let mut e = Emulator::new(size, EmulatorOptions::default());
    let output = b"needle\r\n\r\n\r\n\r\n";
    e.advance(output);
    let point = finish(&e, "needle", SearchDirection::Next, None)
        .active
        .unwrap()
        .start;
    let anchor = e.search_anchor(point);
    e.resize(TermSize::new(40, 4, 9, 18));
    assert_eq!(e.resolve_search_anchor(anchor), Some(point));
    e.resize(TermSize::new(38, 4, 9, 18));
    assert_eq!(e.resolve_search_anchor(anchor), None);

    let anchor = e.search_anchor(
        finish(&e, "needle", SearchDirection::Next, None)
            .active
            .unwrap()
            .start,
    );
    e.reset();
    e.advance(output);
    assert_eq!(e.resolve_search_anchor(anchor), None);
}

#[test]
fn restarted_search_discards_old_matches_and_keeps_the_query_and_direction() {
    let mut e = Emulator::new(TermSize::new(20, 2, 0, 0), EmulatorOptions::default());
    e.advance(b"Needle needle");
    for regex in [false, true] {
        let options = SearchOptions {
            regex,
            case_sensitive: false,
            whole_word: true,
        };
        let mut scan = e
            .search_with_options("Needle", options, SearchDirection::Previous, None)
            .unwrap();
        let result = finish_scan(&e, &mut scan).unwrap();
        assert_eq!(result.count, 2);

        e.advance(b"\x1b[2K\r needleX NEEDLE needle");
        assert_eq!(scan.step(&e, 4096), SearchProgress::Invalidated);
        let anchor = Some(result.active.unwrap().start);
        scan.restart(&e, anchor);
        let expected =
            finish_options(&e, "Needle", options, SearchDirection::Previous, anchor).unwrap();
        assert_eq!(finish_scan(&e, &mut scan).unwrap(), expected);
        e.advance(b"\x1b[2K\rNeedle needle");
    }
}

#[test]
fn a_full_ascii_row_scans_with_one_step_per_scalar() {
    let mut e = Emulator::new(TermSize::new(8, 1, 0, 0), EmulatorOptions::default());
    e.advance(b"abcdefgh");
    let mut scan = e.search("h", SearchDirection::Next, None).unwrap();
    // Eight printed scalars, one hard line ending and one end-of-grid check.
    let SearchProgress::Complete(result) = scan.step(&e, 10) else {
        panic!("a complete row should fit the budget");
    };
    assert_eq!(result.count, 1);
    assert_eq!(result.active.unwrap().start.column, 7);
}

#[test]
fn a_short_line_in_a_wide_grid_finishes_without_inspecting_the_unused_tail() {
    let mut e = Emulator::new(TermSize::new(480, 1, 0, 0), EmulatorOptions::default());
    e.advance(b"\x1b[10Ghit");
    let mut scan = e.search("hit", SearchDirection::Next, None).unwrap();
    let SearchProgress::Complete(result) = scan.step(&e, 14) else {
        panic!("twelve cells, a line break and the end of the grid should fit");
    };
    assert_eq!(result.count, 1);
    let found = result.active.unwrap();
    assert_eq!((found.start.column, found.end.column), (9, 11));
}

#[test]
fn empty_logical_lines_require_no_regex_worker() {
    let mut e = Emulator::new(TermSize::new(120, 8, 0, 0), EmulatorOptions::default());
    e.advance(&b"\r\n".repeat(100));
    let mut scan = e
        .search_with_options(
            "^$",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
            SearchDirection::Next,
            None,
        )
        .unwrap();
    assert_eq!(
        scan.step(&e, 20_000),
        SearchProgress::Complete(SearchResult::default())
    );
    assert!(finish(&e, "\n\n", SearchDirection::Next, None).count > 0);
}

#[test]
fn whole_word_treats_marks_digits_and_connectors_as_unicode_word_characters() {
    let mut e = Emulator::new(TermSize::new(80, 3, 0, 0), EmulatorOptions::default());
    e.advance("cat cat_ cat2 cat\u{301} caté cat-cat CAT".as_bytes());
    for regex in [false, true] {
        let options = SearchOptions {
            regex,
            case_sensitive: false,
            whole_word: true,
        };
        let result = finish_options(&e, "cat", options, SearchDirection::Next, None).unwrap();
        assert_eq!(result.count, 4, "regex={regex}");
        assert_eq!(result.active.unwrap().start.column, 0);
    }
}

#[test]
fn regex_anchors_join_soft_wraps_and_map_utf8_combining_bytes_to_cells() {
    let mut e = Emulator::new(TermSize::new(6, 3, 0, 0), EmulatorOptions::default());
    e.advance("ab界e\u{301}fg\r\nlast".as_bytes());
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let result =
        finish_options(&e, "^ab界e\u{301}fg$", options, SearchDirection::Next, None).unwrap();
    assert_eq!(result.count, 1);
    let found = result.active.unwrap();
    assert_eq!(found.start.column, 0);
    assert_eq!(found.end.column, 0);
    assert_ne!(found.start.line, found.end.line);
    assert_eq!(
        finish_options(&e, "fg\\nlast", options, SearchDirection::Next, None)
            .unwrap()
            .count,
        0
    );
    assert_eq!(
        finish_options(&e, "界e\u{301}", options, SearchDirection::Next, None)
            .unwrap()
            .active
            .unwrap()
            .end
            .column,
        4
    );
}

#[test]
fn regex_navigation_wraps_and_never_selects_empty_matches() {
    let mut e = Emulator::new(TermSize::new(80, 3, 0, 0), EmulatorOptions::default());
    e.advance(b"id1 id22 id333");
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let first = finish_options(&e, r"id\d+", options, SearchDirection::Next, None).unwrap();
    assert_eq!(first.count, 3);
    let last = finish_options(
        &e,
        r"id\d+",
        options,
        SearchDirection::Previous,
        first.active.map(|found| found.start),
    )
    .unwrap();
    assert_eq!(last.ordinal, 3);
    assert_eq!(
        finish_options(
            &e,
            r"id\d+",
            options,
            SearchDirection::Next,
            last.active.map(|found| found.start)
        )
        .unwrap()
        .ordinal,
        1
    );
    assert_eq!(
        finish_options(&e, "^|$", options, SearchDirection::Next, None)
            .unwrap()
            .count,
        0
    );
    assert!(
        e.search_with_options("[", options, SearchDirection::Next, None)
            .is_err()
    );
    assert!(
        e.search_with_options("a{1000000}", options, SearchDirection::Next, None)
            .is_err()
    );
}

#[test]
fn regex_limit_is_explicit_and_greedy_long_line_is_one_bounded_match() {
    let mut e = Emulator::new(
        TermSize::new(100, 3, 0, 0),
        EmulatorOptions {
            scrollback_lines: 2000,
            ..Default::default()
        },
    );
    e.advance("a".repeat(MAX_REGEX_LINE_BYTES).as_bytes());
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let result = finish_options(&e, "a*", options, SearchDirection::Next, None).unwrap();
    assert_eq!(result.count, 1);
    e.advance(b"a");
    assert_eq!(
        finish_options(&e, "a*", options, SearchDirection::Next, None).unwrap_err(),
        SearchError::LogicalLineTooLong {
            max: MAX_REGEX_LINE_BYTES
        }
    );
    assert_eq!(
        finish(&e, "aa", SearchDirection::Next, None).count,
        MAX_REGEX_LINE_BYTES as u64
    );
}

#[test]
fn regex_batches_many_short_rows_and_counts_every_match() {
    let mut e = Emulator::new(
        TermSize::new(12, 3, 0, 0),
        EmulatorOptions {
            scrollback_lines: 6000,
            ..Default::default()
        },
    );
    e.advance("id1\r\n".repeat(5000).as_bytes());
    let mut scan = e
        .search_with_options(
            r"id\d+",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
            SearchDirection::Next,
            None,
        )
        .unwrap();
    let mut jobs = 0;
    let result = loop {
        match scan.step(&e, 4096) {
            SearchProgress::Work(work) => {
                jobs += 1;
                assert!(work.lines.len() > 1);
                assert!(
                    work.lines
                        .iter()
                        .map(|line| line.text().len())
                        .sum::<usize>()
                        <= MAX_REGEX_BATCH_BYTES
                );
                scan.accept_work(&e, work.run());
            }
            SearchProgress::Complete(result) => break result,
            SearchProgress::Searching => {}
            progress => panic!("unexpected {progress:?}"),
        }
    };
    assert_eq!(result.count, 5000);
    assert!(jobs < 100, "short rows were scheduled individually: {jobs}");
}

#[test]
fn abandoned_or_invalidated_regex_work_cannot_publish_results() {
    let mut e = Emulator::new(TermSize::new(80, 3, 0, 0), EmulatorOptions::default());
    e.advance(b"target");
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let mut scan = e
        .search_with_options("target", options, SearchDirection::Next, None)
        .unwrap();
    let SearchProgress::Work(work) = scan.step(&e, 4096) else {
        panic!("expected work")
    };
    drop(scan);
    assert_eq!(work.run().unwrap_err(), SearchError::Cancelled);
    let mut scan = e
        .search_with_options("target", options, SearchDirection::Next, None)
        .unwrap();
    let SearchProgress::Work(work) = scan.step(&e, 4096) else {
        panic!("expected work")
    };
    let result = work.run();
    e.advance(b"changed");
    assert_eq!(scan.accept_work(&e, result), SearchProgress::Invalidated);
}

#[test]
fn unicode_wide_combining_soft_wrap_and_hard_newline() {
    let mut e = Emulator::new(TermSize::new(6, 3, 0, 0), EmulatorOptions::default());
    e.advance("ab界e\u{301}fg\r\nlast".as_bytes());
    let result = finish(&e, "界e\u{301}fg", SearchDirection::Next, None);
    assert_eq!(result.count, 1);
    assert_ne!(
        result.active.unwrap().start.line,
        result.active.unwrap().end.line
    );
    assert_eq!(finish(&e, "fg\nlast", SearchDirection::Next, None).count, 1);
    assert_eq!(finish(&e, "fglast", SearchDirection::Next, None).count, 0);
}
#[test]
fn overlaps_next_previous_wrap_and_no_match_limit() {
    let mut e = Emulator::new(TermSize::new(80, 5, 0, 0), EmulatorOptions::default());
    e.advance(format!("{}\r\n", "a".repeat(5_000)).as_bytes());
    let first = finish(&e, "aa", SearchDirection::Next, None);
    assert_eq!(first.count, 4_999);
    let second = finish(
        &e,
        "aa",
        SearchDirection::Next,
        first.active.map(|m| m.start),
    );
    assert_eq!(second.ordinal, 2);
    let last = finish(
        &e,
        "aa",
        SearchDirection::Previous,
        first.active.map(|m| m.start),
    );
    assert_eq!(last.ordinal, 4_999);
    let wrapped = finish(
        &e,
        "aa",
        SearchDirection::Next,
        last.active.map(|m| m.start),
    );
    assert_eq!(wrapped.active, first.active);
}
#[test]
fn bounded_steps_invalidation_empty_and_query_limit() {
    let mut e = Emulator::new(TermSize::default(), EmulatorOptions::default());
    e.advance(b"one\r\ntwo");
    assert!(e.search("", SearchDirection::Next, None).is_err());
    assert!(
        e.search(
            &"a".repeat(MAX_SEARCH_QUERY + 1),
            SearchDirection::Next,
            None
        )
        .is_err()
    );
    let mut scan = e.search("two", SearchDirection::Next, None).unwrap();
    assert_eq!(scan.step(&e, 1), SearchProgress::Searching);
    e.advance(b"changed");
    assert_eq!(scan.step(&e, 1), SearchProgress::Invalidated);
}

#[test]
fn cursor_queries_preserve_search_work_and_highlights() {
    let mut e = Emulator::new(TermSize::new(40, 4, 0, 0), EmulatorOptions::default());
    e.advance(b"target\r\nsecond target");
    let mut literal = e.search("target", SearchDirection::Next, None).unwrap();
    assert_eq!(literal.step(&e, 2), SearchProgress::Searching);
    let mut regex = e
        .search_with_options(
            "target",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
            SearchDirection::Next,
            None,
        )
        .unwrap();
    let SearchProgress::Work(work) = regex.step(&e, 4096) else {
        panic!("expected work");
    };

    assert!(e.advance(b"\x1b[6").is_empty());
    assert_eq!(
        e.advance(b"n"),
        [crate::Effect::Reply(b"\x1b[2;14R".to_vec())]
    );
    e.advance(b"\x1b[H\x1b[?25l\x1b]2;renamed\x07");
    assert_ne!(
        regex.accept_work(&e, work.run()),
        SearchProgress::Invalidated
    );
    let SearchProgress::Complete(regex) = regex.step(&e, 4096) else {
        panic!("expected complete regex search");
    };
    let SearchProgress::Complete(literal) = literal.step(&e, 4096) else {
        panic!("expected complete literal search");
    };
    assert_eq!(literal, regex);
    assert_eq!(literal.count, 2);

    e.show_search_match(literal.active.unwrap());
    e.advance(b"\x1b[6n");
    let mut frame = crate::Frame::default();
    e.snapshot(&mut frame);
    assert_eq!(frame.cells.iter().filter(|cell| cell.search_hit).count(), 6);
}

#[test]
fn search_invalidates_on_committed_grid_mutations() {
    for operation in [
        "\u{301}",
        "\x1b[2J",
        "\x1b[3J",
        "\x1b[S",
        "\x1b[T",
        "\x1b[?1049h",
        "\x1bc",
    ] {
        let mut e = Emulator::new(TermSize::new(20, 2, 0, 0), EmulatorOptions::default());
        e.advance(b"target\r\nsecond\r\nthird");
        let mut scan = e.search("target", SearchDirection::Next, None).unwrap();
        e.advance(operation.as_bytes());
        assert_eq!(
            scan.step(&e, 1),
            SearchProgress::Invalidated,
            "{operation:?}",
        );
    }
}

#[test]
fn synchronized_search_keeps_scanning_until_buffered_text_is_applied() {
    let mut e = Emulator::new(TermSize::new(40, 4, 0, 0), EmulatorOptions::default());
    e.advance(b"target");
    for end in [Some(b"\x1b[?2026l".as_slice()), None] {
        let mut scan = e.search("target", SearchDirection::Next, None).unwrap();
        e.advance(b"\x1b[?2026h target");
        assert_eq!(scan.step(&e, 1), SearchProgress::Searching);
        if let Some(bytes) = end {
            e.advance(bytes);
        } else {
            e.finish_sync();
        }
        assert_eq!(scan.step(&e, 1), SearchProgress::Invalidated);
    }
    assert_eq!(finish(&e, "target", SearchDirection::Next, None).count, 3);
}

#[test]
fn search_highlight_never_changes_selection_and_history_eviction_invalidates() {
    use crate::{CellPoint, Frame, SelectionKind, Side};
    let mut e = Emulator::new(TermSize::new(12, 2, 0, 0), EmulatorOptions::default());
    e.advance(b"pick needle\r\nnext\r\nlast");
    let result = finish(&e, "needle", SearchDirection::Next, None);
    assert!(
        result.active.unwrap().start.line < 0,
        "retained history is searched"
    );
    e.show_search_match(result.active.unwrap());
    e.start_selection(
        SelectionKind::Cells,
        CellPoint { row: 0, col: 0 },
        Side::Left,
    );
    e.update_selection(CellPoint { row: 0, col: 3 }, Side::Right);
    assert_eq!(e.selection_text().as_deref(), Some("pick"));
    let mut frame = Frame::default();
    e.snapshot(&mut frame);
    assert_eq!(frame.cells.iter().filter(|c| c.selected).count(), 4);
    assert_eq!(frame.cells.iter().filter(|c| c.search_hit).count(), 6);
    e.clear_selection();
    e.snapshot(&mut frame);
    assert!(!frame.cells.iter().any(|c| c.selected));
    assert!(frame.cells.iter().any(|c| c.search_hit));
    let mut scan = e.search("needle", SearchDirection::Next, None).unwrap();
    e.set_options(EmulatorOptions {
        scrollback_lines: 0,
        ..Default::default()
    });
    assert_eq!(scan.step(&e, 1), SearchProgress::Invalidated);
    assert_eq!(finish(&e, "needle", SearchDirection::Next, None).count, 0);
}

#[test]
fn a_scrolled_frame_keeps_wide_matches_and_combining_cells_in_row_order() {
    use crate::{CellPoint, Frame, SelectionKind, Side};
    let mut e = Emulator::new(TermSize::new(12, 2, 0, 0), EmulatorOptions::default());
    e.advance("zero\r\n\x1b[1mAe\u{301}界\x1b[0m\r\nlast".as_bytes());
    let found = finish(&e, "界", SearchDirection::Next, None)
        .active
        .unwrap();
    e.show_search_match(found);
    assert!(e.scroll(crate::Scroll::Top));
    let first = CellPoint { row: 1, col: 0 };
    e.start_selection(SelectionKind::Cells, first, Side::Left);
    e.update_selection(first, Side::Right);

    let mut frame = Frame::default();
    e.snapshot(&mut frame);
    assert_eq!(frame.cells.len(), 24);
    assert_eq!(frame.row_text(0), "zero");
    assert_eq!(frame.row_text(1), "Ae界");
    assert_eq!(frame.combining, [(13, "\u{301}".into())]);
    assert!(frame.row(1)[0].style.bold && frame.row(1)[0].selected);
    assert!(frame.row(1)[2].wide && frame.row(1)[3].spacer);
    assert_eq!(
        frame
            .cells
            .iter()
            .enumerate()
            .filter_map(|(index, cell)| cell.search_hit.then_some(index))
            .collect::<Vec<_>>(),
        [14, 15],
    );

    e.advance(b" changed");
    e.snapshot(&mut frame);
    assert_eq!(frame.cells.len(), 24);
    assert!(!frame.cells.iter().any(|cell| cell.search_hit));
}

#[test]
fn resize_reflow_and_alternate_screen_do_not_keep_stale_matches() {
    use crate::Frame;
    let mut e = Emulator::new(TermSize::new(8, 4, 0, 0), EmulatorOptions::default());
    e.advance(b"literal[.*]needle");
    let result = finish(&e, "[.*]needle", SearchDirection::Next, None);
    assert_eq!(result.count, 1);
    e.show_search_match(result.active.unwrap());
    let mut scan = e.search("needle", SearchDirection::Next, None).unwrap();
    e.resize(TermSize::new(16, 4, 0, 0));
    assert_eq!(scan.step(&e, 1), SearchProgress::Invalidated);
    assert_eq!(
        finish(&e, "[.*]needle", SearchDirection::Next, None).count,
        1
    );
    let mut frame = Frame::default();
    e.snapshot(&mut frame);
    assert!(!frame.cells.iter().any(|c| c.search_hit));
    e.advance(b"\x1b[?1049halternate");
    assert_eq!(finish(&e, "needle", SearchDirection::Next, None).count, 0);
    e.advance(b"\x1b[?1049l");
    assert_eq!(finish(&e, "needle", SearchDirection::Next, None).count, 1);
}

#[test]
fn many_combining_scalars_use_bounded_steps_and_distinct_overlap_anchors() {
    let mut e = Emulator::new(TermSize::new(100, 2, 0, 0), EmulatorOptions::default());
    // Keep thousands of scalars under tiny budgets and exercise the cell's mark cap.
    let cluster = format!("a{}", "\u{301}".repeat(70));
    e.advance(cluster.repeat(100).as_bytes());
    let mut scan = e
        .search("\u{301}\u{301}", SearchDirection::Next, None)
        .unwrap();
    for _ in 0..100 {
        assert_eq!(scan.step(&e, 1), SearchProgress::Searching);
    }
    let first = finish(&e, "\u{301}\u{301}", SearchDirection::Next, None);
    assert_eq!(first.count, 100 * 63);
    let second = finish(
        &e,
        "\u{301}\u{301}",
        SearchDirection::Next,
        first.active.map(|m| m.start),
    );
    assert_eq!(second.ordinal, 2);
    assert_eq!(
        first.active.unwrap().start.column,
        second.active.unwrap().start.column
    );
    assert_ne!(first.active.unwrap().start, second.active.unwrap().start);
}

#[test]
fn query_failures_preserve_unicode_limits_and_native_regex_sources() {
    let e = Emulator::new(TermSize::default(), EmulatorOptions::default());
    assert_eq!(
        e.search("", SearchDirection::Next, None).err().unwrap(),
        SearchError::EmptyQuery
    );
    assert!(
        e.search(&"界".repeat(MAX_SEARCH_QUERY), SearchDirection::Next, None)
            .is_ok()
    );
    assert_eq!(
        e.search(
            &"界".repeat(MAX_SEARCH_QUERY + 1),
            SearchDirection::Next,
            None
        )
        .err()
        .unwrap(),
        SearchError::QueryTooLong {
            max: MAX_SEARCH_QUERY
        }
    );
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let syntax = e
        .search_with_options("[", options, SearchDirection::Next, None)
        .err()
        .unwrap();
    assert!(matches!(
        &syntax,
        SearchError::InvalidRegex(regex::Error::Syntax(_))
    ));
    assert!(
        std::error::Error::source(&syntax)
            .unwrap()
            .is::<regex::Error>()
    );
    assert!(
        syntax
            .to_string()
            .starts_with("Invalid or oversized regular expression: ")
    );
    let compiled = e
        .search_with_options("a{1000000}", options, SearchDirection::Next, None)
        .err()
        .unwrap();
    assert!(matches!(
        &compiled,
        SearchError::InvalidRegex(regex::Error::CompiledTooBig(_))
    ));
    assert!(
        std::error::Error::source(&compiled)
            .unwrap()
            .is::<regex::Error>()
    );
}

#[test]
fn failed_worker_is_sticky_without_fallback_and_stale_failures_are_discarded() {
    let mut e = Emulator::new(TermSize::new(80, 3, 0, 0), EmulatorOptions::default());
    e.advance(b"target");
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let mut scan = e
        .search_with_options("target", options, SearchDirection::Next, None)
        .unwrap();
    let SearchProgress::Work(work) = scan.step(&e, 4096) else {
        panic!("expected regex batch")
    };
    drop(work);
    assert_eq!(
        scan.accept_work(&e, Err(SearchError::WorkBudgetExceeded)),
        SearchProgress::Failed(SearchError::WorkBudgetExceeded)
    );
    assert_eq!(
        scan.step(&e, 4096),
        SearchProgress::Failed(SearchError::WorkBudgetExceeded)
    );
    assert!(scan.provisional().is_none());
    e.advance(b" changed");
    assert_eq!(
        scan.accept_work(&e, Err(SearchError::WorkBudgetExceeded)),
        SearchProgress::Invalidated
    );
    assert_eq!(scan.step(&e, 4096), SearchProgress::Invalidated);
    let current = finish_options(&e, "target", options, SearchDirection::Next, None).unwrap();
    assert_eq!(current.count, 1);
}

mod performance;

mod navigation;

mod regex_coordinates;

mod retained;

mod case_folding;
