use super::*;
use alacritty_terminal::selection::SelectionRange;

/// The parser can change these paint inputs without writing to the grid.
#[derive(PartialEq, Eq)]
pub(super) struct PaintState {
    cursor: Option<(Point, CursorStyle)>,
    selection: Option<Selection>,
    display_offset: usize,
    graphics_revision: u64,
    palette_revision: u64,
}

fn visible_cell(point: Point, display_offset: usize, size: TermSize) -> Option<CellPoint> {
    let row = point.line.0 + display_offset as i32;
    let col = point.column.0;
    ((0..i32::from(size.rows)).contains(&row) && col < usize::from(size.cols)).then_some(
        CellPoint {
            row: row as u16,
            col: col as u16,
        },
    )
}

impl Emulator {
    pub(super) fn paint_state(&self) -> PaintState {
        let mode = *self.term.mode();
        let grid = self.term.grid();
        let cursor = if mode.contains(TermMode::VI) {
            Some(self.term.vi_mode_cursor.point)
        } else {
            mode.contains(TermMode::SHOW_CURSOR)
                .then_some(grid.cursor.point)
        };
        let display_offset = grid.display_offset();
        PaintState {
            cursor: cursor
                .filter(|&point| visible_cell(point, display_offset, self.size).is_some())
                .map(|point| (point, self.term.cursor_style()))
                .filter(|(_, style)| style.shape != AnsiCursorShape::Hidden),
            selection: self.term.selection.clone(),
            display_offset,
            graphics_revision: self.graphics.as_deref().map_or(0, Graphics::revision),
            palette_revision: self.term.palette_revision(),
        }
    }

    /// Version of the viewport inputs that can change during parsing, reflow or reset.
    /// Host selection, scrolling and theme setters are tracked by the caller.
    pub fn paint_generation(&self) -> u64 {
        self.paint_generation
    }

    pub(super) fn observe_paint_change(&mut self, before: PaintState) {
        if self.observe_grid_change() || before != self.paint_state() {
            self.paint_generation = self.paint_generation.wrapping_add(1);
        }
    }

    /// Maps a cell colour to the palette slot or the exact colour to draw.
    fn resolve(&self, color: AnsiColor) -> Color {
        match color {
            AnsiColor::Spec(rgb) => Color::Rgb(from_ansi_rgb(rgb)),
            AnsiColor::Indexed(index) => self.resolve_indexed(usize::from(index)),
            AnsiColor::Named(named) => match named {
                NamedColor::Background => self.resolve_indexed(NamedColor::Background as usize),
                NamedColor::Foreground
                | NamedColor::BrightForeground
                | NamedColor::DimForeground
                | NamedColor::Cursor => self.resolve_indexed(NamedColor::Foreground as usize),
                NamedColor::DimBlack => Color::Ansi(0),
                NamedColor::DimRed => Color::Ansi(1),
                NamedColor::DimGreen => Color::Ansi(2),
                NamedColor::DimYellow => Color::Ansi(3),
                NamedColor::DimBlue => Color::Ansi(4),
                NamedColor::DimMagenta => Color::Ansi(5),
                NamedColor::DimCyan => Color::Ansi(6),
                NamedColor::DimWhite => Color::Ansi(7),
                ansi => self.resolve_indexed(ansi as usize),
            },
        }
    }

    fn resolve_indexed(&self, index: usize) -> Color {
        // A program may have redefined the slot (`OSC 4`, `OSC 10`, `OSC 11`).
        if let Some(rgb) = self.term.colors()[index] {
            return Color::Rgb(from_ansi_rgb(rgb));
        }
        match index {
            0..=15 => Color::Ansi(index as u8),
            16..=255 => Color::Rgb(indexed_color(index as u8)),
            index if index == NamedColor::Background as usize => Color::Background,
            _ => Color::Foreground,
        }
    }

