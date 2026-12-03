use super::*;
use std::{hint::black_box, io::Write as _, time::Instant};

#[test]
fn unicode_case_folding_keeps_overlap_and_cell_positions() {
    let mut e = Emulator::new(TermSize::new(80, 3, 0, 0), EmulatorOptions::default());
    e.advance("Кот кОт КОТ Σσς KkK aAa".as_bytes());
    let options = SearchOptions {
        case_sensitive: false,
        ..Default::default()
    };
    assert_eq!(
        finish_options(&e, "кот", options, SearchDirection::Next, None)
            .unwrap()
            .count,
        3
    );
    assert_eq!(
        finish_options(&e, "Σ", options, SearchDirection::Next, None)
            .unwrap()
            .count,
        3
    );
    assert_eq!(
        finish_options(&e, "k", options, SearchDirection::Next, None)
            .unwrap()
            .count,
        3
    );
    assert_eq!(
        finish_options(&e, "aa", options, SearchDirection::Next, None)
            .unwrap()
            .count,
        2
    );
    assert_eq!(finish(&e, "КОТ", SearchDirection::Next, None).count, 1);
}

#[test]
fn case_insensitive_literal_and_regex_agree_across_ascii_and_unicode() {
    let mut emulator = Emulator::new(TermSize::new(160, 4, 0, 0), EmulatorOptions::default());
    let text: String = (b' '..=b'~').map(char::from).collect();
    emulator.advance(format!("{text} ßẞ KKk ſSs Σσς\r\n{text}\r\n").as_bytes());

    let literal = SearchOptions {
        case_sensitive: false,
        ..Default::default()
    };
    let regex = SearchOptions {
        regex: true,
        ..literal
    };
    for scalar in (b' '..=b'~').map(char::from).chain(['K', 'ſ', 'ß', 'ς']) {
        let query = scalar.to_string();
        let plain =
            finish_options(&emulator, &query, literal, SearchDirection::Next, None).unwrap();
        let pattern = regex::escape(&query);
        let folded =
            finish_options(&emulator, &pattern, regex, SearchDirection::Next, None).unwrap();
        assert_eq!(plain, folded, "{scalar:?}");
    }
}

#[test]
#[ignore = "release fixture for case-insensitive public VT search"]
fn measure_case_insensitive_scrollback() {
    let options = SearchOptions {
        case_sensitive: false,
        ..Default::default()
    };
    for (shape, row, query, expected) in [
        (
            "ascii",
            "Logs for NEEDLE and NEedle. ".repeat(7),
            "needle",
            126_000,
        ),
        (
            "mixed",
            "Кот ſhared-King and SHARED-KING. ".repeat(6),
            "shared-king",
            108_000,
        ),
    ] {
        let mut emulator = Emulator::new(TermSize::new(245, 40, 0, 0), EmulatorOptions::default());
        emulator.advance(format!("{row}\r\n").repeat(9_000).as_bytes());
        let reference =
            finish_options(&emulator, query, options, SearchDirection::Next, None).unwrap();
        assert_eq!(reference.count, expected);
        let mut samples = Vec::new();
        for _ in 0..15 {
            let start = Instant::now();
            let found = finish_options(
                black_box(&emulator),
                black_box(query),
                options,
                SearchDirection::Next,
                None,
            )
            .unwrap();
            samples.push(start.elapsed());
            assert_eq!(found, reference);
        }
        samples.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{shape} count={expected} p50={:?} p95={:?}",
            samples[7],
            samples[14],
        )
        .unwrap();
    }
}
