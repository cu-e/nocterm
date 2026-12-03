//! Row membership, range anchors and action paths shared by both Explorer panes.
use std::{cell::OnceCell, collections::BTreeSet, sync::Arc};

#[derive(Default)]
pub(super) struct RowSelection<Path> {
    selected: BTreeSet<usize>,
    anchor: Option<usize>,
    paths: OnceCell<Arc<[Path]>>,
}
impl<Path> RowSelection<Path> {
    pub(super) fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.paths.take();
    }
    pub(super) fn click(&mut self, index: usize, shift: bool, toggle: bool) {
        if shift {
            let anchor = self.anchor.unwrap_or(index);
            let count = self.selected.len();
            self.selected.extend(anchor.min(index)..=anchor.max(index));
            if self.selected.len() != count {
                self.paths.take();
            }
        } else if toggle {
            if !self.selected.insert(index) {
                self.selected.remove(&index);
            }
            self.anchor = Some(index);
            self.paths.take();
        } else {
            self.replace(index);
        }
    }
    /// A context click keeps a multi-selection when its row is already a member.
    pub(super) fn context_click(&mut self, index: usize) -> bool {
        if self.contains(index) {
            false
        } else {
            self.replace(index);
            true
        }
    }
    fn replace(&mut self, index: usize) {
        if self.selected.len() != 1 || !self.contains(index) {
            self.selected.clear();
            self.selected.insert(index);
            self.paths.take();
        }
        self.anchor = Some(index);
    }
    pub(super) fn contains(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }
    pub(super) fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }
    pub(super) fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.selected.iter().copied()
    }
    /// Discards the projection after replacing entries. Already accepted actions keep their paths.
    pub(super) fn listing_changed(&mut self) {
        self.paths.take();
    }

    /// An action on a selected row addresses the whole selection in listing order.
    /// The caller resolves paths against the same listing until `listing_changed`.
    pub(super) fn paths_for_row(
        &self,
        index: usize,
        mut path: impl FnMut(usize) -> Option<Path>,
    ) -> Arc<[Path]> {
        if self.contains(index) {
            self.paths
                .get_or_init(|| self.indices().filter_map(path).collect())
                .clone()
        } else if let Some(path) = path(index) {
            Arc::from([path])
        } else {
            Arc::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn painted_rows_share_one_materialization_of_a_large_selection() {
        let mut selection = RowSelection::default();
        selection.click(0, false, false);
        selection.click(9_999, true, false);
        let mapped = Cell::new(0);
        let map = |row| {
            mapped.set(mapped.get() + 1);
            Some(format!("/home/data/file-{row}"))
        };
        let before = selection.paths_for_row(0, map);
        for first in [0, 1_000, 3_000, 7_000, 9_950] {
            for visible in first..first + 50 {
                assert!(Arc::ptr_eq(&before, &selection.paths_for_row(visible, map)));
            }
        }
        assert_eq!(mapped.get(), 10_000);
        assert_eq!(before[0], "/home/data/file-0");
        assert_eq!(before[9_999], "/home/data/file-9999");

        let single = selection.paths_for_row(10_000, map);
        assert_eq!(&*single, &["/home/data/file-10000"]);
        assert_eq!(mapped.get(), 10_001);
    }

    #[test]
    fn listing_and_selection_changes_leave_existing_action_paths_pinned() {
        let mut selection = RowSelection::default();
        selection.click(0, false, false);
        selection.click(2, true, false);
        let before = selection.paths_for_row(0, |row| Some(format!("/before/{row}")));

        selection.listing_changed();
        let map = |row| Some(format!("/after/{row}"));
        let after = selection.paths_for_row(0, map);
        assert_eq!(&*after, &["/after/0", "/after/1", "/after/2"]);
        selection.click(1, false, true);
        assert_eq!(&*selection.paths_for_row(2, map), &["/after/0", "/after/2"]);
        assert_eq!(&*before, &["/before/0", "/before/1", "/before/2"]);
        assert_eq!(&*after, &["/after/0", "/after/1", "/after/2"]);
    }
}