    /// Writes the current viewport into `frame`.
    pub fn snapshot(&self, frame: &mut Frame) {
        let content = self.term.renderable_content();
        let cols = usize::from(self.size.cols);
        let rows = usize::from(self.size.rows);
        let display_offset = content.display_offset as i32;

        frame.size = self.size;
        frame.display_offset = content.display_offset;
        frame.history_size = self.term.grid().history_size();
        frame.alt_screen = self.term.mode().contains(TermMode::ALT_SCREEN);
        let first_line = Line(-display_offset);
        frame.starts_with_continuation = first_line > self.term.grid().topmost_line()
            && self.term.grid()[first_line - 1i32][Column(cols - 1)]
                .flags
                .contains(Flags::WRAPLINE);
        let grid = self.term.grid();
        frame.wraps.clear();
        frame.wraps.reserve(rows);
        frame.occupied_rows.clear();
        frame.occupied_rows.reserve(rows);
        for line in first_line.0..first_line.0 + rows as i32 {
            let row = &grid[Line(line)];
            frame
                .wraps
                .push(row[Column(cols - 1)].flags.contains(Flags::WRAPLINE));
            frame.occupied_rows.push(row.occupied_end() != 0);
        }
        frame.lines.clear();
        frame.lines.resize(rows, None);
        if !frame.alt_screen {
            for (row, metadata) in frame.lines.iter_mut().enumerate() {
                let line = first_line + row as i32;
                let cells = &grid[line];
                if let Some(mark) = cells[..Column(cells.occupied_end())]
                    .iter()
                    .find_map(|cell| cell.logical_line())
                {
                    let continuation = line > grid.topmost_line()
                        && grid[line - 1i32][alacritty_terminal::index::Column(cols - 1)]
                            .flags
                            .contains(Flags::WRAPLINE);
                    *metadata = Some(LineMetadata {
                        number: mark.id,
                        timestamp_ms: mark.timestamp_ms,
                        continuation,
                    });
                }
            }
        }
        self.snapshot_cells(first_line, content.selection, frame);

        let shape = match content.cursor.shape {
            AnsiCursorShape::Hidden => None,
            AnsiCursorShape::Block => Some(CursorShape::Block),
            AnsiCursorShape::Beam => Some(CursorShape::Bar),
            AnsiCursorShape::Underline => Some(CursorShape::Underline),
            AnsiCursorShape::HollowBlock => Some(CursorShape::Hollow),
        };
        frame.cursor = shape.and_then(|shape| {
            let CellPoint { row, col } =
                visible_cell(content.cursor.point, content.display_offset, self.size)?;
            Some(Cursor {
                row,
                col,
                shape,
                blinking: self.term.cursor_style().blinking,
                wide: frame.cells[usize::from(row) * cols + usize::from(col)].wide,
            })
        });
    }

    /// Inclusive grid range, extending a final wide character over its spacer.
    fn search_cells(&self) -> Option<(Point, Point)> {
        let (generation, range) = self.search_match?;
        if generation != self.search_generation {
            return None;
        }
        let start = Point::new(
            Line(range.start.line),
            Column(usize::from(range.start.column)),
        );
        let mut end = Point::new(Line(range.end.line), Column(usize::from(range.end.column)));
        if self.term.grid()[end].flags.contains(Flags::WIDE_CHAR) {
            end.column += 1;
        }
        Some((start, end))
    }

