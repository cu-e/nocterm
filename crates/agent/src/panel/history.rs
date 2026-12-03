//! The chat history: search, pinned chats first, and each chat's actions —
//! rename, fork, pin and delete. A hub window lists its hub's chats here too, on their own
//! side: a switch shows either the chats of agents on this computer or those of the hub's
//! agents on the server. The chats other windows hold are listed among them, marked, with
//! no actions: opening one moves it here or brings its window forward.

use gpui_kit::{
    Anchor, App, Context, Entity, FocusHandle, ListAlignment, ListState, TestSupportExt as _,
    WeakEntity,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::Input,
        v_flex,
    },
    div, list,
    prelude::*,
    px,
};
use nocterm_agent_directory::AgentsHandle;
use nocterm_ai::agents::{AgentProfile, AvailableAgents};
use nocterm_ui::IconName;
use std::{rc::Rc, time::Duration};

use super::{
    AgentPanel,
    history_column::{HistoryColumn, HistorySide},
    widgets::{relative_prompt_time, single_line_label},
};
use crate::thread::AgentThread;
use gpui_kit::{
    EntityId, MouseButton,
    component::menu::{DropdownMenu as _, PopupMenuItem},
};

/// The order chats are listed in: pinned first, then the most recently
/// changed. `chats` holds each chat's pin and change time.
pub(super) fn order(chats: &[(bool, u64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..chats.len()).collect();
    // Stable, so chats changed in the same second keep the order they were
    // made in, newest first.
    order.reverse();
    order.sort_by_key(|&index| std::cmp::Reverse(chats[index]));
    order
}

/// What a history row shows.
struct HistoryRow {
    id: EntityId,
    title: String,
    pinned: bool,
    selected: bool,
    when: String,
    model: String,
    generating: bool,
    agent: Option<AgentProfile>,
    rename: Option<Input>,
    /// Another window holds it.
    elsewhere: bool,
}
struct HistoryRowRenderer;
impl HistoryRowRenderer {
    fn name(
        title: &str,
        input: Option<Input>,
        cx: &mut Context<AgentPanel>,
    ) -> gpui_kit::AnyElement {
        match input {
            Some(input) => div()
                .flex_1()
                .min_w_0()
                .key_context("AgentChatRename")
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_key_down(
                    cx.listener(|panel, event: &gpui_kit::KeyDownEvent, window, cx| {
                        panel.on_history_rename_key(event, window, cx)
                    }),
                )
                .child(input)
                .into_any_element(),
            None => div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(single_line_label(title))
                .into_any_element(),
        }
    }
    fn details(row: &HistoryRow, name: gpui_kit::AnyElement, cx: &gpui_kit::App) -> gpui_kit::Div {
        let icon = match (row.generating, row.elsewhere) {
            // The status is visible without driving frames in the window that only lists it.
            (true, true) => div()
                .child(
                    gpui_kit::component::Icon::new(IconName::Loader)
                        .small()
                        .text_color(cx.theme().muted_foreground),
                )
                .into_any_element(),
            (true, false) => gpui_kit::component::spinner::Spinner::new()
                .small()
                .color(cx.theme().muted_foreground)
                .into_any_element(),
            (false, _) => crate::agent_icon::agent_icon(row.agent)
                .small()
                .into_any_element(),
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_1()
                    .child(icon)
                    .when(row.pinned, |line| {
                        line.child(
                            gpui_kit::component::Icon::new(IconName::Pin)
                                .xsmall()
                                .flex_shrink_0()
                                .text_color(cx.theme().muted_foreground),
                        )
                    })
                    .child(name),
            )
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        div()
                            .id(("history-when", row.id.as_u64()))
                            .test_support()
                            .aria_label(row.when.clone())
                            .flex_shrink_0()
                            .child(row.when.clone()),
                    )
                    .child(div().flex_1())
                    .child(div().min_w_0().truncate().child(row.model.clone())),
            )
    }
    pub(super) fn render(
        mut row: HistoryRow,
        cx: &mut Context<AgentPanel>,
    ) -> gpui_kit::AnyElement {
        let id = row.id;
        let title = row.title.clone();
        let hover = cx.theme().muted.blend(cx.theme().foreground.opacity(0.04));
        let name = Self::name(&row.title, row.rename.take(), cx);
        let details = Self::details(&row, name, cx);
        let elsewhere = row.elsewhere;
        let actions = if elsewhere {
            Self::elsewhere_mark(id, row.generating, cx)
        } else {
            Self::actions(id, row.pinned, cx)
        };
        h_flex()
            .id(("history-thread", id.as_u64()))
            .test_support()
            .role(gpui_kit::Role::Button)
            .aria_label(title.clone())
            .w_full()
            .min_w_0()
            .gap_1()
            .pl_2()
            .pr_1()
            .py_1p5()
            .rounded(px(8.))
            .cursor_pointer()
            .text_sm()
            .when(row.selected, |row| row.bg(cx.theme().muted))
            .when(!row.selected, |row| row.hover(move |style| style.bg(hover)))
            .tooltip(move |_, cx| {
                cx.new(|_| gpui_kit::component::tooltip::Tooltip::new(title.clone()))
                    .into()
            })
            .on_click(cx.listener(move |panel, _, window, cx| {
                if elsewhere {
                    panel.open_from_other_window(id, window, cx);
                } else {
                    panel.on_history_selected(id, cx);
                }
            }))
            .child(details)
            .child(actions)
            .into_any_element()
    }
    /// Where the actions of a chat another window holds would be: that window has them.
    fn elsewhere_mark(id: EntityId, working: bool, cx: &App) -> gpui_kit::AnyElement {
        let tip = if working {
            "Working in another window: opens there"
        } else {
            "Open in another window: opens here"
        };
        div()
            .id(("history-elsewhere", id.as_u64()))
            .test_support()
            .aria_label(tip)
            .flex_shrink_0()
            .px_1()
            .child(
                gpui_kit::component::Icon::new(IconName::ExternalLink)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            )
            .tooltip(move |_, cx| {
                cx.new(|_| gpui_kit::component::tooltip::Tooltip::new(tip))
                    .into()
            })
            .into_any_element()
    }
    fn actions(id: EntityId, pinned: bool, cx: &mut Context<AgentPanel>) -> gpui_kit::AnyElement {
        let panel = cx.weak_entity();
        h_flex()
            .flex_shrink_0()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new(("history-actions", id.as_u64()))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Ellipsis)
                    .tooltip("Chat actions")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                        Self::menu(menu, id, pinned, panel.clone())
                    }),
            )
            .child(
                Button::new(("delete-thread", id.as_u64()))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Trash)
                    .tooltip("Delete chat")
                    .on_click(
                        cx.listener(move |panel, _, window, cx| {
                            panel.delete_thread(id, window, cx)
                        }),
                    ),
            )
            .into_any_element()
    }
    fn menu(
        menu: gpui_kit::component::menu::PopupMenu,
        id: EntityId,
        pinned: bool,
        panel: gpui_kit::WeakEntity<AgentPanel>,
    ) -> gpui_kit::component::menu::PopupMenu {
        let rename = panel.clone();
        let fork = panel.clone();
        let pin = panel.clone();
        let release = panel;
        menu.item(
            PopupMenuItem::new("Rename")
                .icon(IconName::Pencil)
                .on_click(move |_, window, cx| {
                    let _ = rename.update(cx, |panel, cx| panel.start_rename(id, window, cx));
                }),
        )
        .item(
            PopupMenuItem::new("Fork")
                .icon(IconName::GitFork)
                .on_click(move |_, window, cx| {
                    let _ = fork.update(cx, |panel, cx| panel.fork_thread(id, window, cx));
                }),
        )
        .item(
            PopupMenuItem::new("Release agent resources").on_click(move |_, _, cx| {
                let _ = release.update(cx, |panel, cx| panel.release_history_resources(id, cx));
            }),
        )
        .item(
            PopupMenuItem::new(if pinned { "Unpin" } else { "Pin" })
                .icon(if pinned {
                    IconName::PinOff
                } else {
                    IconName::Pin
                })
                .on_click(move |_, _, cx| {
                    let _ = pin.update(cx, |panel, cx| panel.set_pinned(id, !pinned, cx));
                }),
        )
    }
}

