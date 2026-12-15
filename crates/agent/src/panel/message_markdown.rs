//! Parsed Markdown of the visible chat's agent messages and reasoning, kept per row: a
//! row scrolled back into view keeps its parse, and text streamed into a row parses
//! only what was appended instead of the whole message again.
use super::{
    AgentPanel,
    message_list::MessageList,
    parts::PartKind,
    widgets::{safe_markdown, safe_markdown_extension},
};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, component::text::TextViewState};
use nocterm_ai::thread::Entry;
use std::collections::HashMap;

struct RowMarkdown {
    state: Entity<TextViewState>,
    text: String,
    source_len: Option<usize>,
    _parsed: Subscription,
}

pub(super) enum MarkdownUpdate {
    Append(String, usize),
    Full(String, usize),
}

#[derive(Default)]
pub(super) struct MessageMarkdown {
    rows: HashMap<usize, RowMarkdown>,
    generation: Option<u64>,
}
impl MessageMarkdown {
    /// The Markdown a row draws now: an agent message as revealed so far, or expanded
    /// reasoning. Other rows draw no kept Markdown.
    pub(super) fn text(
        entry: &Entry,
        row: usize,
        messages: &MessageList,
    ) -> Option<MarkdownUpdate> {
        let source = match entry {
            Entry::Agent(text) => messages.revealed_slice(row, text),
            Entry::Thought(text) if messages.expanded(row) => text,
            _ => return None,
        };
        if let Some(previous) = messages.markdown_source_len(row) {
            if previous == source.len() {
                return None;
            }
            if let Some(extension) = safe_markdown_extension(source, previous) {
                return Some(MarkdownUpdate::Append(extension, source.len()));
            }
        }
        Some(MarkdownUpdate::Full(safe_markdown(source), source.len()))
    }
    pub(super) fn source_len(&self, row: usize) -> Option<usize> {
        self.rows.get(&row)?.source_len
    }
    pub(super) fn observe_transcript(&mut self, generation: u64) -> bool {
        let previous = self.generation.replace(generation);
        let replaced = previous.is_some_and(|previous| previous != generation);
        if replaced {
            for kept in self.rows.values_mut() {
                kept.source_len = None;
            }
        }
        replaced
    }
    /// Shows `text` in the row's state, appending when it extends what the row showed.
    pub(super) fn prepare(
        &mut self,
        row: usize,
        update: MarkdownUpdate,
        menu: &super::message_menu::MessageMenu,
        cx: &mut Context<AgentPanel>,
    ) {
        let (text, source_len) = match update {
            MarkdownUpdate::Append(appended, source_len) => {
                if let Some(kept) = self.rows.get_mut(&row) {
                    kept.source_len = Some(source_len);
                    kept.state
                        .update(cx, |state, cx| state.push_str(&appended, cx));
                    kept.text.push_str(&appended);
                }
                return;
            }
            MarkdownUpdate::Full(text, source_len) => (text, source_len),
        };
        if let Some(kept) = self.rows.get_mut(&row) {
            kept.source_len = Some(source_len);
            if kept.text == text {
                return;
            }
            kept.state.update(cx, |state, cx| {
                match text.strip_prefix(kept.text.as_str()) {
                    Some(appended) => state.push_str(appended, cx),
                    None => state.set_text(&text, cx),
                }
            });
            kept.text = text;
            return;
        }
        let state = cx.new(|cx| menu.observe_links(TextViewState::markdown(&text, cx)));
        // As an element's keyed state would: a finished parse redraws the transcript.
        let parsed = cx.observe(&state, |panel, _, cx| {
            panel.layout.parts().notify(PartKind::Transcript, cx);
        });
        self.rows.insert(
            row,
            RowMarkdown {
                state,
                text,
                source_len: Some(source_len),
                _parsed: parsed,
            },
        );
    }
    pub(super) fn state(&self, row: usize) -> Option<&Entity<TextViewState>> {
        self.rows.get(&row).map(|kept| &kept.state)
    }
    /// Forgets the rows a shortened transcript no longer has.
    pub(super) fn retain(&mut self, count: usize) {
        self.rows.retain(|row, _| *row < count);
    }
    pub(super) fn clear(&mut self) {
        self.rows.clear();
        self.generation = None;
    }
}
