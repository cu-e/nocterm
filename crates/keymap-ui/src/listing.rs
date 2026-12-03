//! The page retains one binding revision and the row indices for its current query.
use gpui_kit::{App, ListAlignment, ListState, SharedString, component::input::InputState, px};
use nocterm_keymap::KeymapHandle;

use crate::rows::{Query, Row, SearchTerms, rows};

pub(super) struct Listing {
    rows: Vec<(Row, SearchTerms)>,
    matches: Vec<usize>,
    revision: Option<u64>,
    query: SharedString,
    scroll: ListState,
}

impl Default for Listing {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            matches: Vec::new(),
            revision: None,
            query: SharedString::default(),
            scroll: ListState::new(0, ListAlignment::Top, px(96.)),
        }
    }
}

impl Listing {
    pub(super) fn prepare(&mut self, keymap: &KeymapHandle, input: &InputState, cx: &App) {
        // Local edits may render before the deferred keymap observation.
        let revision = keymap.revision(cx);
        let revision_changed = self.revision != Some(revision);
        if revision_changed {
            self.rows = rows(keymap, cx)
                .into_iter()
                .map(|row| {
                    let terms = SearchTerms::new(&row);
                    (row, terms)
                })
                .collect();
            self.revision = Some(revision);
        }
        let query_changed = input.text() != self.query.as_ref();
        if !revision_changed && !query_changed {
            return;
        }

        if query_changed {
            self.query = input.value();
        }
        let matcher = Query::new(&self.query);
        let matches = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, (_, terms))| matcher.matches(terms).then_some(index))
            .collect::<Vec<_>>();
        if revision_changed || matches != self.matches {
            let offset = self.scroll.logical_scroll_top();
            self.scroll
                .reset_with_uniform_height(matches.len(), px(52.));
            if !query_changed {
                self.scroll.scroll_to(offset);
            }
            self.matches = matches;
        }
    }

    pub(super) fn scroll(&self) -> ListState {
        self.scroll.clone()
    }

    pub(super) fn row(&self, index: usize) -> &Row {
        &self.rows[self.matches[index]].0
    }

    pub(super) fn is_empty(&self) -> bool {
        self.matches.is_empty()
    }
}
