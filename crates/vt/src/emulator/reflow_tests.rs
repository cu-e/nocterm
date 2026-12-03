use super::*;

const QUERY: crate::TextQuery = crate::TextQuery {
    max_lines: 32,
    max_bytes: 32 * 1024,
    since_line: None,
};

#[test]
fn narrowing_full_scrollback_keeps_the_newest_logical_lines() {
    let wide = TermSize::new(64, 4, 8, 16);
    let mut emulator = Emulator::new(
        wide,
        EmulatorOptions {
            scrollback_lines: 8,
            ..EmulatorOptions::default()
        },
    );
    for index in 0..24 {
        // At 24 columns the wide character starts on the last column.
        let line = format!("row-{index:02} qqqqqqqqqqqqqqqq界e\u{301} end\r\n");
        emulator.advance_at(line.as_bytes(), index * 100);
    }

    let before = emulator.text(QUERY);
    assert!(before.text.contains("row-16 "));
    let last = "row-23 qqqqqqqqqqqqqqqq界e\u{301} end";

    emulator.resize(TermSize::new(24, 4, 16, 32));
    let narrowed = emulator.text(QUERY);
    assert!(narrowed.text.lines().any(|line| line == last));
    assert!(!narrowed.text.contains("row-16 "));
    assert!(narrowed.first_line > before.first_line);
    assert_eq!(narrowed.next_line, before.next_line);

    emulator.resize(wide);
    let widened = emulator.text(QUERY);
    assert!(widened.text.lines().any(|line| line == last));
    assert!(!widened.text.contains("row-16 "));
    assert_eq!(widened.next_line, before.next_line);
}

#[test]
#[ignore = "full scrollback font-size performance fixture; run in isolation"]
fn measure_narrowing_a_full_scrollback_for_font_change() {
    use std::io::Write as _;
    use std::time::Instant;

    let lines = (0..9_000)
        .map(|index| format!("{index:05} {} 界e\u{301}\r\n", "wrap test ".repeat(7)))
        .collect::<String>();
    for _ in 0..7 {
        let mut emulator = Emulator::new(TermSize::new(119, 9, 8, 16), EmulatorOptions::default());
        emulator.advance(lines.as_bytes());
        let expected = emulator.text(QUERY);
        let start = Instant::now();
        emulator.resize(TermSize::new(59, 4, 16, 32));
        let elapsed = start.elapsed();
        assert_eq!(emulator.text(QUERY), expected);
        writeln!(
            std::io::stdout().lock(),
            "119 to 59 columns with 9,000 lines {:.3} ms",
            elapsed.as_secs_f64() * 1_000.,
        )
        .unwrap();
    }
}