pub(super) struct HistoryProjection;

fn history_chat<'a>(thread: &Entity<AgentThread>, elsewhere: bool, cx: &'a App) -> &'a AgentThread {
    if elsewhere {
        // Cross-window history is updated by its own coalesced observation of the thread.
        thread.read_untracked(cx)
    } else {
        thread.read(cx)
    }
}

impl HistoryProjection {
    /// The chats to list, in order, matching the search, each with whether another window
    /// holds it; in a hub window only those of the side shown.
    fn listed_threads(
        chats: &crate::roster::ChatRoster,
        history: &super::history_column::HistoryColumn,
        hub_window: bool,
        cx: &App,
    ) -> Vec<(Entity<AgentThread>, bool)> {
        let side = history.side();
        let query = history.query(cx);
        let threads: Vec<(Entity<AgentThread>, bool)> = chats
            .iter()
            .map(|thread| (thread.clone(), false))
            .chain(
                history
                    .others()
                    .listed(cx)
                    .into_iter()
                    .map(|thread| (thread, true)),
            )
            .collect();
        let keys: Vec<(bool, u64)> = threads
            .iter()
            .map(|(thread, elsewhere)| {
                let document = history_chat(thread, *elsewhere, cx).document();
                (document.pinned(), document.updated())
            })
            .collect();
        order(&keys)
            .into_iter()
            .map(|index| threads[index].clone())
            .filter(|(thread, elsewhere)| {
                let thread = history_chat(thread, *elsewhere, cx);
                (!hub_window || HistorySide::of(thread.document().agent_id()) == side)
                    && (query.is_empty()
                        || thread.title().to_lowercase().contains(&query)
                        || thread.transcript().mentions(&query)
                        || history.matches(thread.document().chat_id()))
            })
            .collect()
    }
    /// What the listed rows show, so a chat's change that none of them shows (a draft
    /// keystroke, a streamed chunk) leaves the history as it is. A search matches
    /// transcripts, so while one is typed there is no stamp.
    pub(super) fn stamp(
        chats: &crate::roster::ChatRoster,
        history: &super::history_column::HistoryColumn,
        cx: &App,
    ) -> Option<u64> {
        use std::hash::{Hash as _, Hasher as _};
        if !history.query(cx).is_empty() {
            return None;
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        history.side().hash(&mut hasher);
        chats
            .current()
            .map(|current| current.entity_id())
            .hash(&mut hasher);
        let others = history.others().listed(cx);
        for (thread, elsewhere) in chats
            .iter()
            .map(|thread| (thread, false))
            .chain(others.iter().map(|thread| (thread, true)))
        {
            let chat = history_chat(thread, elsewhere, cx);
            (
                thread.entity_id(),
                chat.title(),
                chat.document().pinned(),
                chat.document().updated(),
                chat.model(),
                chat.session_generating(),
                chat.document().agent_id(),
                chat.draft_text().is_some(),
                chat.history_entries().is_empty(),
                chat.archive_summary().map(|row| row.has_content),
            )
                .hash(&mut hasher);
        }
        Some(hasher.finish())
    }
    /// The switch between the chats of this computer and those of the hub's agents.
    fn sides(side: HistorySide, cx: &mut Context<AgentPanel>) -> gpui_kit::AnyElement {
        let button = |id: &'static str, label: &'static str, shown: HistorySide| {
            Button::new(id)
                .small()
                .ghost()
                .label(label)
                .selected(side == shown)
                .on_click(cx.listener(move |panel, _, _, cx| panel.show_history_side(shown, cx)))
        };
        h_flex()
            .id("agent-history-sides")
            .test_support()
            .gap_1()
            .pb_1()
            .child(button("agent-history-local", "Local", HistorySide::Local))
            .child(button(
                "agent-history-server",
                "Server",
                HistorySide::Server,
            ))
            .into_any_element()
    }
}

struct HistoryEntry {
    id: EntityId,
    thread: WeakEntity<AgentThread>,
    elsewhere: bool,
}

pub(super) struct HistoryViewport {
    entries: Rc<Vec<HistoryEntry>>,
    scroll: ListState,
    rename: Option<(EntityId, FocusHandle)>,
    agents: Rc<AvailableAgents>,
    empty: bool,
    dirty: bool,
    query_revision: u64,
}

impl Default for HistoryViewport {
    fn default() -> Self {
        Self {
            entries: Rc::default(),
            scroll: ListState::new(0, ListAlignment::Top, px(100.)),
            rename: None,
            agents: Rc::default(),
            empty: true,
            dirty: true,
            query_revision: 0,
        }
    }
}

impl HistoryViewport {
    pub(super) fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub(super) fn needs_prepare(&self, query_revision: u64) -> bool {
        self.dirty || self.query_revision != query_revision
    }

