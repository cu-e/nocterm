//! Plain text of the terminal's history and screen, bounded for a reader that
//! is not the user, such as an AI agent.

use alacritty_terminal::{
    grid::{Dimensions as _, Grid},
    index::{Column, Line},
    term::cell::{Cell, Flags},
};

const WIDE_SPACERS: Flags = Flags::WIDE_CHAR_SPACER.union(Flags::LEADING_WIDE_CHAR_SPACER);

/// Borrowed terminal history and its exact lineage for one bounded read.
pub(crate) struct TextReader<'a> {
    grid: &'a Grid<Cell>,
    alt_screen: bool,
    next_line: u64,
}

/// How much text to return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextQuery {
    /// Most logical lines to return; the newest ones are kept.
    pub max_lines: usize,
    /// Most bytes to return; the newest text is kept.
    pub max_bytes: usize,
    /// Only lines numbered at least this. Pass [`TextTail::next_line`] of the
    /// previous answer to read what was printed since. Ignored in the
    /// alternate screen, which has no history.
    pub since_line: Option<u64>,
}

/// The tail of a terminal's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextTail {
    /// Logical lines joined with `\n`, without a trailing newline. Rows
    /// joined by soft wrapping are one line; trailing blanks are dropped.
    pub text: String,
    /// Number of the oldest line in `text`, as in [`crate::LineMetadata`].
    pub first_line: u64,
    /// Number the next line printed will get; the cursor for `since_line`.
    pub next_line: u64,
    /// Inclusive continuation cursor. Replace the previously returned final
    /// line when using this cursor: output may append to an existing line.
    pub resume_line: u64,
    /// Older text matching the query was left out to honour the limits.
    pub truncated: bool,
    /// The text is the visible screen of a full-screen program.
    pub alt_screen: bool,
}

impl<'a> TextReader<'a> {
    pub(crate) fn new(grid: &'a Grid<Cell>, alt_screen: bool, next_line: u64) -> Self {
        Self {
            grid,
            alt_screen,
            next_line,
        }
    }
    /// The most recent text, within the limits of `query`.
    ///
    /// Normally that is the scrollback and the screen. In the alternate screen
    /// it is only what the program currently shows. Cells a program marked
    /// hidden (the way password prompts are sometimes drawn) read as blanks.
    pub(crate) fn read(&self, query: TextQuery) -> TextTail {
        let grid = self.grid;
        let alt_screen = self.alt_screen;
        let next_line = self.next_line;
        // A saved cursor outside this lineage needs a fresh bounded snapshot.
        let reset_cursor = query.since_line.is_some_and(|since| since > next_line);
        let since = query.since_line.filter(|_| !alt_screen && !reset_cursor);
        let top = grid.topmost_line();
        let columns = grid.columns();
        let wraps = |line: Line| {
            grid[line][Column(columns - 1)]
                .flags
                .contains(Flags::WRAPLINE)
        };

        // Newest first. Lines without a number (blank ones) belong to the
        // output that follows them.
        let mut lines: Vec<(u64, String)> = Vec::new();
        let mut used = 0usize;
        let mut truncated = reset_cursor;
        let mut newer = next_line;
        let mut end = grid.bottommost_line();
        while end >= top {
            let mut start = end;
            while start > top && wraps(start - 1i32) {
                start -= 1i32;
            }
            let number = (start.0..=end.0)
                .find_map(|row| {
                    let line = &grid[Line(row)];
                    line[..Column(line.occupied_end())]
                        .iter()
                        .find_map(|cell| cell.logical_line())
                })
                .map_or(newer, |mark| mark.id);
            let next_end = start - 1i32;

            if since.is_some_and(|since| number < since) {
                break;
            }
            let blank_tail = lines.is_empty() && self.rows_blank(start, end);
            if !blank_tail {
                let separator = usize::from(!lines.is_empty());
                let room = query.max_bytes.saturating_sub(used + separator);
                if lines.len() >= query.max_lines || room == 0 {
                    truncated = true;
                    break;
                }
                let line = self.join_rows(start, end, room);
                if line.len() > room {
                    // Only the end of a long line fits; start on a character.
                    let mut cut = line.len() - room;
                    while !line.is_char_boundary(cut) {
                        cut += 1;
                    }
                    lines.push((number, line[cut..].to_owned()));
                    truncated = true;
                    break;
                }
                used += separator + line.len();
                lines.push((number, line));
            }
            newer = number;
            end = next_end;
        }

        if let Some(since) = since {
            // History eviction means the requested beginning is no longer present.
            if lines.last().is_some_and(|(number, _)| *number > since) && end < top {
                truncated = true;
            }
        }
        let resume_line = lines.first().map_or(next_line, |(number, _)| *number);
        let first_line = lines.last().map_or(next_line, |(number, _)| *number);
        let text = lines
            .into_iter()
            .rev()
            .map(|(_, line)| line)
            .collect::<Vec<_>>()
            .join("\n");
        TextTail {
            text,
            first_line,
            next_line,
            resume_line,
            truncated,
            alt_screen,
        }
    }

