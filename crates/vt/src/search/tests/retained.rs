use super::*;
use std::hint::black_box;
use std::io::Write as _;
use std::time::Instant;

fn scripted_history(rows: usize, capacity: usize) -> Emulator {
    let mut emulator = Emulator::new(
        TermSize::new(80, 24, 0, 0),
        EmulatorOptions {
            scrollback_lines: capacity,
            ..Default::default()
        },
    );
    emulator.advance(b"prefix needle suffix\r\n".repeat(rows).as_slice());
    emulator
}

#[test]
fn live_refresh_keeps_the_selected_ordinal_and_updates_exact_coordinates() {
    for regex in [false, true] {
        let mut emulator = scripted_history(500, 1_000);
        let pattern = if regex { "n[e]+dle" } else { "needle" };
        let options = SearchOptions {
            regex,
            whole_word: true,
            ..Default::default()
        };
        let mut scan = emulator
            .search_with_options(pattern, options, SearchDirection::Next, None)
            .unwrap();
        finish_scan(&emulator, &mut scan).unwrap();
        let historical = scan.navigation_match(&emulator, 13).unwrap();
        let anchor = emulator.search_anchor(historical.start);
        for rows in 1..=12 {
            emulator.advance(b"prefix needle suffix\r\n".repeat(rows).as_slice());
            assert!(scan.navigation_match(&emulator, 13).is_none());
            assert!(scan.refresh_retained(&emulator, emulator.resolve_search_anchor(anchor)));
            let result = finish_scan(&emulator, &mut scan).unwrap();
            let reference = finish_options(
                &emulator,
                pattern,
                options,
                SearchDirection::Stay,
                emulator.resolve_search_anchor(anchor),
            )
            .unwrap();
            assert_eq!(result, reference);
            assert_eq!(result.ordinal, 13);
            assert_eq!(scan.navigation_match(&emulator, 13), result.active);
        }
    }
}

#[test]
fn invalidated_regex_worker_leaves_the_same_completed_history_usable() {
    let mut emulator = scripted_history(550, 1_000);
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let mut scan = emulator
        .search_with_options("needl[e]", options, SearchDirection::Next, None)
        .unwrap();
    finish_scan(&emulator, &mut scan).unwrap();
    emulator.advance(b"needle\r\n");
    assert!(scan.refresh_retained(&emulator, None));
    let SearchProgress::Work(work) = scan.step(&emulator, 4_096) else {
        panic!("the changed tail has regex work");
    };
    emulator.advance(b"needle\r\n");
    assert_eq!(
        scan.accept_work(&emulator, work.run()),
        SearchProgress::Invalidated
    );
    assert!(scan.navigation_match(&emulator, 1).is_none());
    assert!(scan.refresh_retained(&emulator, None));
    let result = finish_scan(&emulator, &mut scan).unwrap();
    assert_eq!((result.ordinal, result.count), (1, 552));
}

#[test]
fn live_refresh_rejects_cleared_reflowed_replaced_and_alternate_history() {
    for changed in [b"\x1b[3J".as_slice(), b"\x1bc", b"\x1b[?1049h"] {
        let mut emulator = scripted_history(250, 230);
        let mut scan = emulator
            .search("needle", SearchDirection::Next, None)
            .unwrap();
        finish_scan(&emulator, &mut scan).unwrap();
        emulator.advance(changed);
        assert!(!scan.refresh_retained(&emulator, None), "{changed:?}");
        scan.restart(&emulator, None);
        assert_eq!(
            finish_scan(&emulator, &mut scan).unwrap(),
            finish(&emulator, "needle", SearchDirection::Next, None)
        );
    }
    let mut emulator = scripted_history(250, 1_000);
    let mut scan = emulator
        .search("needle", SearchDirection::Next, None)
        .unwrap();
    finish_scan(&emulator, &mut scan).unwrap();
    emulator.resize(TermSize::new(36, 24, 0, 0));
    assert!(!scan.refresh_retained(&emulator, None));
    emulator.reset();
    emulator.advance(b"needle\r\n".repeat(255).as_slice());
    assert!(!scan.refresh_retained(&emulator, None));
}

#[test]
fn live_refresh_preserves_multiline_matches_across_the_history_boundary() {
    let mut emulator = Emulator::new(TermSize::new(20, 4, 0, 0), EmulatorOptions::default());
    emulator.advance(b"needle\r\nsecond\r\nneedle\r\nsecond\r\nlast\r\npadding\r\nend");
    let mut scan = emulator
        .search("needle\nsecond", SearchDirection::Next, None)
        .unwrap();
    let initial = finish_scan(&emulator, &mut scan).unwrap();
    assert_eq!(initial.count, 2);
    assert!(initial.active.unwrap().start.line < 0);
    emulator.advance(b" updated");
    assert!(!scan.refresh_retained(&emulator, None));
    scan.restart(&emulator, None);
    assert_eq!(finish_scan(&emulator, &mut scan).unwrap(), initial);
}

