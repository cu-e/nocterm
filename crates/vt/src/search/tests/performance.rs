use super::*;
use std::{
    io::Write as _,
    time::{Duration, Instant},
};

#[test]
#[ignore = "release performance fixture for terminal frame projection"]
fn search_highlight_frame_profile() {
    use crate::Frame;
    for (cols, rows, density) in [(122, 35, 17), (240, 55, 17), (240, 55, 236), (480, 90, 17)] {
        let mut e = Emulator::new(TermSize::new(cols, rows, 8, 16), EmulatorOptions::default());
        for row in 0..rows - 1 {
            let mut text = String::new();
            if row == 4 || density > 17 || row % 8 == 4 {
                text.push_str(&"x".repeat(density));
                text.push(if row == 4 { '界' } else { 'x' });
            }
            text.push_str("\r\n");
            e.advance_at(text.as_bytes(), u64::from(row));
        }
        let mut frame = Frame::default();
        for highlight in [false, true] {
            if highlight {
                let found = finish(&e, "界", SearchDirection::Next, None)
                    .active
                    .unwrap();
                e.show_search_match(found);
            }
            let mut samples = [Duration::ZERO; 21];
            for sample in &mut samples {
                let start = Instant::now();
                for _ in 0..64 {
                    e.snapshot(std::hint::black_box(&mut frame));
                }
                *sample = start.elapsed() / 64;
            }
            assert_eq!(frame.cells.len(), usize::from(cols) * usize::from(rows));
            assert_eq!(
                frame.cells.iter().filter(|cell| cell.search_hit).count(),
                if highlight { 2 } else { 0 }
            );
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "cols={cols} rows={rows} prefix={density} highlight={highlight} p50={:?} p95={:?}",
                samples[10],
                samples[19]
            )
            .unwrap();
        }
    }
}

#[test]
#[ignore = "release performance fixture for sparse and dense search"]
fn find_sparse_history_profile() {
    for (width, prefix) in [(260, 32), (260, 235), (480, 32)] {
        let mut e = Emulator::new(
            TermSize::new(width, 48, 8, 16),
            EmulatorOptions {
                scrollback_lines: 10_000,
                ..Default::default()
            },
        );
        let rows = format!("{} needle\r\n", "x".repeat(prefix)).repeat(100);
        for _ in 0..100 {
            e.advance_at(rows.as_bytes(), 1_000);
        }
        for regex in [false, true] {
            let options = SearchOptions {
                regex,
                ..Default::default()
            };
            let mut samples = Vec::with_capacity(21);
            for _ in 0..21 {
                let start = Instant::now();
                let found =
                    finish_options(&e, "needle", options, SearchDirection::Next, None).unwrap();
                samples.push(start.elapsed());
                assert_eq!(found.count, 10_000);
                assert_eq!(found.active.unwrap().start.column as usize, prefix + 1);
            }
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "cols={width} prefix={prefix} regex={regex} p50={:?} p95={:?}",
                samples[10],
                samples[19]
            )
            .unwrap();
        }
    }
}

