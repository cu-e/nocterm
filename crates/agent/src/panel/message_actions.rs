//! The line under a message: copy it, fork the chat from it, and when it
//! was sent, shown while the pointer is over the message.
use gpui_kit::{
    AnyElement, ClipboardItem, Context, EntityId, SharedString, TestSupportExt as _,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div,
    prelude::*,
};
use nocterm_ai::model::content::Content;
use nocterm_ai::thread::Entry;
use nocterm_ui::IconName;

use super::{AgentPanel, message_list::ActiveListBinding};

/// The group a message row joins, so its actions show on hover.
pub(super) const MESSAGE_GROUP: &str = "agent-message-row";

pub(super) enum CopyExtent {
    UserParts(usize),
    AgentBytes(usize),
}

/// A row's copyable prefix, scoped to the transcript that drew its action.
pub(super) struct MessageCopy {
    binding: Option<ActiveListBinding>,
    generation: u64,
    index: usize,
    extent: CopyExtent,
}
impl MessageCopy {
    pub(super) fn new(
        binding: Option<ActiveListBinding>,
        generation: u64,
        index: usize,
        extent: CopyExtent,
    ) -> Self {
        Self {
            binding,
            generation,
            index,
            extent,
        }
    }

    fn copy(&self, panel: &AgentPanel, cx: &mut Context<AgentPanel>) {
        let Some(thread) = self
            .binding
            .as_ref()
            .and_then(|binding| panel.messages.thread_for(binding))
        else {
            return;
        };
        let thread = thread.read(cx);
        if thread.document().transcript_generation() != self.generation {
            return;
        }
        let Some(entry) = thread.transcript().entries.get(self.index) else {
            return;
        };
        // Agent text and user parts can append within a generation. Keep
        // the extent the button had when drawn, including unrevealed text.
        let text = match (&self.extent, entry) {
            (CopyExtent::UserParts(count), Entry::User(parts)) => {
                let Some(parts) = parts.get(..*count) else {
                    return;
                };
                parts
                    .iter()
                    .filter_map(|part| match part {
                        Content::Text(text) => Some(text.text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            (CopyExtent::AgentBytes(bytes), Entry::Agent(text)) => {
                let Some(prefix) = text.get(..*bytes) else {
                    return;
                };
                prefix.to_owned()
            }
            _ => return,
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

/// `seconds` since the epoch as local time: the clock time today, the date
/// as well on other days.
pub(super) fn sent_at(seconds: u64) -> String {
    use chrono::{Local, TimeZone as _};
    let Some(time) = Local.timestamp_opt(seconds as i64, 0).single() else {
        return String::new();
    };
    if time.date_naive() == Local::now().date_naive() {
        time.format("%H:%M").to_string()
    } else {
        time.format("%-d %b %Y, %H:%M").to_string()
    }
}

/// Markdown that shows `text` literally.
pub(super) fn escape_markdown(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_punctuation() {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    // A single newline is a soft break in Markdown; keep the user's lines.
    escaped.replace('\n', "  \n")
}

pub(super) struct MessageRowActions {
    thread: Option<EntityId>,
    copy: MessageCopy,
    time: Option<u64>,
    user: bool,
}
impl MessageRowActions {
    pub(super) fn new(
        thread: Option<EntityId>,
        copy: MessageCopy,
        time: Option<u64>,
        user: bool,
    ) -> Self {
        Self {
            thread,
            copy,
            time,
            user,
        }
    }
    pub(super) fn render(self, cx: &Context<AgentPanel>) -> AnyElement {
        let Self {
            thread,
            copy,
            time,
            user,
        } = self;
        let index = copy.index;
        let muted = cx.theme().muted_foreground;
        h_flex()
            .id(("message-actions", index))
            .test_support()
            .gap_1()
            .when(user, |row| row.flex_row_reverse())
            .opacity(0.)
            .group_hover(MESSAGE_GROUP, |row| row.opacity(1.))
            .child(
                Button::new(("copy-message", index))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Copy)
                    .tooltip("Copy")
                    .on_click(cx.listener(move |panel, _, _, cx| copy.copy(panel, cx))),
            )
            .when_some(thread, |row, thread| {
                row.child(
                    Button::new(("fork-message", index))
                        .ghost()
                        .xsmall()
                        .icon(IconName::GitFork)
                        .tooltip("Fork chat from here")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.fork_thread_at(thread, Some(index), window, cx)
                        })),
                )
            })
            .when_some(time, |row, time| {
                row.child(
                    div()
                        .px_1()
                        .text_xs()
                        .text_color(muted)
                        .child(SharedString::from(sent_at(time))),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::escape_markdown;

    #[test]
    fn escaped_text_keeps_punctuation_and_lines() {
        assert_eq!(escape_markdown("*a*\nb"), "\\*a\\*  \nb");
    }
}