#[test]
#[ignore = "release fixture for completed history followed by live appends"]
fn measure_completed_history_refresh() {
    for regex in [false, true] {
        let options = SearchOptions {
            regex,
            ..Default::default()
        };
        let pattern = if regex { "n[e]+dle" } else { "needle" };
        for reused in [false, true, true, false] {
            let mut emulator = scripted_history(9_000, 12_000);
            let mut scan = emulator
                .search_with_options(pattern, options, SearchDirection::Stay, None)
                .unwrap();
            let initial = finish_scan(&emulator, &mut scan).unwrap();
            let anchor = emulator.search_anchor(initial.active.unwrap().start);
            let mut elapsed = std::time::Duration::ZERO;
            for expected in 9_001..=9_060 {
                emulator.advance(black_box(b"prefix needle suffix\r\n"));
                let start = Instant::now();
                if reused {
                    assert!(
                        scan.refresh_retained(&emulator, emulator.resolve_search_anchor(anchor))
                    );
                } else {
                    scan.restart(&emulator, emulator.resolve_search_anchor(anchor));
                }
                let found = finish_scan(&emulator, &mut scan).unwrap();
                elapsed += start.elapsed();
                assert_eq!((found.count, found.ordinal), (expected, 1));
                assert_eq!(
                    found.active.unwrap().start,
                    emulator.resolve_search_anchor(anchor).unwrap()
                );
            }
            writeln!(
                std::io::stdout().lock(),
                "regex={regex} reused={reused} total_ms={:.3}",
                elapsed.as_secs_f64() * 1_000.
            )
            .unwrap();
        }
    }
}

#[test]
fn completed_search_without_history_keeps_current_navigation() {
    let mut emulator = scripted_history(4, 1000);
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let mut scan = emulator
        .search_with_options("needl[e]", options, SearchDirection::Next, None)
        .unwrap();
    let exact = finish_scan(&emulator, &mut scan).unwrap();
    assert_eq!(exact.count, 4);
    let completed = scan.into_completed().unwrap();
    assert_eq!(completed.navigation_match(&emulator, 1), exact.active);
    emulator.advance(b"needle\r\n");
    assert!(!completed.is_complete_for(&emulator));
    assert!(completed.navigation_match(&emulator, 1).is_none());
    assert!(completed.into_refresh(&emulator, None).is_none());
}

#[test]
fn full_history_refresh_preserves_the_surviving_match_and_rebases_its_ordinal() {
    for regex in [false, true] {
        let mut emulator = scripted_history(700, 500);
        let options = SearchOptions {
            regex,
            ..Default::default()
        };
        let mut scan = emulator
            .search_with_options("needle", options, SearchDirection::Next, None)
            .unwrap();
        let initial = finish_scan(&emulator, &mut scan).unwrap();
        let active = scan.navigation_match(&emulator, 7).unwrap();
        let anchor = emulator.search_anchor(active.start);
        for (index, output) in [b"only noise\r\n".as_slice(), b"needle\r\n", b"noise\r\n"]
            .into_iter()
            .enumerate()
        {
            emulator.advance(output);
            let anchor = emulator.resolve_search_anchor(anchor);
            assert!(scan.refresh_retained(&emulator, anchor));
            let found = finish_scan(&emulator, &mut scan).unwrap();
            let fresh = finish_options(&emulator, "needle", options, SearchDirection::Stay, anchor)
                .unwrap();
            assert_eq!(found, fresh);
            assert_eq!(found.ordinal, 6 - index as u64);
            assert_eq!(found.count, initial.count - if index < 2 { 1 } else { 2 });
            assert_eq!(
                scan.navigation_match(&emulator, found.ordinal),
                found.active
            );
        }
        emulator.advance(b"noise\r\n".repeat(10).as_slice());
        assert!(emulator.resolve_search_anchor(anchor).is_none());
        assert!(scan.refresh_retained(&emulator, None));
        let found = finish_scan(&emulator, &mut scan).unwrap();
        assert_eq!(
            found,
            finish_options(&emulator, "needle", options, SearchDirection::Stay, None).unwrap()
        );
        assert_eq!(found.ordinal, 1);
    }
}