    pub(super) fn prepare(
        &mut self,
        chats: &crate::roster::ChatRoster,
        column: &HistoryColumn,
        agents: &AgentsHandle,
        hub_window: bool,
        cx: &App,
    ) {
        let listed = HistoryProjection::listed_threads(chats, column, hub_window, cx);
        let entries: Vec<_> = listed
            .into_iter()
            .map(|(thread, elsewhere)| HistoryEntry {
                id: thread.entity_id(),
                thread: thread.downgrade(),
                elsewhere,
            })
            .collect();
        let rename = column.rename_focus(cx);
        self.sync_scroll(&entries, &rename);
        self.entries = Rc::new(entries);
        self.rename = rename;
        self.agents = Rc::new(agents.available(cx));
        self.empty = chats.is_empty() && column.others().listed(cx).is_empty();
        self.query_revision = column.query_revision(cx);
        self.dirty = false;
    }

    fn sync_scroll(&mut self, entries: &[HistoryEntry], rename: &Option<(EntityId, FocusHandle)>) {
        if self.rename == *rename
            && self
                .entries
                .iter()
                .map(|entry| entry.id)
                .eq(entries.iter().map(|entry| entry.id))
        {
            return;
        }
        let mut offset = self.scroll.logical_scroll_top();
        let focus_handle = |entry: &HistoryEntry| {
            rename
                .as_ref()
                .filter(|(id, _)| *id == entry.id)
                .map(|(_, focus)| focus.clone())
        };
        self.scroll
            .splice_focusable(0..self.entries.len(), entries.iter().map(focus_handle));
        // Let native wheel and scrollbar movements reach rows before they are measured.
        self.scroll = self.scroll.clone().with_uniform_item_height(px(60.));
        if offset.item_ix > 0 || offset.offset_in_item > px(0.) {
            if let Some(index) = self.entries.get(offset.item_ix).and_then(|entry| {
                entries
                    .iter()
                    .position(|candidate| candidate.id == entry.id)
            }) {
                offset.item_ix = index;
            } else {
                offset = gpui_kit::ListOffset {
                    item_ix: 0,
                    offset_in_item: px(0.),
                };
            }
        }
        self.scroll.scroll_to(offset);
    }
}

impl HistoryProjection {
    pub(super) fn render(
        viewport: &HistoryViewport,
        column: &HistoryColumn,
        hub_window: bool,
        now: u64,
        cx: &mut Context<AgentPanel>,
    ) -> gpui_kit::AnyElement {
        let mut history = v_flex()
            .id("agent-history-list")
            .test_support()
            .flex_1()
            .min_h_0()
            .p_2()
            .gap_1();
        if hub_window {
            history = history.child(Self::sides(column.side(), cx));
        }
        if viewport.empty {
            return history
                .child(Self::empty_label(
                    "agent-history-empty",
                    "History is empty",
                    cx,
                ))
                .into_any_element();
        }
        history = history.child(
            div().pb_1().child(
                column
                    .query_input()
                    .prefix(gpui_kit::component::Icon::new(IconName::Search).small())
                    .cleanable(true),
            ),
        );
        if viewport.entries.is_empty() {
            let empty = match (column.query(cx).is_empty(), hub_window, column.side()) {
                (false, ..) | (true, false, _) => "No chats match",
                (true, true, HistorySide::Local) => "No chats with agents on this computer",
                (true, true, HistorySide::Server) => "No chats with the server's agents",
            };
            return history
                .child(Self::empty_label("agent-history-no-match", empty, cx))
                .into_any_element();
        }
        let entries = viewport.entries.clone();
        let agents = viewport.agents.clone();
        history
            .child(
                div().relative().w_full().flex_1().min_h_0().child(
                    list(
                        viewport.scroll.clone(),
                        cx.processor(move |panel, index: usize, _, cx| {
                            let entry = &entries[index];
                            let Some(thread) = entry.thread.upgrade() else {
                                return div().into_any_element();
                            };
                            let row = Self::row(
                                &thread,
                                entry.elsewhere,
                                &panel.chats,
                                &panel.history,
                                (panel.host.agents(), &agents),
                                now,
                                cx,
                            );
                            div()
                                .w_full()
                                .pb_1()
                                .child(HistoryRowRenderer::render(row, cx))
                                .into_any_element()
                        }),
                    )
                    .absolute()
                    .inset_0(),
                ),
            )
            .into_any_element()
    }

