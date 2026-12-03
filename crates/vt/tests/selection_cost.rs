use nocterm_vt::{Emulator, EmulatorOptions, MAX_SEARCH_QUERY, TermSize};
use std::{hint::black_box, time::Instant};

fn select_history(rows: usize, columns: u16) -> (Emulator, String) {
    let options = EmulatorOptions {
        scrollback_lines: rows,
        ..Default::default()
    };
    let mut terminal = Emulator::new(TermSize::new(columns, 25, 8, 16), options);
    let row = "á 🌙 selected history";
    let history = format!("{row}\r\n").repeat(rows);
    terminal.advance(history.as_bytes());
    terminal.advance(b"last row");
    terminal.select_all();
    let expected = format!("{}last row", format!("{row}\n").repeat(rows));
    (terminal, expected)
}

#[test]
fn selected_history_stays_available_and_copies_every_line() {
    let (mut terminal, expected) = select_history(10_000, 120);
    assert!(terminal.has_selection_text());
    assert_eq!(
        terminal.selection_text().as_deref(),
        Some(expected.as_str())
    );
    let query: String = expected.chars().take(MAX_SEARCH_QUERY + 1).collect();
    assert_eq!(
        terminal.selected_search_query().as_deref(),
        Some(query.as_str())
    );
    terminal.clear_selection();
    assert!(!terminal.has_selection_text());
    assert!(terminal.selected_search_query().is_none());
}

#[test]
fn widening_and_narrowing_preserve_selected_text_with_blank_columns() {
    let (mut terminal, expected) = select_history(1_000, 500);
    for columns in [32, 500, 96] {
        terminal.resize(TermSize::new(columns, 25, 8, 16));
        terminal.select_all();
        assert_eq!(
            terminal.selection_text().as_deref(),
            Some(expected.as_str())
        );
    }
}

#[test]
#[ignore = "run in release mode on a quiet host"]
fn measure_selection_availability_and_copy_across_history_sizes() {
    use std::io::Write as _;

    for rows in [1_000, 10_000, 50_000] {
        let (terminal, expected) = select_history(rows, 120);
        assert!(terminal.has_selection_text());
        assert_eq!(
            terminal.selection_text().as_deref(),
            Some(expected.as_str())
        );
        let mut availability_ns = [0.0; 21];
        let mut copy_us = [0; 21];
        let mut query_ns = [0.0; 21];
        let expected_query: String = expected.chars().take(MAX_SEARCH_QUERY + 1).collect();
        for query in &mut query_ns {
            let start = Instant::now();
            for _ in 0..1_000 {
                black_box(black_box(&terminal).selected_search_query());
            }
            *query = start.elapsed().as_nanos() as f64 / 1_000.;
        }
        assert_eq!(
            terminal.selected_search_query().as_deref(),
            Some(expected_query.as_str()),
        );
        for (availability, copy) in availability_ns.iter_mut().zip(&mut copy_us) {
            let start = Instant::now();
            for _ in 0..100_000 {
                black_box(black_box(&terminal).has_selection_text());
            }
            *availability = start.elapsed().as_nanos() as f64 / 100_000.;
            let start = Instant::now();
            let copied = black_box(terminal.selection_text()).unwrap();
            *copy = start.elapsed().as_micros();
            assert_eq!(copied, expected);
        }
        availability_ns.sort_by(f64::total_cmp);
        query_ns.sort_by(f64::total_cmp);
        copy_us.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{rows} lines: availability p50/p95 {:.1}/{:.1} ns, query {:.1}/{:.1} ns, copy {}/{} µs",
            availability_ns[10],
            availability_ns[19],
            query_ns[10],
            query_ns[19],
            copy_us[10],
            copy_us[19],
        )
        .unwrap();
    }
}

#[test]
#[ignore = "run in release mode on a quiet host"]
fn measure_copy_of_short_rows_across_terminal_widths() {
    use std::io::Write as _;

    for columns in [120, 300, 500] {
        let (terminal, expected) = select_history(50_000, columns);
        let mut copy_us = [0; 21];
        for copy in &mut copy_us {
            let start = Instant::now();
            let copied = black_box(terminal.selection_text()).unwrap();
            *copy = start.elapsed().as_micros();
            assert_eq!(copied, expected);
        }
        copy_us.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{columns} columns, 50000 short rows, copy p50/p95 {}/{} µs",
            copy_us[10],
            copy_us[19],
        )
        .unwrap();
    }
}