    fn snapshot_cells(&self, top: Line, selection: Option<SelectionRange>, frame: &mut Frame) {
        frame.graphics.clear();
        let mut projection = self
            .graphics
            .as_ref()
            .and_then(|g| g.projection(&mut frame.graphics));
        frame.combining.clear();
        frame.cells.clear();
        let cols = usize::from(frame.size.cols);
        frame.cells.reserve(cols * usize::from(frame.size.rows));

        let search = self.search_cells();
        let grid = self.term.grid();
        let blank = Cell {
            fg: self.resolve_indexed(NamedColor::Foreground as usize),
            bg: self.resolve_indexed(NamedColor::Background as usize),
            ..Cell::default()
        };
        // Project each visible row directly into the reused row-major buffer.
        for index in top.0..top.0 + i32::from(frame.size.rows) {
            let line = Line(index);
            let row = &grid[line];
            let selection =
                selection.filter(|range| range.start.line <= line && line <= range.end.line);
            let search = search.filter(|(start, end)| start.line <= line && line <= end.line);
            let end = if selection.is_none() && search.is_none() {
                row.occupied_end()
            } else {
                cols
            };
            for (col, cell) in row[..Column(end)].iter().enumerate() {
                if let Some(projector) = &mut projection
                    && let Some(marker) = cell.graphic()
                {
                    projector.project(marker, col as u16, (index - top.0) as u16);
                }
                let flags = cell.flags;

                frame.cells.push(Cell {
                    ch: cell.c,
                    fg: self.resolve(cell.fg),
                    bg: self.resolve(cell.bg),
                    style: Style {
                        bold: flags.contains(Flags::BOLD),
                        italic: flags.contains(Flags::ITALIC),
                        dim: flags.contains(Flags::DIM),
                        underline: flags.intersects(Flags::ALL_UNDERLINES),
                        strikeout: flags.contains(Flags::STRIKEOUT),
                        inverse: flags.contains(Flags::INVERSE),
                        hidden: flags.contains(Flags::HIDDEN),
                    },
                    wide: flags.contains(Flags::WIDE_CHAR),
                    spacer: flags
                        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER),
                    selected: selection
                        .is_some_and(|selection| selection.contains(Point::new(line, Column(col)))),
                    search_hit: search.is_some_and(|(start, end)| {
                        let point = Point::new(line, Column(col));
                        start <= point && point <= end
                    }),
                });
                if let Some(combining) = cell.zerowidth().filter(|chars| !chars.is_empty()) {
                    frame
                        .combining
                        .push((frame.cells.len() - 1, combining.iter().collect()));
                }
            }
            // Reset cells retain their background. A subsequent width increase
            // can append cells with the default background to that same row.
            if end < cols {
                frame
                    .cells
                    .extend(
                        row[Column(end)..Column(cols)]
                            .iter()
                            .map(|cell| match cell.bg {
                                AnsiColor::Named(NamedColor::Background) => blank,
                                bg => Cell {
                                    bg: self.resolve(bg),
                                    ..blank
                                },
                            }),
                    );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn emulator() -> Emulator {
        Emulator::new(TermSize::new(20, 4, 8, 16), EmulatorOptions::default())
    }

    #[test]
    fn a_partially_scrolled_view_repaints_when_the_cursor_crosses_its_edge() {
        let mut emulator = emulator();
        emulator.advance(b"first\r\nsecond\r\nthird\r\nfourth\r\nfifth");
        assert!(emulator.scroll(Scroll::Lines(1)));
        assert!(frame(&emulator).cursor.is_none());

        let paint = emulator.paint_generation();
        emulator.advance(b"\x1b[4;2H");
        assert_eq!(emulator.paint_generation(), paint);
        emulator.advance(b"\x1b[3;2H");
        assert_ne!(emulator.paint_generation(), paint);
        let cursor = frame(&emulator).cursor.unwrap();
        assert_eq!((cursor.row, cursor.col), (3, 1));

        let paint = emulator.paint_generation();
        emulator.advance(b"\x1b[4;3H");
        assert_ne!(emulator.paint_generation(), paint);
        assert!(frame(&emulator).cursor.is_none());
    }

    fn frame(emulator: &Emulator) -> Frame {
        let mut frame = Frame::default();
        emulator.snapshot(&mut frame);
        frame
    }

    #[test]
    fn snapshot_empty_rows_keep_background_and_occupied_rows_keep_text_marks() {
        let mut emulator = emulator();
        let mut frame = Frame::default();
        emulator.snapshot(&mut frame);
        assert_eq!(frame.occupied_rows, [false; 4]);
        assert!(frame.cursor.is_some());

        emulator.advance(b"\x1b[44m\x1b[2J\x1b[0m");
        emulator.snapshot(&mut frame);
        assert!(frame.row(2).iter().all(|cell| cell.bg == Color::Ansi(4)));

        emulator.advance(
            "\x1b[1;20Hx\x1b[2;1H\x1b[4m \x1b[0m\x1b[3;1H \u{301}\x1b[4;1H\x1b[9m \x1b[0m"
                .as_bytes(),
        );
        emulator.snapshot(&mut frame);
        assert_eq!(frame.occupied_rows, [true; 4]);
        assert_eq!(frame.row(0)[19].ch, 'x');
        assert!(frame.row(1)[0].style.underline);
        assert_eq!(frame.combining, [(40, "\u{301}".to_owned())]);
        assert!(frame.row(3)[0].style.strikeout);

        emulator.advance(b"\x1b[?1049h");
        emulator.snapshot(&mut frame);
        assert!(frame.alt_screen);
        assert_eq!(frame.occupied_rows, [false; 4]);
        emulator.advance(b"\x1b[?1049l");
        emulator.snapshot(&mut frame);
        assert!(!frame.alt_screen);
        assert_eq!(frame.occupied_rows, [true; 4]);
    }

    #[test]
    fn snapshot_reports_occupied_rows_in_viewport_order_after_scroll_and_reflow() {
        let mut emulator = emulator();
        emulator.advance(b"first\r\n\r\nsecond\r\n\r\nthird");
        assert!(emulator.scroll(Scroll::Lines(1)));
        let mut frame = Frame::default();
        emulator.snapshot(&mut frame);
        assert_eq!(frame.row_text(0), "first");
        assert_eq!(frame.row_text(2), "second");
        assert!(frame.occupied_rows[0] && frame.occupied_rows[2]);

        emulator.resize(TermSize::new(4, 6, 8, 16));
        emulator.snapshot(&mut frame);
        assert_eq!(frame.occupied_rows.len(), 6);
        for row in 0..frame.size.rows {
            if !frame.row_text(row).is_empty() {
                assert!(frame.occupied_rows[usize::from(row)]);
            }
        }
    }

    #[test]
    fn snapshot_keeps_resolved_colors_in_a_reset_row_after_growing() {
        let mut emulator = emulator();
        emulator.advance(b"\x1b[44m\x1b[2J\x1b[0m\x1b]10;#ab12cd\x07\x1b]11;#fe9021\x07");
        emulator.resize(TermSize::new(30, 4, 8, 16));
        let frame = frame(&emulator);

        assert!(
            frame.row(2)[..20]
                .iter()
                .all(|cell| cell.bg == Color::Ansi(4))
        );
        assert!(
            frame.row(2)[20..]
                .iter()
                .all(|cell| cell.bg == Color::Rgb(Rgb::new(0xfe, 0x90, 0x21)))
        );
        assert!(
            frame
                .row(2)
                .iter()
                .all(|cell| cell.ch == ' ' && cell.fg == Color::Rgb(Rgb::new(0xab, 0x12, 0xcd)))
        );
    }

    #[test]
    fn snapshot_keeps_selection_in_blank_suffixes_and_search_on_wide_cells() {
        use crate::{SearchDirection, SearchProgress};

        let mut emulator = emulator();
        emulator.advance("🌙\r\n\r\na".as_bytes());
        emulator.start_selection(
            SelectionKind::Cells,
            CellPoint { row: 0, col: 7 },
            Side::Left,
        );
        assert!(emulator.update_selection(CellPoint { row: 2, col: 9 }, Side::Right));
        let mut scan = emulator.search("🌙", SearchDirection::Next, None).unwrap();
        let SearchProgress::Complete(result) = scan.step(&emulator, 1000) else {
            panic!("a visible wide glyph should fit the scan budget");
        };
        emulator.show_search_match(result.active.unwrap());

        let frame = frame(&emulator);
        assert!(frame.row(0)[0].wide && frame.row(0)[0].search_hit);
        assert!(frame.row(0)[1].spacer && frame.row(0)[1].search_hit);
        assert!(frame.row(0)[2..].iter().all(|cell| !cell.search_hit));
        assert!(!frame.row(0)[6].selected && frame.row(0)[7].selected);
        assert!(
            frame
                .row(1)
                .iter()
                .all(|cell| cell.ch == ' ' && cell.selected)
        );
        assert!(frame.row(2)[9].selected && !frame.row(2)[10].selected);
    }

    #[test]
    fn paint_generation_tracks_cursor_and_palette_while_queries_only_count_as_activity() {
        let mut emulator = emulator();
        emulator.advance(b"color");
        let paint = emulator.paint_generation();
        let activity = emulator.generation();
        let snapshot = frame(&emulator);
        emulator.advance(b"\x1b[6n\x1b]10;?\x07\x1b[?1004h");
        assert_eq!(emulator.paint_generation(), paint);
        assert!(emulator.generation() > activity);
        assert_eq!(frame(&emulator).cursor, snapshot.cursor);

        emulator.advance(b"\x1b[H");
        assert_ne!(emulator.paint_generation(), paint);
        assert_eq!(frame(&emulator).cursor.unwrap().col, 0);
        let paint = emulator.paint_generation();
        emulator.advance(b"\x1b]10;#ff0000\x07");
        assert_ne!(emulator.paint_generation(), paint);
        assert_eq!(
            frame(&emulator).cells[0].fg,
            Color::Rgb(Rgb::new(255, 0, 0))
        );
        let paint = emulator.paint_generation();
        emulator.advance(b"\x1b]10;#ff0000\x07");
        assert_eq!(emulator.paint_generation(), paint);
        emulator.advance(b"\x1b]110\x07");
        assert_ne!(emulator.paint_generation(), paint);
        assert_eq!(frame(&emulator).cells[0].fg, Color::Foreground);
    }

    #[test]
    fn held_updates_invalidate_paint_only_when_applied() {
        let mut emulator = emulator();
        emulator.advance(b"before");
        for end in [Some(b"\x1b[?2026l".as_slice()), None] {
            let paint = emulator.paint_generation();
            emulator.advance(b"\x1b[?2026h\x1b[H\x1b[?25l");
            assert_eq!(emulator.paint_generation(), paint);
            assert!(frame(&emulator).cursor.is_some());
            if let Some(bytes) = end {
                emulator.advance(bytes);
            } else {
                emulator.finish_sync();
            }
            assert_ne!(emulator.paint_generation(), paint);
            assert!(frame(&emulator).cursor.is_none());
            emulator.advance(b"\x1b[?25h");
        }
    }
}
