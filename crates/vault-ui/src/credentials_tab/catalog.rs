//! The credentials tab's presentation snapshot and its filtered scroll order.
use gpui_kit::{FocusHandle, ListAlignment, ListState, px};
use nocterm_session::CredentialId;
use nocterm_vault::CredentialInfo;

pub(super) type RenameFocus = (CredentialId, FocusHandle);

struct Record {
    info: CredentialInfo,
    label: String,
    servers: Vec<String>,
}

impl Record {
    fn new(info: CredentialInfo) -> Self {
        let label = info.label.to_lowercase();
        let servers = info
            .binding
            .targets()
            .iter()
            .map(|target| target.to_string().to_lowercase())
            .collect();
        Self {
            info,
            label,
            servers,
        }
    }

    fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.label.contains(query)
            || self.servers.iter().any(|server| server.contains(query))
    }
}

pub(super) struct Catalog {
    records: Vec<Record>,
    matches: Vec<usize>,
    query: String,
    scroll: ListState,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            records: Vec::new(),
            matches: Vec::new(),
            query: String::new(),
            scroll: ListState::new(0, ListAlignment::Top, px(96.)),
        }
    }
}

impl Catalog {
    pub(super) fn replace(&mut self, records: Vec<CredentialInfo>, rename: Option<RenameFocus>) {
        let mut top = self.scroll.logical_scroll_top();
        let anchor = self.row(top.item_ix).map(|record| record.id);
        self.records = records.into_iter().map(Record::new).collect();
        self.matches.clear();
        self.matches
            .extend(matching_indices(&self.records, &self.query));
        self.reset_scroll(rename);
        if let Some(anchor) = anchor {
            top.item_ix = self.position(anchor).unwrap_or(top.item_ix);
            self.scroll.scroll_to(top);
        }
    }

    pub(super) fn search(&mut self, query: &str, rename: Option<RenameFocus>) -> bool {
        let query = query.trim().to_lowercase();
        if self.query == query {
            return false;
        }
        self.query = query;
        let matches = matching_indices(&self.records, &self.query);
        if matches.clone().eq(self.matches.iter().copied()) {
            return false;
        }
        self.matches.clear();
        self.matches.extend(matches);
        self.reset_scroll(rename);
        true
    }

    pub(super) fn clear(&mut self) {
        self.records = Vec::new();
        self.matches = Vec::new();
        self.query = String::new();
        self.scroll.reset(0);
    }

    pub(super) fn record(&self, id: CredentialId) -> Option<&CredentialInfo> {
        self.records
            .iter()
            .map(|record| &record.info)
            .find(|info| info.id == id)
    }

    pub(super) fn row(&self, index: usize) -> Option<&CredentialInfo> {
        self.matches
            .get(index)
            .map(|&index| &self.records[index].info)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub(super) fn has_matches(&self) -> bool {
        !self.matches.is_empty()
    }

    pub(super) fn scroll(&self) -> ListState {
        self.scroll.clone()
    }

    pub(super) fn remeasure(&self, id: CredentialId) {
        if let Some(index) = self.position(id) {
            self.scroll.remeasure_items(index..index + 1);
        }
    }

    pub(super) fn rename_focus(&self, id: CredentialId, focus: Option<FocusHandle>) {
        if let Some(index) = self.position(id) {
            let top = self.scroll.logical_scroll_top();
            self.scroll.splice_focusable(index..index + 1, [focus]);
            if index == top.item_ix {
                self.scroll.scroll_to(top);
            }
        }
    }

    fn position(&self, id: CredentialId) -> Option<usize> {
        self.matches
            .iter()
            .position(|&index| self.records[index].info.id == id)
    }

    fn reset_scroll(&self, rename: Option<RenameFocus>) {
        // Height hints keep offscreen rows reachable by scrolling. GPUI measures
        // actual heights as rows appear, including wrapped server buttons.
        self.scroll
            .reset_with_uniform_height(self.matches.len(), px(56.));
        if let Some((id, focus)) = rename {
            self.rename_focus(id, Some(focus));
        }
    }
}

fn matching_indices<'a>(
    records: &'a [Record],
    query: &'a str,
) -> impl Iterator<Item = usize> + Clone + 'a {
    records
        .iter()
        .enumerate()
        .filter_map(move |(index, record)| record.matches(query).then_some(index))
}
