// Modified by Nocterm contributors; licensed under Apache-2.0.
use std::cmp;
use std::ops::{ControlFlow, Range};

use crate::grid::Dimensions;
use crate::index::{Column, Line, Point};
use crate::selection::{SelectionRange, SelectionType};
use crate::term::{
    Term,
    cell::{Flags, LineLength},
};

pub(super) fn selection_to_string<T>(term: &Term<T>) -> Option<String> {
    let selection = term.selection.as_ref()?;
    let SelectionRange { start, end, .. } = selection.to_range(term)?;
    match selection.ty {
        SelectionType::Block => {
            let mut text = String::new();
            for line in (start.line.0..end.line.0).map(Line::from) {
                text += line_to_string(term, line, start.column..end.column, start.column.0 != 0)
                    .trim_end();
                text.push('\n');
            }
            text += line_to_string(term, end.line, start.column..end.column, true).trim_end();
            Some(text)
        }
        SelectionType::Lines => {
            let mut text = bounds_to_string(term, start, end);
            text.push('\n');
            Some(text)
        }
        _ => Some(bounds_to_string(term, start, end)),
    }
}

pub(super) fn selection_has_text<T>(term: &Term<T>) -> bool {
    let Some(selection) = term.selection.as_ref() else {
        return false;
    };
    let Some(SelectionRange { start, end, .. }) = selection.to_range(term) else {
        return false;
    };
    match selection.ty {
        SelectionType::Lines => true,
        SelectionType::Block if start.line != end.line => true,
        SelectionType::Block => visit_line(term, end.line, start.column..end.column, true, |ch| {
            if ch.is_whitespace() {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        })
        .is_break(),
        _ => {
            // The serializer strips one trailing newline. One newline alone
            // is empty, while a second character makes the result nonempty.
            let mut one_newline = false;
            for (line, columns, last) in selection_rows(term, start, end) {
                if visit_line(term, line, columns, last, |ch| {
                    if ch != '\n' || one_newline {
                        return ControlFlow::Break(());
                    }
                    one_newline = true;
                    ControlFlow::Continue(())
                })
                .is_break()
                {
                    return true;
                }
            }
            false
        }
    }
}

pub(super) fn selection_text_prefix<T>(term: &Term<T>, max_chars: usize) -> Option<String> {
    let selection = term.selection.as_ref()?;
    let SelectionRange { start, end, .. } = selection.to_range(term)?;
    let mut prefix = String::new();
    let mut remaining = max_chars;
    if selection.ty == SelectionType::Block {
        for line in (start.line.0..=end.line.0).map(Line::from) {
            if remaining == 0 {
                break;
            }
            let final_row = line == end.line;
            let text = line_to_string(
                term,
                line,
                start.column..end.column,
                final_row || start.column.0 != 0,
            );
            for ch in text.trim_end().chars().chain((!final_row).then_some('\n')) {
                if remaining == 0 {
                    return Some(prefix);
                }
                prefix.push(ch);
                remaining -= 1;
            }
        }
        return Some(prefix);
    }

    for (line, columns, last) in selection_rows(term, start, end) {
        if visit_line(term, line, columns, last, |ch| {
            if remaining == 0 {
                return ControlFlow::Break(());
            }
            prefix.push(ch);
            remaining -= 1;
            ControlFlow::Continue(())
        })
        .is_break()
        {
            return Some(prefix);
        }
    }
    if prefix.ends_with('\n') {
        prefix.pop();
        remaining += 1;
    }
    if selection.ty == SelectionType::Lines && remaining > 0 {
        prefix.push('\n');
    }
    Some(prefix)
}

pub(super) fn bounds_to_string<T>(term: &Term<T>, start: Point, end: Point) -> String {
    let mut text = String::new();
    for (line, columns, last) in selection_rows(term, start, end) {
        let _ = visit_line(term, line, columns, last, |ch| {
            text.push(ch);
            ControlFlow::Continue(())
        });
    }
    if text.ends_with('\n') {
        text.pop();
    }
    text
}

fn selection_rows<T>(
    term: &Term<T>,
    start: Point,
    end: Point,
) -> impl Iterator<Item = (Line, Range<Column>, bool)> {
    let last_column = term.last_column();
    (start.line.0..=end.line.0).map(move |line| {
        let line = Line(line);
        let first_column = if line == start.line {
            start.column
        } else {
            Column(0)
        };
        let last = line == end.line;
        let end_column = if last { end.column } else { last_column };
        (line, first_column..end_column, last)
    })
}

fn line_to_string<T>(
    term: &Term<T>,
    line: Line,
    columns: Range<Column>,
    include_wrapped_wide: bool,
) -> String {
    let mut text = String::new();
    let _ = visit_line(term, line, columns, include_wrapped_wide, |ch| {
        text.push(ch);
        ControlFlow::Continue(())
    });
    text
}

/// Visit the same characters in both the copy and availability paths.
fn visit_line<T>(
    term: &Term<T>,
    line: Line,
    mut cols: Range<Column>,
    include_wrapped_wide: bool,
    mut visit: impl FnMut(char) -> ControlFlow<()>,
) -> ControlFlow<()> {
    let grid_line = &term.grid[line];
    let line_length = cmp::min(grid_line.line_length(), cols.end + 1);

    // Include wide char when trailing spacer is selected.
    if grid_line[cols.start]
        .flags
        .contains(Flags::WIDE_CHAR_SPACER)
    {
        cols.start -= 1;
    }

    let mut tab_mode = false;
    for column in (cols.start.0..line_length.0).map(Column::from) {
        let cell = &grid_line[column];

        // Skip over cells until next tab-stop once a tab was found.
        if tab_mode {
            if term.tabs[column] || cell.c != ' ' {
                tab_mode = false;
            } else {
                continue;
            }
        }

        if cell.c == '\t' {
            tab_mode = true;
        }

        if !cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            // Push cells primary character.
            visit(cell.c)?;

            // Push zero-width characters.
            for c in cell.zerowidth().into_iter().flatten() {
                visit(*c)?;
            }
        }
    }

    if cols.end >= term.columns() - 1
        && (line_length.0 == 0
            || !term.grid[line][line_length - 1]
                .flags
                .contains(Flags::WRAPLINE))
    {
        visit('\n')?;
    }

    // If wide char is not part of the selection, but leading spacer is, include it.
    if line_length == term.columns()
        && line_length.0 >= 2
        && grid_line[line_length - 1]
            .flags
            .contains(Flags::LEADING_WIDE_CHAR_SPACER)
        && include_wrapped_wide
    {
        visit(term.grid[line - 1i32][Column(0)].c)?;
    }

    ControlFlow::Continue(())
}
