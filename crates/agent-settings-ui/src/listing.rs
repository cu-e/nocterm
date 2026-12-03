//! The settings page's variable-height scroll and stable row focus identities.
use gpui_kit::{App, FocusHandle, ListAlignment, ListOffset, ListState, prelude::*, px};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct AgentList {
    scroll: ListState,
    header: FocusHandle,
    footer: FocusHandle,
    rows: BTreeMap<String, FocusHandle>,
}

impl AgentList {
    pub(super) fn new(cx: &mut App) -> Self {
        let header = cx.focus_handle();
        let footer = cx.focus_handle();
        let scroll = ListState::new(0, ListAlignment::Top, px(96.));
        scroll.splice_focusable(0..0, [Some(header.clone()), Some(footer.clone())]);
        Self {
            scroll,
            header,
            footer,
            rows: BTreeMap::new(),
        }
    }

    pub(super) fn scroll(&self) -> ListState {
        self.scroll.clone()
    }

    /// Match the original overflow container's line height and horizontal-wheel fallback.
    pub(super) fn wheel_scroll(&self) -> impl IntoElement + use<> {
        nocterm_ui::form::list_wheel_overlay(self.scroll.clone())
    }

    pub(super) fn focus(&self, index: usize, ids: &[String]) -> &FocusHandle {
        match index {
            0 => &self.header,
            i if i == ids.len() + 1 => &self.footer,
            i => &self.rows[&ids[i - 1]],
        }
    }

    /// Preserve stable focus handles and measured prefix/suffix rows on membership changes.
    pub(super) fn replace(
        &mut self,
        old: &[String],
        new: &[String],
        present: &BTreeSet<&str>,
        cx: &mut App,
    ) {
        let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(new[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let old_end = old.len() - suffix;
        let new_end = new.len() - suffix;
        for id in &new[prefix..new_end] {
            if !self.rows.contains_key(id) {
                self.rows.insert(id.clone(), cx.focus_handle());
            }
        }
        let changed = prefix + 1..old_end + 1;
        let anchor = self.scroll.logical_scroll_top();
        let retained_anchor = if changed.contains(&anchor.item_ix) {
            let id = &old[anchor.item_ix - 1];
            new.iter().position(|current| current == id)
        } else {
            None
        };
        self.scroll.splice_focusable(
            changed,
            new[prefix..new_end]
                .iter()
                .map(|id| Some(self.rows[id].clone())),
        );
        // The hint is only an estimate. The list replaces it with actual sizes
        // as rows are measured, including expanded fields and diagnostics.
        self.scroll.clone().with_uniform_item_height(px(48.));
        if let Some(index) = retained_anchor {
            self.scroll.scroll_to(ListOffset {
                item_ix: index + 1,
                offset_in_item: anchor.offset_in_item,
            });
        }
        self.rows.retain(|id, _| present.contains(id.as_str()));
    }

    pub(super) fn remeasure_agent(&self, id: &str, ids: &[String]) {
        if let Some(index) = ids.iter().position(|current| current == id) {
            self.scroll.remeasure_items(index + 1..index + 2);
        }
    }

    pub(super) fn remeasure(&self) {
        self.scroll.remeasure_items(0..self.scroll.item_count());
    }
}