    fn empty_label(id: &'static str, label: &'static str, cx: &App) -> gpui_kit::AnyElement {
        div()
            .id(id)
            .test_support()
            .px_1()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(label)
            .into_any_element()
    }

    fn row(
        thread: &Entity<AgentThread>,
        elsewhere: bool,
        chats: &crate::roster::ChatRoster,
        history: &super::history_column::HistoryColumn,
        (agents, available): (&AgentsHandle, &AvailableAgents),
        now: u64,
        cx: &App,
    ) -> HistoryRow {
        let id = thread.entity_id();
        let chat = history_chat(thread, elsewhere, cx);
        let when = if chat.archive_summary().is_none_or(|row| !row.has_content)
            && chat.history_entries().is_empty()
            && chat.draft_text().is_none()
        {
            "No requests yet".to_owned()
        } else {
            relative_prompt_time(Some(Duration::from_secs(
                now.saturating_sub(chat.updated_at()),
            )))
        };
        HistoryRow {
            id,
            title: chat.title().to_string(),
            pinned: chat.document().pinned(),
            selected: chats
                .current()
                .is_some_and(|current| current.entity_id() == id),
            when,
            model: chat.model().unwrap_or_default(),
            generating: chat.session_generating(),
            agent: agents.profile_in(available, chat.document().agent_id()),
            rename: history.rename_input(id),
            elsewhere,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::order;

    #[test]
    fn pinned_chats_come_first_then_the_most_recent() {
        // (pinned, updated), in the order the chats were made.
        let chats = [(false, 10), (true, 5), (false, 30), (true, 7), (false, 30)];
        assert_eq!(order(&chats), [3, 1, 4, 2, 0]);
    }
}
