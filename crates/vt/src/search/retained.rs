//! The completed primary-history prefix and its position in later grids.
use super::{
    Cursor, SearchMatch, SearchNavigation, SearchPoint, SearchScan,
    navigation::NavigationCheckpoint,
};
use crate::Emulator;
use alacritty_terminal::grid::Dimensions as _;

// Track a bounded leading slice of the old history. A longer eviction can
// establish a fresh checkpoint with a complete scan.
const BOUNDARY_WORDS: usize = 16;
const BITS_PER_WORD: usize = u64::BITS as usize;

pub(super) enum HistoryPrefix {
    Unavailable,
    Scanning(HardCuts),
    Saved(RetainedPrefix),
}

impl HistoryPrefix {
    pub(super) fn start(top: i32, navigating: bool) -> Self {
        if top < 0 && !navigating {
            Self::Scanning(HardCuts::new(top))
        } else {
            Self::Unavailable
        }
    }

    pub(super) fn hard_break(&mut self, line: i32) {
        if let Self::Scanning(cuts) = self {
            cuts.record(line);
        }
    }

    pub(super) fn can_checkpoint(&self, cursor: Cursor) -> bool {
        match self {
            Self::Unavailable => false,
            Self::Scanning(_) => true,
            Self::Saved(prefix) => prefix.cursor.line < cursor.line,
        }
    }

    pub(super) fn checkpoint(
        &mut self,
        emulator: &Emulator,
        cursor: Cursor,
        navigation: NavigationCheckpoint,
        independent_lines: bool,
    ) {
        if let Self::Saved(prefix) = self {
            // Its positions and eviction cuts still use the original scroll origin.
            prefix.cursor = cursor;
            prefix.navigation = navigation;
        } else if let Self::Scanning(cuts) = std::mem::replace(self, Self::Unavailable)
            && let Some(prefix) =
                RetainedPrefix::capture(emulator, cursor, navigation, cuts, independent_lines)
        {
            *self = Self::Saved(prefix);
        }
    }

    pub(super) fn has_saved(&self) -> bool {
        matches!(self, Self::Saved(_))
    }
}

pub(super) struct HardCuts {
    top: i32,
    words: [u64; BOUNDARY_WORDS],
}

impl HardCuts {
    fn new(top: i32) -> Self {
        Self {
            top,
            words: [0; BOUNDARY_WORDS],
        }
    }

    fn record(&mut self, line: i32) {
        if !(self.top..0).contains(&line) {
            return;
        }
        let offset = (i64::from(line) - i64::from(self.top)) as usize;
        if let Some(word) = self.words.get_mut(offset / BITS_PER_WORD) {
            *word |= 1 << (offset % BITS_PER_WORD);
        }
    }

    fn accepts(&self, top: i32) -> bool {
        if top == self.top {
            return true;
        }
        // Boundary bit n describes the end of row n, immediately before the cut.
        let offset = i64::from(top) - i64::from(self.top) - 1;
        let Ok(offset) = usize::try_from(offset) else {
            return false;
        };
        self.words
            .get(offset / BITS_PER_WORD)
            .is_some_and(|word| word & (1 << (offset % BITS_PER_WORD)) != 0)
    }
}

pub(super) struct RetainedPrefix {
    cursor: Cursor,
    origin: HistoryOrigin,
    navigation: NavigationCheckpoint,
    cuts: HardCuts,
}

struct HistoryOrigin {
    layout: u64,
    scroll: u64,
}

impl RetainedPrefix {
    fn capture(
        emulator: &Emulator,
        cursor: Cursor,
        navigation: NavigationCheckpoint,
        cuts: HardCuts,
        independent_lines: bool,
    ) -> Option<Self> {
        let grid = emulator.search_grid();
        Some(Self {
            cursor,
            origin: HistoryOrigin {
                layout: emulator.search_history_epoch()?,
                scroll: grid.history_scroll(),
            },
            navigation,
            cuts: if independent_lines {
                cuts
            } else {
                HardCuts::new(cuts.top)
            },
        })
    }

    pub(super) fn resume(
        &mut self,
        emulator: &Emulator,
        navigation: &mut SearchNavigation,
        mut anchor: Option<SearchPoint>,
    ) -> Option<(Cursor, Option<(SearchMatch, u64)>)> {
        if Some(self.origin.layout) != emulator.search_history_epoch() {
            return None;
        }
        let grid = emulator.search_grid();
        let shift = i32::try_from(grid.history_scroll().wrapping_sub(self.origin.scroll)).ok()?;
        let top = grid.topmost_line().0.checked_add(shift)?;
        let end_line = grid.bottommost_line().0.checked_add(shift)?;
        if end_line == i32::MAX || top >= self.cursor.line || !self.cuts.accepts(top) {
            return None;
        }
        if let Some(point) = &mut anchor {
            point.line = point.line.checked_add(shift)?;
        }
        let selected = navigation.resume_prefix(self.navigation, top, anchor)?;
        self.navigation = navigation.checkpoint();
        Some((
            Cursor {
                end_line,
                shift,
                ..self.cursor
            },
            selected,
        ))
    }
}

/// A completed navigation span and, when available, the scan that can refresh it.
pub struct CompletedSearch(Completion);

enum Completion {
    Navigation {
        generation: u64,
        matches: SearchNavigation,
    },
    Retained(Box<SearchScan>),
}

impl CompletedSearch {
    pub(super) fn capture(mut scan: SearchScan) -> Option<Self> {
        scan.complete?;
        Some(Self(if scan.prefix.has_saved() {
            Completion::Retained(Box::new(scan))
        } else {
            Completion::Navigation {
                generation: scan.generation,
                matches: scan.take_navigation()?,
            }
        }))
    }

    /// Whether the completed search covers this version of its original emulator.
    pub fn is_complete_for(&self, emulator: &Emulator) -> bool {
        match &self.0 {
            Completion::Navigation { generation, .. } => {
                *generation == emulator.search_generation()
            }
            Completion::Retained(scan) => scan.is_complete_for(emulator),
        }
    }

    /// Looks up a cached ordinal in the current grid version.
    pub fn navigation_match(&self, emulator: &Emulator, ordinal: u64) -> Option<SearchMatch> {
        match &self.0 {
            Completion::Navigation {
                generation,
                matches,
            } if *generation == emulator.search_generation() => matches.get(ordinal),
            Completion::Navigation { .. } => None,
            Completion::Retained(scan) => scan.navigation_match(emulator, ordinal),
        }
    }

    /// Restarts a completed search from its retained primary history, when usable.
    pub fn into_refresh(
        self,
        emulator: &Emulator,
        anchor: Option<SearchPoint>,
    ) -> Option<SearchScan> {
        let Completion::Retained(mut scan) = self.0 else {
            return None;
        };
        scan.refresh_retained(emulator, anchor).then_some(*scan)
    }
}
