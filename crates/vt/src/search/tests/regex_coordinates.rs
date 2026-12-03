use super::*;

fn matches(e: &Emulator, query: &str, regex: bool) -> Vec<SearchMatch> {
    let options = SearchOptions {
        regex,
        ..Default::default()
    };
    let mut scan = e
        .search_with_options(query, options, SearchDirection::Next, None)
        .unwrap();
    let result = finish_scan(e, &mut scan).unwrap();
    if result.count == 0 {
        return Vec::new();
    }
    let navigation = scan.take_navigation().unwrap();
    (1..=result.count)
        .map(|ordinal| navigation.get(ordinal).unwrap())
        .collect()
}

#[test]
fn regex_ranges_preserve_multibyte_ends_and_combining_positions() {
    let mut e = Emulator::new(TermSize::new(32, 4, 0, 0), EmulatorOptions::default());
    e.advance("abé界😀e\u{301}z é界😀e\u{301}z".as_bytes());

    for needle in ["bé", "é界", "界😀", "😀e\u{301}", "\u{301}", "\u{301}z"] {
        let expected = matches(&e, needle, false);
        assert!(!expected.is_empty(), "{needle:?}");
        assert_eq!(
            matches(&e, &regex::escape(needle), true),
            expected,
            "{needle:?}"
        );
    }
    let endings = matches(&e, "e\\p{M}", true);
    assert_eq!(endings.len(), 2);
    assert_eq!(endings, matches(&e, "e\u{301}", false));
    assert_eq!(endings[0].start.column, 7);
    assert_eq!(endings[0].end.column, 7);
    assert_ne!(endings[0].start, endings[0].end);
}

#[test]
fn regex_coordinates_follow_soft_wraps_and_skip_wide_spacers_after_reflow() {
    let mut e = Emulator::new(TermSize::new(6, 6, 0, 0), EmulatorOptions::default());
    e.advance("abcde界aé\u{301}b\r\nnext".as_bytes());
    let needle = "e界aé\u{301}";
    let initial = matches(&e, needle, true);
    assert_eq!(initial.len(), 1);
    assert_eq!(initial, matches(&e, needle, false));
    assert_eq!((initial[0].start.column, initial[0].end.column), (4, 3));
    assert!(initial[0].start.line < initial[0].end.line);
    assert!(matches(&e, "bnext", true).is_empty());

    for width in [4, 10] {
        e.resize(TermSize::new(width, 6, 0, 0));
        let expected = matches(&e, needle, false);
        assert_eq!(expected.len(), 1);
        assert_eq!(matches(&e, needle, true), expected);
        assert!(matches(&e, "bnext", true).is_empty());
    }
}

#[test]
fn regex_keeps_the_final_wrapped_line_at_the_batch_byte_boundary() {
    let mut emulator = Emulator::new(TermSize::new(256, 1, 0, 0), EmulatorOptions::default());
    let mut output = format!("{}tail\r\n", "x".repeat(4096 - 4)).repeat(12);
    output.push_str(&"x".repeat(16384 - 4));
    output.push_str("tail");
    assert_eq!(output.len() - 12 * 2, MAX_REGEX_BATCH_BYTES);
    emulator.advance(output.as_bytes());
    let expected = matches(&emulator, "tail", false);
    assert_eq!(expected.len(), 13);
    assert_eq!(expected.last().unwrap().end.column, 255);

    for budget in [3, 67, 4096, usize::MAX] {
        let mut scan = emulator
            .search_with_options(
                "tail$",
                SearchOptions {
                    regex: true,
                    ..Default::default()
                },
                SearchDirection::Previous,
                None,
            )
            .unwrap();
        let result = loop {
            match scan.step(&emulator, budget) {
                SearchProgress::Complete(result) => break result,
                SearchProgress::Searching => continue,
                SearchProgress::Work(work) => {
                    assert_eq!(
                        scan.accept_work(&emulator, work.run()),
                        SearchProgress::Searching
                    );
                }
                progress => panic!("unexpected search progress: {progress:?}"),
            }
        };
        assert_eq!(result.count as usize, expected.len());
        assert_eq!(result.active, expected.last().copied());
        let found =
            (1..=result.count).map(|ordinal| scan.navigation_match(&emulator, ordinal).unwrap());
        assert!(found.eq(expected.iter().copied()), "budget {budget}");
    }
}
