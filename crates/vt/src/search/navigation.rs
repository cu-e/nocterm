use std::collections::VecDeque;

use super::{MAX_NAVIGATION_MATCHES, SearchDirection, SearchMatch, SearchPoint, SearchResult};

/// A bounded span of a completed search, with its first and last matches for wraparound.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SearchNavigation {
    skipped: u64,
    matches: VecDeque<SearchMatch>,
    first: Option<SearchMatch>,
    last: Option<SearchMatch>,
    count: u64,
}

#[derive(Clone, Copy)]
pub(super) struct NavigationCheckpoint {
    len: usize,
    count: u64,
    last: Option<SearchMatch>,
}

impl SearchNavigation {
    pub(super) fn checkpoint(&self) -> NavigationCheckpoint {
        NavigationCheckpoint {
            len: self.matches.len(),
            count: self.count,
            last: self.last,
        }
    }

    /// Rewinds the mutable tail and drops the matches before the surviving history.
    /// A sparse navigation window may be insufficient to prove either cutoff.
    pub(super) fn resume_prefix(
        &mut self,
        checkpoint: NavigationCheckpoint,
        top: i32,
        anchor: Option<SearchPoint>,
    ) -> Option<Option<(SearchMatch, u64)>> {
        if self.skipped != 0 {
            return None;
        }
        let removed = self
            .matches
            .partition_point(|found| found.start.line < top)
            .min(checkpoint.len);
        let remaining = checkpoint.count.checked_sub(removed as u64)?;
        // A nonempty suffix needs a cached match on the surviving side of the cut.
        if remaining != 0 && removed == checkpoint.len {
            return None;
        }
        let first = (remaining != 0).then(|| self.matches[removed]);
        let selected = match anchor {
            None => first.map(|found| (found, 1)),
            Some(anchor) => self.select_in_prefix(checkpoint, removed, anchor)?,
        };
        self.matches.truncate(checkpoint.len);
        self.matches.drain(..removed);
        self.count = remaining;
        self.first = first;
        self.last = checkpoint.last.filter(|_| remaining != 0);
        Some(selected)
    }

    fn select_in_prefix(
        &self,
        checkpoint: NavigationCheckpoint,
        removed: usize,
        anchor: SearchPoint,
    ) -> Option<Option<(SearchMatch, u64)>> {
        let Some(last) = checkpoint.last.filter(|found| found.start >= anchor) else {
            return Some(None);
        };
        let index = self
            .matches
            .partition_point(|found| found.start < anchor)
            .max(removed);
        if index < checkpoint.len {
            return Some(Some((self.matches[index], (index - removed) as u64 + 1)));
        }
        // The middle of a large prefix may have no cached coordinates.
        (last.start == anchor).then_some(Some((last, checkpoint.count - removed as u64)))
    }

    pub(super) fn translate(&mut self, shift: i32) {
        if shift != 0 {
            self.first = self.first.map(|found| found.translated(shift));
            self.last = self.last.map(|found| found.translated(shift));
            for found in &mut self.matches {
                *found = found.translated(shift);
            }
        }
    }

    pub(super) fn around(ordinal: u64) -> Self {
        Self {
            skipped: ordinal.saturating_sub(MAX_NAVIGATION_MATCHES as u64 / 2 + 1),
            ..Self::default()
        }
    }

    pub(super) fn record(&mut self, found: SearchMatch) -> u64 {
        let index = self.count;
        self.count = index.saturating_add(1);
        self.first.get_or_insert(found);
        self.last = Some(found);
        if index.checked_sub(self.skipped) == Some(self.matches.len() as u64)
            && self.matches.len() < MAX_NAVIGATION_MATCHES
        {
            self.matches.push_back(found);
        }
        self.count
    }

    pub(super) fn take_for_work(&mut self) -> Self {
        Self {
            matches: std::mem::take(&mut self.matches),
            ..*self
        }
    }

    pub(super) fn count(&self) -> u64 {
        self.count
    }

    /// Looks up a one-based ordinal. A miss can still be within the exact match count.
    pub fn get(&self, ordinal: u64) -> Option<SearchMatch> {
        if ordinal == 1 {
            return self.first;
        }
        if ordinal == self.count {
            return self.last;
        }
        let index = ordinal.checked_sub(1)?.checked_sub(self.skipped)?;
        self.matches.get(usize::try_from(index).ok()?).copied()
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Summary {
    pub(super) best: Option<(SearchMatch, u64)>,
    pub(super) navigation: SearchNavigation,
}
impl Summary {
    pub(super) fn record(
        &mut self,
        found: SearchMatch,
        direction: SearchDirection,
        anchor: Option<SearchPoint>,
    ) {
        let ordinal = self.navigation.record(found);
        let eligible = anchor.is_none_or(|a| match direction {
            SearchDirection::Next => found.start > a,
            SearchDirection::Previous => found.start < a,
            SearchDirection::Stay => found.start >= a,
        });
        if eligible && (self.best.is_none() || direction == SearchDirection::Previous) {
            self.best = Some((found, ordinal));
        }
    }

    pub(super) fn take_for_work(&mut self) -> Self {
        Self {
            best: self.best,
            navigation: self.navigation.take_for_work(),
        }
    }

    pub(super) fn finish(&self, direction: SearchDirection, target: Option<u64>) -> SearchResult {
        let count = self.navigation.count();
        let endpoint = if direction == SearchDirection::Previous {
            count
        } else {
            1
        };
        let chosen = target
            .and_then(|ordinal| self.navigation.get(ordinal).map(|found| (found, ordinal)))
            .or(self.best)
            .or_else(|| self.navigation.get(endpoint).map(|found| (found, endpoint)));
        SearchResult {
            active: chosen.map(|(m, _)| m),
            ordinal: chosen.map_or(0, |(_, n)| n),
            count,
        }
    }
}
