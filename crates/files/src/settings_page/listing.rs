//! Rule-index viewport; retains focusable rows without changing rule identity.
use super::Key;
use gpui_kit::{App, FocusHandle, ListAlignment, ListState, px};

pub(super) struct RuleList {
    scroll: ListState,
    header: FocusHandle,
    footer: FocusHandle,
    rows: Vec<FocusHandle>,
}

impl RuleList {
    pub(super) fn new(cx: &mut App) -> Self {
        let header = cx.focus_handle();
        let footer = cx.focus_handle();
        let scroll = ListState::new(0, ListAlignment::Top, px(96.));
        scroll.splice_focusable(0..0, [Some(header.clone()), Some(footer.clone())]);
        Self {
            scroll,
            header,
            footer,
            rows: Vec::new(),
        }
    }

    pub(super) fn replace(&mut self, count: usize, cx: &mut App) {
        let previous = self.rows.len();
        if count > previous {
            self.rows.resize_with(count, || cx.focus_handle());
            self.scroll.splice_focusable(
                previous + 1..previous + 1,
                self.rows[previous..].iter().cloned().map(Some),
            );
        } else if count < previous {
            self.rows.truncate(count);
            self.scroll.splice_focusable(count + 1..previous + 1, []);
        }
        self.scroll.clone().with_uniform_item_height(px(200.));
    }

    pub(super) fn focus(&self, index: usize) -> &FocusHandle {
        match index {
            0 => &self.header,
            i if i == self.rows.len() + 1 => &self.footer,
            i => &self.rows[i - 1],
        }
    }

    pub(super) fn scroll(&self) -> ListState {
        self.scroll.clone()
    }

    pub(super) fn remeasure(&self) {
        self.scroll.remeasure_items(0..self.scroll.item_count());
    }

    pub(super) fn remeasure_key(&self, key: Key) {
        let index = match key {
            Key::Extensions(ix) | Key::RuleProgram(ix, _) | Key::RuleArgs(ix, _) => ix + 1,
            _ => 0,
        };
        if index < self.scroll.item_count() {
            self.scroll.remeasure_items(index..index + 1);
        }
    }
}