#[test]
fn dense_history_reuses_exact_matches_after_a_large_eviction() {
    let mut emulator = Emulator::new(
        TermSize::new(80, 5, 0, 0),
        EmulatorOptions {
            scrollback_lines: 150,
            ..Default::default()
        },
    );
    let row = format!("{}\r\n", "a".repeat(73));
    emulator.advance(row.repeat(154).as_bytes());
    let mut scan = emulator
        .search("aaaaa", SearchDirection::Next, None)
        .unwrap();
    let initial = finish_scan(&emulator, &mut scan).unwrap();
    assert_eq!(initial.count, 154 * 69);

    // Sixty rows at 69 matches each exhaust the former 4,096-match span.
    emulator.advance(&b"noise\r\n".repeat(60));
    assert!(scan.refresh_retained(&emulator, None));
    let found = finish_scan(&emulator, &mut scan).unwrap();
    let reference = finish(&emulator, "aaaaa", SearchDirection::Next, None);
    assert_eq!(found, reference);
    assert_eq!((found.ordinal, found.count), (1, 94 * 69));
    assert_eq!(scan.navigation_match(&emulator, 1), reference.active);
    let next = finish(
        &emulator,
        "aaaaa",
        SearchDirection::Next,
        reference.active.map(|found| found.start),
    );
    assert_eq!(scan.navigation_match(&emulator, 2), next.active);
}

#[test]
fn refresh_does_not_invent_coordinates_in_a_truncated_navigation_span() {
    let cap = MAX_NAVIGATION_MATCHES;
    let mut emulator = scripted_history(cap + 1_000, cap + 500);
    let mut scan = emulator
        .search("needle", SearchDirection::Next, None)
        .unwrap();
    let initial = finish_scan(&emulator, &mut scan).unwrap();
    assert!(scan.navigation_match(&emulator, cap as u64).is_some());
    emulator.advance(b"noise\r\n".repeat(5).as_slice());
    assert!(scan.refresh_retained(&emulator, None));
    let found = finish_scan(&emulator, &mut scan).unwrap();
    assert_eq!(found.count, initial.count - 5);
    assert!(scan.navigation_match(&emulator, cap as u64 - 5).is_some());
    assert!(scan.navigation_match(&emulator, cap as u64 - 4).is_none());
    assert!(scan.navigation_match(&emulator, found.count).is_some());
}

#[test]
fn refresh_rejects_an_eviction_cut_inside_an_old_soft_wrap() {
    let mut emulator = Emulator::new(
        TermSize::new(8, 5, 0, 0),
        EmulatorOptions {
            scrollback_lines: 20,
            ..Default::default()
        },
    );
    emulator.advance(b"abcdefghneedle\r\n".repeat(30).as_slice());
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let mut scan = emulator
        .search_with_options("^needle", options, SearchDirection::Stay, None)
        .unwrap();
    let initial = finish_scan(&emulator, &mut scan).unwrap();
    assert!(scan.refresh_retained(&emulator, None));
    assert_eq!(finish_scan(&emulator, &mut scan).unwrap(), initial);
    emulator.advance(b"noise\r\n");
    let fresh = finish_options(&emulator, "^needle", options, SearchDirection::Stay, None).unwrap();
    assert_ne!(fresh.count, initial.count);
    assert!(!scan.refresh_retained(&emulator, None));
    scan.restart(&emulator, None);
    assert_eq!(finish_scan(&emulator, &mut scan).unwrap(), fresh);
}

#[test]
fn live_eviction_can_rewind_a_regex_batch_against_the_same_selected_anchor() {
    let mut emulator = scripted_history(650, 500);
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    let mut scan = emulator
        .search_with_options("needl[e]", options, SearchDirection::Next, None)
        .unwrap();
    finish_scan(&emulator, &mut scan).unwrap();
    let anchor = emulator.search_anchor(scan.navigation_match(&emulator, 7).unwrap().start);
    emulator.advance(b"noise\r\n");
    assert!(scan.refresh_retained(&emulator, emulator.resolve_search_anchor(anchor)));
    let SearchProgress::Work(work) = scan.step(&emulator, 4_096) else {
        panic!("the refreshed tail must have regex work");
    };
    emulator.advance(b"needle\r\n");
    assert_eq!(
        scan.accept_work(&emulator, work.run()),
        SearchProgress::Invalidated
    );
    let position = emulator.resolve_search_anchor(anchor);
    assert!(scan.refresh_retained(&emulator, position));
    let result = finish_scan(&emulator, &mut scan).unwrap();
    assert_eq!(
        result,
        finish_options(
            &emulator,
            "needl[e]",
            options,
            SearchDirection::Stay,
            position
        )
        .unwrap()
    );
    assert_eq!(result.ordinal, 5);
}

