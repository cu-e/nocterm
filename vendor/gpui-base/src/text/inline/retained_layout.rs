// SPDX-License-Identifier: Apache-2.0

use super::InlineState;
use gpui::{SharedString, StyledText, TextRun, TextStyle};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};

/// One frame's [`StyledText`], kept for the next frame's [`super::Inline`] of the
/// same [`InlineState`].
///
/// A [`gpui::TextLayout`] remembers the size and the shaped lines of its last
/// measurement and answers a repeated measure at the same wrap width from
/// them, but a fresh `StyledText` every frame throws that away, so every
/// frame of a scroll paid for a line wrapper, a shaping-cache lookup that
/// hashes the whole paragraph, and the allocations around them for every
/// visible paragraph. Handing the same `StyledText` to the next frame makes
/// those measurements hits. A layout is only reused when the text, the runs
/// (colors, fades, fonts) and the text style (font size, line height) it was
/// shaped with are unchanged; a different wrap width misses inside
/// `TextLayout` and reshapes as before.
///
/// `StyledText` is main-thread only (an `Rc` inside), while `InlineState`
/// travels through the background parse, so the layouts live in a
/// thread-local table keyed by the state's address, with a `Weak` to tell a
/// live state from a reused address.
pub(super) struct RetainedLayout {
    pub(super) styled_text: StyledText,
    pub(super) text: SharedString,
    pub(super) runs: Vec<TextRun>,
    pub(super) text_style: TextStyle,
}

type InlineOwner = Mutex<InlineState>;

struct Entry {
    state: Weak<InlineOwner>,
    layout: RetainedLayout,
}

#[derive(Default)]
struct RetainedLayouts {
    entries: HashMap<usize, Entry>,
    inserts_until_sweep: usize,
}

thread_local! {
    static RETAINED_LAYOUTS: RefCell<RetainedLayouts> = RefCell::new(RetainedLayouts::default());
}

const RETAINED_SWEEP_AT: usize = 4096;

impl RetainedLayouts {
    fn insert(&mut self, state: &Arc<InlineOwner>, layout: RetainedLayout) {
        if self.inserts_until_sweep == 0
            && (self.entries.len() >= RETAINED_SWEEP_AT
                || self.entries.capacity() > RETAINED_SWEEP_AT * 4)
        {
            self.entries
                .retain(|_, entry| entry.state.strong_count() > 0);
            let live_budget = self.entries.len().max(RETAINED_SWEEP_AT);
            if self.entries.capacity() > live_budget.saturating_mul(4) {
                self.entries.shrink_to(live_budget);
            }
            // A sweep visits the table's buckets even if most are empty.
            self.inserts_until_sweep = self.entries.capacity().max(RETAINED_SWEEP_AT);
        }
        self.inserts_until_sweep = self.inserts_until_sweep.saturating_sub(1);
        self.entries.insert(
            state_key(state),
            Entry {
                state: Arc::downgrade(state),
                layout,
            },
        );
    }
}

fn state_key(state: &Arc<InlineOwner>) -> usize {
    Arc::as_ptr(state) as usize
}

/// Takes the layout retained for this exact state.
pub(super) fn take_retained_layout(state: &Arc<InlineOwner>) -> Option<RetainedLayout> {
    RETAINED_LAYOUTS.with(|layouts| {
        let entry = layouts.borrow_mut().entries.remove(&state_key(state))?;
        entry
            .state
            .upgrade()
            .is_some_and(|live| Arc::ptr_eq(&live, state))
            .then_some(entry.layout)
    })
}

/// An element of the same state may have handed over its layout this frame.
pub(super) fn has_retained_layout(state: &Arc<InlineOwner>) -> bool {
    RETAINED_LAYOUTS.with(|layouts| layouts.borrow().entries.contains_key(&state_key(state)))
}

pub(super) fn retain_layout(state: &Arc<InlineOwner>, layout: RetainedLayout) {
    RETAINED_LAYOUTS.with(|layouts| layouts.borrow_mut().insert(state, layout));
}

#[cfg(test)]
mod tests;