#[test]
#[ignore = "release performance fixture; prints real timings"]
fn search_device_queries_profile() {
    let mut e = Emulator::new(
        TermSize::new(260, 48, 8, 16),
        EmulatorOptions {
            scrollback_lines: 10_000,
            ..Default::default()
        },
    );
    let rows = format!("{} needle\r\n", "x".repeat(235)).repeat(100);
    for _ in 0..100 {
        e.advance_at(rows.as_bytes(), 1000);
    }
    for regex in [false, true] {
        let options = SearchOptions {
            regex,
            ..Default::default()
        };
        for query_between_steps in [false, true] {
            let mut completions = 0;
            let mut durations = Vec::new();
            for _ in 0..20 {
                let mut scan = e
                    .search_with_options("needle", options, SearchDirection::Next, None)
                    .unwrap();
                let start = Instant::now();
                let mut progress = scan.step(&e, 4096);
                let mut next_query = Duration::from_millis(1);
                loop {
                    if query_between_steps && start.elapsed() >= next_query {
                        assert!(matches!(
                            e.advance_at(b"\x1b[6n", 2000).as_slice(),
                            [crate::Effect::Reply(_)]
                        ));
                        next_query = start.elapsed() + Duration::from_millis(1);
                    }
                    progress = match progress {
                        SearchProgress::Searching => scan.step(&e, 4096),
                        SearchProgress::Work(work) => scan.accept_work(&e, work.run()),
                        SearchProgress::Complete(result) => {
                            assert_eq!(result.count, 10_000);
                            completions += 1;
                            break;
                        }
                        SearchProgress::Invalidated => break,
                        SearchProgress::Failed(error) => panic!("{error}"),
                    };
                }
                durations.push(start.elapsed());
            }
            durations.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "regex={regex} cursor_queries={query_between_steps} p50={:?} p95={:?} completions={completions}",
                durations[10], durations[18],
            )
            .unwrap();
            assert_eq!(completions, 20, "device queries interrupted a search");
        }
    }
}

#[test]
#[ignore = "release performance fixture; compares repeated preparation and scan restart"]
fn search_restarts_profile() {
    let mut e = Emulator::new(TermSize::new(80, 2, 0, 0), EmulatorOptions::default());
    let options = SearchOptions {
        regex: true,
        case_sensitive: false,
        whole_word: true,
    };
    let direction = SearchDirection::Next;
    for query in [
        "needle",
        "(?:needle|error|warn(?:ing)?|debug|trace|status|finished|started|success|failed|[A-Z]{2}-[0-9]+)",
    ] {
        for reuse in [false, true] {
            let mut scan = e
                .search_with_options(query, options, direction, None)
                .unwrap();
            let mut samples = Vec::with_capacity(301);
            for i in 0..301 {
                let output: &[u8] = if i % 2 == 0 {
                    b"\rNeedle unused"
                } else {
                    b"\rneedle unused"
                };
                e.advance(output);
                assert_eq!(scan.step(&e, 1), SearchProgress::Invalidated);
                let start = Instant::now();
                if reuse {
                    scan.restart(&e, None);
                } else {
                    scan = e
                        .search_with_options(query, options, direction, None)
                        .unwrap();
                }
                samples.push(start.elapsed());
                let result = finish_scan(&e, &mut scan).unwrap();
                assert_eq!(result.count, 1);
                assert_eq!(result.active.unwrap().start.column, 0);
            }
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "regex_bytes={} reuse={reuse} p50={:?} p95={:?}",
                query.len(),
                samples[150],
                samples[285]
            )
            .unwrap();
        }
    }
}

#[test]
#[ignore = "release performance fixture for repeated navigation through large scrollback"]
fn large_history_navigation_profile() {
    use std::hint::black_box;

    let mut e = Emulator::new(TermSize::new(260, 40, 8, 16), EmulatorOptions::default());
    e.advance(&b"012345678 needle\r\n".repeat(9_000));
    for regex in [false, true] {
        let options = SearchOptions {
            regex,
            ..Default::default()
        };
        let mut scan = e
            .search_with_options("needle", options, SearchDirection::Next, None)
            .unwrap();
        let first = finish_scan(&e, &mut scan).unwrap();
        let retained = scan.take_navigation().unwrap();
        let first_match = first.active.unwrap();
        for reuse in [false, true] {
            let mut samples = [Duration::ZERO; 15];
            for sample in &mut samples {
                let mut current = first_match;
                let start = Instant::now();
                for ordinal in 2..=25 {
                    current = if reuse {
                        retained.get(black_box(ordinal)).unwrap()
                    } else {
                        let result = finish_options(
                            &e,
                            "needle",
                            options,
                            SearchDirection::Next,
                            Some(current.start),
                        )
                        .unwrap();
                        assert_eq!((result.ordinal, result.count), (ordinal, 9_000));
                        result.active.unwrap()
                    };
                    assert_eq!(
                        current.start.line,
                        first_match.start.line + ordinal as i32 - 1
                    );
                }
                *sample = start.elapsed();
            }
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "regex={regex} retained={reuse} actions=24 p50={:?} p95={:?}",
                samples[7],
                samples[14],
            )
            .unwrap();
        }
    }
}

