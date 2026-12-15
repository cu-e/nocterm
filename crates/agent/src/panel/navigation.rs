//! User and response anchors stay independent of virtual row heights and tail following.
use super::AgentPanel;
use gpui_kit::{
    AnyElement, Context, EntityId, ListOffset, TestSupportExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        v_flex,
    },
    prelude::*,
    px, rems,
};
use nocterm_ai::thread::Entry;
use nocterm_ui::IconName;

#[derive(Default)]
pub(super) struct MessageNavigation {
    owner: Option<EntityId>,
    known_rows: usize,
    anchors: Vec<usize>,
    responses: Vec<usize>,
    #[cfg(test)]
    inspections: usize,
}

impl MessageNavigation {
    pub(super) fn has_rows(&self) -> bool {
        self.known_rows > 0
    }
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Inspect only appended rows and existing rows whose classification may have changed.
    pub(super) fn observe(&mut self, owner: EntityId, entries: &[Entry], dirty: &[usize]) {
        if self.owner != Some(owner) || entries.len() < self.known_rows {
            self.clear();
            self.owner = Some(owner);
        }
        let known = self.known_rows;
        for (index, entry) in entries.iter().enumerate().skip(known) {
            let (user, response) = self.classify(entry);
            if user {
                self.anchors.push(index);
            }
            if response {
                self.responses.push(index);
            }
        }
        for &index in dirty {
            if index >= known {
                continue;
            }
            let Some(entry) = entries.get(index) else {
                continue;
            };
            let (user, response) = self.classify(entry);
            Self::refresh(&mut self.anchors, index, user);
            Self::refresh(&mut self.responses, index, response);
        }
        self.known_rows = entries.len();
    }

    fn refresh(rows: &mut Vec<usize>, index: usize, present: bool) {
        match (rows.binary_search(&index), present) {
            (Ok(position), false) => {
                rows.remove(position);
            }
            (Err(position), true) => rows.insert(position, index),
            _ => {}
        }
    }

    fn classify(&mut self, entry: &Entry) -> (bool, bool) {
        #[cfg(test)]
        {
            self.inspections += 1;
        }
        (
            matches!(entry, Entry::User(_)),
            matches!(entry, Entry::Agent(_)),
        )
    }

    pub(super) fn previous_response(&self, before: usize) -> Option<usize> {
        let end = self.responses.partition_point(|&row| row < before);
        self.responses[..end].last().copied()
    }

    /// Reasoning, tool calls and attachments belong to their own turn. Never
    /// offer to copy an unrelated response while this turn is still in progress.
    pub(super) fn response_for(&self, row: usize) -> Option<usize> {
        let turn = self.anchors.partition_point(|&anchor| anchor <= row);
        let start = turn.checked_sub(1).map_or(0, |i| self.anchors[i]);
        let end = self.anchors.get(turn).copied().unwrap_or(self.known_rows);
        let next = self.responses.partition_point(|&response| response < row);
        self.responses
            .get(next)
            .copied()
            .filter(|&i| i < end)
            .or_else(|| {
                self.responses[..next]
                    .last()
                    .copied()
                    .filter(|&i| i >= start)
            })
    }

    pub(super) fn previous(&self, top: ListOffset) -> Option<usize> {
        let end = self.anchors.partition_point(|&index| {
            index < top.item_ix || (index == top.item_ix && top.offset_in_item > px(0.))
        });
        end.checked_sub(1).map(|index| self.anchors[index])
    }

    pub(super) fn first(&self, top: ListOffset) -> Option<usize> {
        (self.known_rows > 0 && (top.item_ix > 0 || top.offset_in_item > px(0.))).then_some(0)
    }
}

pub(super) struct NavigationRenderer;
impl NavigationRenderer {
    pub(super) fn render(
        messages: &super::message_list::MessageList,
        cx: &mut Context<AgentPanel>,
    ) -> Option<AnyElement> {
        let (first, previous) = messages.navigation_targets(cx)?;
        Some(
            v_flex()
                .id("agent-message-navigation")
                .test_support()
                .absolute()
                .block_mouse_except_scroll()
                .right_3()
                .bottom(rems(1.))
                .px_1()
                .py_0()
                .rounded(cx.theme().radius_full())
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(
                    Button::new("agent-first-message")
                        .ghost()
                        .small()
                        .icon(IconName::ChevronsUp)
                        .rounded(cx.theme().radius_full())
                        .tooltip("Top of chat")
                        .accessibility_label("Top of chat")
                        .disabled(first.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.jump_to_message(true, cx))),
                )
                .child(
                    Button::new("agent-previous-message")
                        .ghost()
                        .small()
                        .icon(IconName::ArrowUp)
                        .rounded(cx.theme().radius_full())
                        .tooltip("Previous user message")
                        .accessibility_label("Previous user message")
                        .disabled(previous.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.jump_to_message(false, cx))),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests;
