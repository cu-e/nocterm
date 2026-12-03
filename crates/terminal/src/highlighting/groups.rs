//! Preparing one logical line under the same limits as the visible frame.
use super::{FRAME_BYTES, GROUP_BYTES, MAX_SPANS, Role, Span, plain, rules};
use nocterm_vt::Frame;
use std::ops::Range;

pub(super) struct Budget {
    bytes: usize,
    cells: usize,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            bytes: FRAME_BYTES,
            cells: FRAME_BYTES,
        }
    }
}

impl Budget {
    pub(super) fn has_text_space(&self) -> bool {
        self.bytes != 0
    }

    pub(super) fn spend(&mut self, group: &Group) -> bool {
        if self.bytes < group.bytes || self.cells < group.cells {
            return false;
        }
        self.bytes -= group.bytes;
        self.cells -= group.cells;
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct GroupKey {
    start: i32,
    rows: u16,
    start_complete: bool,
    end_complete: bool,
}

impl GroupKey {
    pub(super) fn for_rows(frame: &Frame, rows: &Range<u16>) -> Self {
        Self {
            start: i32::from(rows.start) - frame.display_offset as i32,
            rows: rows.end - rows.start,
            start_complete: rows.start != 0 || !frame.starts_with_continuation,
            end_complete: !wraps(frame, rows.end - 1),
        }
    }
}

pub(super) struct Group {
    spans: Vec<Span>,
    cells: usize,
    bytes: usize,
    reusable: bool,
    recognition: Option<Recognition>,
}

impl Group {
    pub(super) fn project_into(&self, spans: &mut Vec<Span>, origin: u32) -> bool {
        self.spans
            .iter()
            .all(|span| push(spans, origin + span.start, origin + span.end, span.role))
    }

    pub(super) fn is_reusable(&self) -> bool {
        self.reusable
    }
}

fn wraps(frame: &Frame, row: u16) -> bool {
    frame.wraps.get(usize::from(row)).copied().unwrap_or(false)
}

pub(super) fn next_group(frame: &Frame, start: u16) -> Range<u16> {
    let mut end = start + 1;
    while end < frame.size.rows && wraps(frame, end - 1) {
        end += 1;
    }
    start..end
}

#[derive(Default)]
pub(super) struct Scratch {
    text: String,
    positions: Vec<(usize, usize)>,
}

pub(super) fn scan(
    frame: &Frame,
    rows: Range<u16>,
    key: GroupKey,
    budget: &mut Budget,
    scratch: &mut Scratch,
    previous: Option<Group>,
) -> Option<Group> {
    let mut group = Group {
        spans: Vec::new(),
        cells: 0,
        bytes: 0,
        reusable: true,
        recognition: None,
    };
    let Scratch { text, positions } = scratch;
    text.clear();
    positions.clear();
    let cols = usize::from(frame.size.cols);
    let origin = usize::from(rows.start) * cols;
    let mut marks = frame.combining[frame.combining.partition_point(|(i, _)| *i < origin)..]
        .iter()
        .peekable();
    for row in rows {
        let cells = frame.row(row);
        budget.cells = budget.cells.checked_sub(cells.len())?;
        group.cells += cells.len();
        let end = if wraps(frame, row) {
            cells.len()
        } else {
            if frame.occupied_rows.get(usize::from(row)) == Some(&false) {
                continue;
            }
            cells
                .iter()
                .rposition(|cell| cell.ch != ' ' || cell.spacer)
                .map_or(0, |col| col + 1)
        };
        for (col, cell) in cells[..end].iter().enumerate() {
            if cell.spacer {
                continue;
            }
            let index = usize::from(row) * cols + col;
            while marks.peek().is_some_and(|(i, _)| *i < index) {
                marks.next();
            }
            let cell_marks = marks.next_if(|(i, _)| *i == index);
            let hidden = cell.style.hidden;
            let ch = if hidden || cell.ch.is_control() {
                '\0'
            } else {
                cell.ch
            };
            let marks = cell_marks
                .filter(|_| !hidden)
                .map_or("", |(_, marks)| marks.as_str());
            let len = ch.len_utf8() + marks.len();
            if len > GROUP_BYTES - text.len() {
                return Some(group);
            }
            if len > budget.bytes {
                group.reusable = false;
                return Some(group);
            }
            if plain(cell) {
                positions.push((text.len(), index));
            }
            text.push(ch);
            text.push_str(marks);
            budget.bytes -= len;
            group.bytes += len;
        }
    }
    if !positions.is_empty() {
        let cached = previous.and_then(|old| {
            let recognition = old.recognition?;
            (recognition.text.as_ref() == text).then_some((recognition, old.spans))
        });
        let (recognition, mut spans) =
            cached.unwrap_or_else(|| (Recognition::new(text, key), Vec::new()));
        spans.clear();
        recognition.project(positions, origin, &mut spans);
        group.spans = spans;
        group.recognition = Some(recognition);
    }
    Some(group)
}

struct Recognition {
    text: Box<str>,
    roles: Box<[Option<Role>]>,
}

impl Recognition {
    fn new(text: &str, key: GroupKey) -> Self {
        let tokens = rules::recognize(text, key.start_complete, key.end_complete);
        let mut roles = Vec::new();
        if !tokens.is_empty() {
            roles.resize(text.len(), None);
            for token in tokens {
                for slot in &mut roles[token.start..token.end] {
                    if slot.is_none() {
                        *slot = Some(token.role);
                    }
                }
            }
        }
        Self {
            text: text.into(),
            roles: roles.into_boxed_slice(),
        }
    }

    fn project(&self, positions: &[(usize, usize)], origin: usize, spans: &mut Vec<Span>) {
        if self.roles.is_empty() {
            return;
        }
        for &(start, index) in positions {
            if let Some(role) = self.roles[start]
                && !push(
                    spans,
                    (index - origin) as u32,
                    (index - origin + 1) as u32,
                    role,
                )
            {
                break;
            }
        }
    }
}

fn push(spans: &mut Vec<Span>, start: u32, end: u32, role: Role) -> bool {
    if let Some(last) = spans.last_mut()
        && last.end == start
        && last.role == role
    {
        last.end = end;
    } else if spans.len() < MAX_SPANS {
        spans.push(Span { start, end, role });
    } else {
        return false;
    }
    true
}