#[test]
#[ignore = "release performance fixture for regex coordinate mapping"]
fn regex_coordinate_scan_profile() {
    let options = SearchOptions {
        regex: true,
        ..Default::default()
    };
    for (name, prefix, pattern) in [
        ("short_ascii", "x".repeat(32), "needle$"),
        ("dense_ascii", "x".repeat(235), "needle$"),
        ("mixed", "abc界é_e\u{301}_123😀".repeat(8), "needle$"),
        ("wide_combining", "界路é\u{301}😀".repeat(32), "needle$"),
    ] {
        let mut e = Emulator::new(TermSize::new(260, 48, 8, 16), EmulatorOptions::default());
        let packet = format!("{prefix} needle\r\n").repeat(100);
        for _ in 0..100 {
            e.advance_at(packet.as_bytes(), 1_000);
        }

        let mut samples = [Duration::ZERO; 21];
        for sample in &mut samples {
            let start = Instant::now();
            let result = finish_options(&e, pattern, options, SearchDirection::Next, None).unwrap();
            *sample = start.elapsed();
            assert_eq!(result.count, 10_000);
            assert_eq!(
                result.active.unwrap().end.column - result.active.unwrap().start.column,
                5
            );
        }
        samples.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "regex_coordinates={name} p50={:?} p95={:?}",
            samples[10],
            samples[19]
        )
        .unwrap();
    }
}

#[test]
#[ignore = "release fixture for sustained search refresh as the oldest scrollback rows rotate"]
fn measure_search_refresh_at_scrollback_capacity() {
    let log = b"2026-12-01T04:20:03 INFO connected pid=1000 prefix needle suffix for audit log\r\n";
    let dense = b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\r\n";
    for (name, regex, query, line, matches_per_row) in [
        ("literal", false, "needle", log.as_slice(), 1),
        ("overlap", false, "aaaaa", dense.as_slice(), 69),
        ("regex", true, r"\bneedl[e]\b", log.as_slice(), 1),
    ] {
        for capacity in [500, 10_000] {
            let mut emulator = Emulator::new(
                TermSize::new(240, 75, 8, 16),
                EmulatorOptions {
                    scrollback_lines: capacity,
                    ..Default::default()
                },
            );
            let retained_rows = capacity + 74;
            emulator.advance(&line.repeat(retained_rows));
            let options = SearchOptions {
                regex,
                ..Default::default()
            };
            let mut scan = emulator
                .search_with_options(query, options, SearchDirection::Stay, None)
                .unwrap();
            let initial = finish_scan(&emulator, &mut scan).unwrap();
            assert_eq!(initial.count as usize, retained_rows * matches_per_row);
            let mut fallbacks = Vec::new();
            let mut durations = [Duration::ZERO; 1_350];
            for duration in &mut durations {
                emulator.advance(std::hint::black_box(line));
                let start = Instant::now();
                let refreshed = scan.refresh_retained(&emulator, None);
                if !refreshed {
                    scan.restart(&emulator, None);
                }
                let result = finish_scan(&emulator, &mut scan).unwrap();
                *duration = start.elapsed();
                if !refreshed {
                    fallbacks.push(*duration);
                }
                assert_eq!(result, initial);
            }
            durations.sort_unstable();
            fallbacks.sort_unstable();
            let fallback_median = fallbacks.get(fallbacks.len() / 2);
            writeln!(
                std::io::stdout().lock(),
                "history={capacity} pattern={name} restarts={} fallback_p50={fallback_median:?} p50={:?} p95={:?} p99={:?}",
                fallbacks.len(),
                durations[675],
                durations[1_282],
                durations[1_336]
            )
            .unwrap();
        }
    }
}
