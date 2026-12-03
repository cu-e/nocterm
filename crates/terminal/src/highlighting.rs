//! Bounded, presentation-only semantic decoration of the visible viewport.
//!
//! The emulator remains the source of truth for ANSI styles, selection, copying
//! and recording. This cache holds roles, so changing a palette needs no parsing.
use nocterm_vt::{Cell, Color, Frame, Style, TermSize};
use std::{collections::HashMap, mem};

use groups::{Budget, Group, GroupKey, Scratch};

mod groups;
mod rules;
#[cfg(test)]
mod tests;

const GROUP_BYTES: usize = 4096;
const FRAME_BYTES: usize = 64 * 1024;
const MAX_SPANS: usize = 4096;
const MAX_GROUPS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Error,
    Warning,
    Success,
    Address,
    Timestamp,
    Identifier,
    Version,
    Info,
}

impl Role {
    pub(crate) const COUNT: usize = 8;
    pub(crate) fn index(self) -> usize {
        self as usize
    }
    pub(crate) fn ansi(self) -> usize {
        match self {
            Self::Error => 1,
            Self::Warning => 3,
            Self::Success | Self::Address => 2,
            Self::Timestamp => 6,
            Self::Identifier | Self::Version => 5,
            Self::Info => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Screen {
    generation: u64,
    size: TermSize,
    alt_screen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    screen: Screen,
    display_offset: usize,
}

// u32 indices bound the retained cache to 48 KiB (4096 twelve-byte spans).
#[derive(Clone, Copy, Debug)]
struct Span {
    start: u32,
    end: u32,
    role: Role,
}

#[derive(Default)]
pub(crate) struct Highlights {
    key: Option<Key>,
    spans: Vec<Span>,
    visible_groups: HashMap<GroupKey, Group>,
    spare_groups: HashMap<GroupKey, Group>,
    #[cfg(test)]
    scans: usize,
}

pub(crate) fn plain(cell: &Cell) -> bool {
    cell.fg == Color::Foreground
        && cell.bg == Color::Background
        && cell.style == Style::default()
        && !cell.spacer
}

impl Highlights {
    #[cfg(test)]
    pub(crate) fn scan_count(&self) -> usize {
        self.scans
    }

    pub(crate) fn clear(&mut self) {
        self.key = None;
        self.spans = Vec::new();
        self.visible_groups = HashMap::new();
        self.spare_groups = HashMap::new();
    }

    pub(crate) fn update(&mut self, frame: &Frame, generation: u64, enabled: bool) {
        if !enabled {
            self.clear();
            return;
        }
        let key = Key {
            screen: Screen {
                generation,
                size: frame.size,
                alt_screen: frame.alt_screen,
            },
            display_offset: frame.display_offset,
        };
        if self.key == Some(key) {
            return;
        }
        let same_generation = self.key.is_some_and(|old| old.screen == key.screen);
        if self.key.is_none_or(|old| {
            old.screen.size != key.screen.size || old.screen.alt_screen != key.screen.alt_screen
        }) {
            self.visible_groups.clear();
        }
        self.key = Some(key);
        self.spans.clear();
        #[cfg(test)]
        {
            self.scans += 1;
        }
        self.project_groups(frame, same_generation);
    }

    fn project_groups(&mut self, frame: &Frame, same_generation: bool) {
        let mut budget = Budget::default();
        let mut scratch = Scratch::default();
        let mut start = 0;
        while start < frame.size.rows && budget.has_text_space() && self.spans.len() < MAX_SPANS {
            let rows = groups::next_group(frame, start);
            let key = GroupKey::for_rows(frame, &rows);
            let origin = u32::from(start) * u32::from(frame.size.cols);
            start = rows.end;
            let previous = self.visible_groups.remove(&key);
            let group = match previous {
                Some(group) if same_generation && budget.spend(&group) => Some(group),
                previous => groups::scan(frame, rows, key, &mut budget, &mut scratch, previous),
            };
            let Some(group) = group else {
                break;
            };
            if !group.project_into(&mut self.spans, origin) {
                break;
            }
            if group.is_reusable() && self.spare_groups.len() < MAX_GROUPS {
                self.spare_groups.insert(key, group);
            }
        }
        self.visible_groups.clear();
        mem::swap(&mut self.visible_groups, &mut self.spare_groups);
    }

    pub(crate) fn row_roles(&self, start: usize) -> RowRoles<'_> {
        let next = self
            .spans
            .partition_point(|span| span.end as usize <= start);
        RowRoles(&self.spans[next..])
    }

    #[cfg(test)]
    pub(crate) fn role_at(&self, index: usize, cell: &Cell) -> Option<Role> {
        self.row_roles(index).at(index, cell)
    }
}

pub(crate) struct RowRoles<'a>(&'a [Span]);

impl RowRoles<'_> {
    /// Read cells in increasing order so each span is visited at most once per row.
    pub(crate) fn at(&mut self, index: usize, cell: &Cell) -> Option<Role> {
        while let Some((span, rest)) = self.0.split_first() {
            if span.end as usize > index {
                break;
            }
            self.0 = rest;
        }
        self.0
            .first()
            .filter(|span| {
                span.start as usize <= index && !cell.selected && !cell.search_hit && plain(cell)
            })
            .map(|span| span.role)
    }
}