#[test]
fn eviction_rejects_literal_queries_that_consume_hard_line_breaks() {
    let mut emulator = scripted_history(80, 60);
    emulator.advance(b"noise\r\n".repeat(30).as_slice());
    let mut scan = emulator
        .search("needle suffix\nprefix", SearchDirection::Stay, None)
        .unwrap();
    let initial = finish_scan(&emulator, &mut scan).unwrap();
    assert!(initial.count > 0);
    assert!(scan.refresh_retained(&emulator, None));
    assert_eq!(finish_scan(&emulator, &mut scan).unwrap(), initial);
    emulator.advance(b"another line\r\n");
    assert!(!scan.refresh_retained(&emulator, None));
}

#[test]
fn refresh_falls_back_after_the_old_boundary_window_is_exhausted() {
    let mut emulator = scripted_history(4_000, 3_000);
    let mut scan = emulator
        .search("needle", SearchDirection::Stay, None)
        .unwrap();
    let first = finish_scan(&emulator, &mut scan).unwrap();
    emulator.advance(&b"noise\r\n".repeat(1_024));
    assert!(scan.refresh_retained(&emulator, None));
    assert_eq!(
        finish_scan(&emulator, &mut scan).unwrap().count,
        first.count - 1_024
    );
    emulator.advance(b"noise\r\n");
    assert!(!scan.refresh_retained(&emulator, None));
    scan.restart(&emulator, None);
    assert_eq!(
        finish_scan(&emulator, &mut scan).unwrap().count,
        first.count - 1_025
    );
}

#[test]
fn refresh_counts_new_history_and_rechecks_edits_in_the_visible_rows() {
    for regex in [false, true] {
        let mut emulator = scripted_history(700, 500);
        let options = SearchOptions {
            regex,
            ..Default::default()
        };
        let query = if regex { "needl[e]" } else { "needle" };
        let mut scan = emulator
            .search_with_options(query, options, SearchDirection::Stay, None)
            .unwrap();
        let initial = finish_scan(&emulator, &mut scan).unwrap();
        let anchor = emulator.search_anchor(scan.navigation_match(&emulator, 20).unwrap().start);
        for (index, output) in [
            b"no match\r\n".as_slice(),
            b"\x1b[1;1H\x1b[2Kneedle\x1b[24;1H",
            b"needle\r\nnoise\r\n",
            b"\x1b[2;1H\x1b[2Knone\x1b[24;1H",
        ]
        .into_iter()
        .enumerate()
        {
            emulator.advance(output);
            let position = emulator.resolve_search_anchor(anchor);
            assert!(scan.refresh_retained(&emulator, position));
            let found = finish_scan(&emulator, &mut scan).unwrap();
            assert_eq!(
                found,
                finish_options(&emulator, query, options, SearchDirection::Stay, position).unwrap()
            );
            assert_eq!(found.count, initial.count - [1, 1, 2, 3][index]);
        }
    }
}

#[test]
fn sustained_regex_refresh_bounds_worker_batches_after_the_tail_enters_history() {
    let mut emulator = Emulator::new(
        TermSize::new(120, 25, 0, 0),
        EmulatorOptions {
            scrollback_lines: 500,
            ..Default::default()
        },
    );
    let row = b"2026-12-01T04:20:03 INFO connected pid=1000 prefix needle suffix for audit log\r\n";
    emulator.advance(&row.repeat(524));
    let mut scan = emulator
        .search_with_options(
            "needl[e]",
            SearchOptions {
                regex: true,
                ..Default::default()
            },
            SearchDirection::Stay,
            None,
        )
        .unwrap();
    let initial = finish_scan(&emulator, &mut scan).unwrap();
    for _ in 0..160 {
        emulator.advance(row);
        assert!(scan.refresh_retained(&emulator, None));
        assert_eq!(finish_scan(&emulator, &mut scan).unwrap(), initial);
    }
    emulator.advance(row);
    assert!(scan.refresh_retained(&emulator, None));
    let mut batches = 0;
    loop {
        match scan.step(&emulator, 4_096) {
            SearchProgress::Work(work) => {
                batches += 1;
                scan.accept_work(&emulator, work.run());
            }
            SearchProgress::Searching => continue,
            SearchProgress::Complete(result) => {
                assert_eq!(result, initial);
                break;
            }
            progress => panic!("unexpected search progress: {progress:?}"),
        }
    }
    assert!(
        batches <= 2,
        "mutable viewport required {batches} regex batches"
    );
}