    fn rows_blank(&self, start: Line, end: Line) -> bool {
        (start.0..=end.0).all(|row| {
            let line = &self.grid[Line(row)];
            line[..Column(line.occupied_end())].iter().all(|cell| {
                cell.flags.intersects(WIDE_SPACERS | Flags::HIDDEN)
                    || (cell.c.is_whitespace()
                        && cell
                            .zerowidth()
                            .is_none_or(|marks| marks.iter().all(|mark| mark.is_whitespace())))
            })
        })
    }

    /// The rows `start..=end` as one line, built from the end until it is
    /// longer than `room` bytes (the caller keeps only the end).
    fn join_rows(&self, start: Line, end: Line, room: usize) -> String {
        if start == end {
            return self.row_text(end, true);
        }
        let mut parts = Vec::new();
        let mut length = 0;
        let mut row = end;
        loop {
            let part = self.row_text(row, row == end);
            length += part.len();
            parts.push(part);
            if row == start || length > room {
                break;
            }
            row -= 1i32;
        }
        parts.iter().rev().map(String::as_str).collect()
    }

    /// One row's characters. Only the last row of a line loses its blanks:
    /// earlier rows end where the line wrapped.
    fn row_text(&self, line: Line, last_row: bool) -> String {
        let mut text = String::new();
        let row = &self.grid[line];
        let end = if last_row {
            row.occupied_end()
        } else {
            row.len()
        };
        for cell in &row[..Column(end)] {
            if cell.flags.intersects(WIDE_SPACERS) {
                continue;
            }
            if cell.flags.contains(Flags::HIDDEN) {
                text.push(' ');
                continue;
            }
            text.push(cell.c);
            if let Some(combining) = cell.zerowidth() {
                text.extend(combining);
            }
        }
        if last_row {
            text.truncate(text.trim_end().len());
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use crate::{Emulator, EmulatorOptions, TermSize};

    use super::*;

    fn emulator(cols: u16, rows: u16, scrollback: usize) -> Emulator {
        Emulator::new(
            TermSize::new(cols, rows, 8, 16),
            EmulatorOptions {
                scrollback_lines: scrollback,
                ..EmulatorOptions::default()
            },
        )
    }

    fn query(max_lines: usize, max_bytes: usize) -> TextQuery {
        TextQuery {
            max_lines,
            max_bytes,
            since_line: None,
        }
    }

    #[test]
    fn joins_soft_wrapped_rows_into_one_line() {
        let mut terminal = emulator(5, 4, 100);
        terminal.advance(b"abcdefghij\r\nxy\r\n");

        let tail = terminal.text(query(100, 1024));

        assert_eq!(tail.text, "abcdefghij\nxy");
        assert!(!tail.truncated);
        assert!(!tail.alt_screen);
    }

    #[test]
    fn trailing_hidden_and_unicode_blank_rows_are_omitted_but_combining_text_is_kept() {
        let mut terminal = emulator(480, 6, 100);
        terminal.advance("visible\r\n\u{a0}\x1b[8mhidden\x1b[28m\r\n".as_bytes());
        assert_eq!(terminal.text(query(100, 1024)).text, "visible");
        terminal.advance(" \u{301}\r\n".as_bytes());
        assert_eq!(terminal.text(query(100, 1024)).text, "visible\n\n \u{301}");
    }

    #[test]
    #[ignore = "release performance fixture for bounded history reads"]
    fn text_tail_sparse_history_profile() {
        use std::{io::Write as _, time::Instant};

        let mut terminal = emulator(260, 48, 10_000);
        let line = "short synthetic terminal output";
        let packet = format!("{line}\r\n").repeat(100);
        for _ in 0..100 {
            terminal.advance_at(packet.as_bytes(), 1000);
        }
        for limit in [50, 500, 2_000, 9_000] {
            let max_bytes = if limit <= 2_000 {
                64 * 1024
            } else {
                1024 * 1024
            };
            let expected = format!("{line}\n").repeat(limit - 1) + line;
            let mut samples = Vec::with_capacity(31);
            for _ in 0..31 {
                let start = Instant::now();
                let tail = terminal.text(query(limit, max_bytes));
                samples.push(start.elapsed());
                assert_eq!(tail.text, expected);
                assert!(tail.truncated);
            }
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "lines={limit} p50={:?} p95={:?}",
                samples[15],
                samples[29]
            )
            .unwrap();
        }
    }

    #[test]
    fn spans_history_and_screen_and_drops_trailing_blanks() {
        let mut terminal = emulator(10, 2, 100);
        for number in 1..=5 {
            terminal.advance(format!("line {number}   \r\n").as_bytes());
        }

        let tail = terminal.text(query(100, 1024));

        assert_eq!(tail.text, "line 1\nline 2\nline 3\nline 4\nline 5");
        assert_eq!(tail.first_line, 1);
        assert_eq!(tail.next_line, 6);
    }

    #[test]
    fn keeps_blank_lines_between_output() {
        let mut terminal = emulator(10, 5, 100);
        terminal.advance(b"a\r\n\r\nb\r\n");

        assert_eq!(terminal.text(query(100, 1024)).text, "a\n\nb");
    }

    #[test]
    fn since_line_returns_only_new_output() {
        let mut terminal = emulator(10, 3, 100);
        terminal.advance(b"one\r\ntwo\r\n");
        let first = terminal.text(query(100, 1024));
        terminal.advance(b"three\r\n\r\nfour\r\n");

        let second = terminal.text(TextQuery {
            since_line: Some(first.next_line),
            ..query(100, 1024)
        });

        assert_eq!(second.text, "three\n\nfour");
        assert_eq!(second.first_line, first.next_line);
        assert!(!second.truncated);
        let third = terminal.text(TextQuery {
            since_line: Some(second.next_line),
            ..query(100, 1024)
        });
        assert_eq!(third.text, "");
        assert_eq!(third.first_line, third.next_line);
    }

    #[test]
    fn inclusive_resume_returns_appended_line_without_newline() {
        let mut terminal = emulator(10, 3, 100);
        terminal.advance(b"one\r\npartial");
        let first = terminal.text(query(100, 1024));
        terminal.advance(b"END");
        let second = terminal.text(TextQuery {
            since_line: Some(first.resume_line),
            ..query(100, 1024)
        });
        assert_eq!(second.text, "partialEND");
        assert_eq!(second.first_line, first.resume_line);
        assert_eq!(second.resume_line, first.resume_line);
    }

    #[test]
    fn resume_survives_reflow_and_reports_evicted_history() {
        let mut terminal = emulator(10, 2, 1);
        terminal.advance(b"partial");
        let first = terminal.text(query(100, 1024));
        terminal.resize(TermSize::new(4, 2, 8, 16));
        terminal.advance(b"END");
        let tail = terminal.text(TextQuery {
            since_line: Some(first.resume_line),
            ..query(100, 1024)
        });
        assert_eq!(tail.text, "partialEND");
        terminal.advance(b"\r\n2\r\n3\r\n4\r\n5\r\n");
        let tail = terminal.text(TextQuery {
            since_line: Some(first.resume_line),
            ..query(100, 1024)
        });
        assert!(tail.truncated);
    }

    #[test]
    fn cursor_from_another_lineage_returns_fresh_snapshot() {
        let mut terminal = emulator(10, 3, 100);
        terminal.advance(b"new");
        let tail = terminal.text(TextQuery {
            since_line: Some(9999),
            ..query(100, 1024)
        });
        assert_eq!(tail.text, "new");
        assert!(tail.truncated);
        terminal.advance(b"\x1b[2J\x1b[3J\x1b[Hafter clear");
        let tail = terminal.text(TextQuery {
            since_line: Some(tail.resume_line),
            ..query(100, 1024)
        });
        assert_eq!(tail.text, "after clear");
    }

    #[test]
    fn caps_lines_keeping_the_newest() {
        let mut terminal = emulator(10, 3, 100);
        terminal.advance(b"a\r\nb\r\nc\r\nd\r\n");

        let tail = terminal.text(query(2, 1024));

        assert_eq!(tail.text, "c\nd");
        assert_eq!(tail.first_line, 3);
        assert!(tail.truncated);
        assert_eq!(terminal.text(query(0, 1024)).text, "");
    }

    #[test]
    fn caps_bytes_on_utf8_boundaries() {
        let mut terminal = emulator(40, 3, 100);
        terminal.advance("ключ\r\nпароль\r\n".as_bytes());

        // Whole lines first: "пароль" is 12 bytes and the newline one more.
        let tail = terminal.text(query(100, 13));
        assert_eq!(tail.text, "пароль");
        assert!(tail.truncated);

        // Then the end of a line that no longer fits, never a split character.
        let tail = terminal.text(query(100, 11));
        assert_eq!(tail.text, "ароль");
        assert!(tail.truncated);
        assert!(tail.text.len() <= 11);

        let tail = terminal.text(query(100, 3));
        assert_eq!(tail.text, "ь");
        assert!(tail.text.len() <= 3);
    }

    #[test]
    fn byte_cap_counts_the_newlines() {
        let mut terminal = emulator(10, 3, 100);
        terminal.advance(b"aa\r\nbb\r\ncc\r\n");

        assert_eq!(terminal.text(query(100, 8)).text, "aa\nbb\ncc");
        assert_eq!(terminal.text(query(100, 7)).text, "a\nbb\ncc");
        assert_eq!(terminal.text(query(100, 6)).text, "bb\ncc");
    }

    #[test]
    fn a_very_long_wrapped_line_is_cut_to_its_end() {
        let mut terminal = emulator(10, 3, 1000);
        terminal.advance("x".repeat(500).as_bytes());
        terminal.advance(b"END");

        let tail = terminal.text(query(10, 8));

        assert_eq!(tail.text, "xxxxxEND");
        assert!(tail.truncated);
    }

    #[test]
    fn alternate_screen_shows_only_the_visible_screen() {
        let mut terminal = emulator(10, 3, 100);
        terminal.advance(b"history\r\nmore\r\n\x1b[?1049h\x1b[Hmenu\r\nitem");

        let tail = terminal.text(TextQuery {
            since_line: Some(99),
            ..query(100, 1024)
        });

        assert!(tail.alt_screen);
        assert_eq!(tail.text, "menu\nitem");

        terminal.advance(b"\x1b[?1049l");
        let tail = terminal.text(query(100, 1024));
        assert!(!tail.alt_screen);
        assert_eq!(tail.text, "history\nmore");
    }

    #[test]
    fn hidden_cells_read_as_blanks() {
        let mut terminal = emulator(20, 2, 10);
        terminal.advance(b"pass: \x1b[8msecret\x1b[0m!");

        assert_eq!(terminal.text(query(10, 1024)).text, "pass:       !");
    }

    #[test]
    fn wide_and_combining_characters_survive() {
        let mut terminal = emulator(10, 2, 10);
        terminal.advance("日本e\u{301}".as_bytes());

        assert_eq!(terminal.text(query(10, 1024)).text, "日本e\u{301}");
    }

    #[test]
    fn zero_limits_keep_current_line_and_screen_without_retaining_old_text() {
        let mut terminal = emulator(5, 3, 10);
        terminal.advance("日本e\u{301}\r\npartial".as_bytes());
        let normal = terminal.text(query(100, 1024));
        for alternate in [false, true, false] {
            if alternate {
                terminal.advance(b"\x1b[?1049h\x1b[Hmenu");
            } else {
                terminal.advance(b"\x1b[?1049l");
            }
            let full = terminal.text(query(100, 1024));
            assert_eq!(full.alt_screen, alternate);
            if !alternate {
                assert_eq!(full.text, normal.text);
            }
            for limited in [query(0, 1024), query(100, 0)] {
                let empty = terminal.text(limited);
                assert!(empty.text.is_empty());
                assert!(empty.truncated);
                assert_eq!(empty.alt_screen, alternate);
                assert_eq!(empty.next_line, full.next_line);
                assert_eq!(empty.first_line, empty.next_line);
            }
        }
    }

    #[test]
    fn an_empty_terminal_has_no_text() {
        let terminal = emulator(10, 3, 10);

        let tail = terminal.text(query(10, 1024));

        assert_eq!(tail.text, "");
        assert_eq!(tail.first_line, 1);
        assert_eq!(tail.next_line, 1);
        assert!(!tail.truncated);
    }
}
