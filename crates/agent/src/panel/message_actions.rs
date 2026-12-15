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

use super::{AgentPanel, message_list::ActiveListBinding, parts::PartKind};

/// The group a message row joins, so its actions show on hover.
pub(super) const MESSAGE_GROUP: &str = "agent-message-row";

#[derive(Clone)]
pub(super) enum CopyExtent {
    UserParts(usize),
    AgentBytes(usize),
}

/// A row's copyable prefix, scoped to the transcript that drew its action.
#[derive(Clone)]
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

    pub(super) fn copy(&self, panel: &mut AgentPanel, cx: &mut Context<AgentPanel>) -> bool {
        let Some(text) = self.text(panel, cx) else {
            return false;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if panel.messages.mark_copied(self.index, cx) {
            panel.layout.parts().notify(PartKind::Transcript, cx);
        }
        true
    }
    fn text(&self, panel: &AgentPanel, cx: &gpui_kit::App) -> Option<String> {
        let thread = panel.messages.thread_for(self.binding.as_ref()?)?;
        let thread = thread.read(cx);
        if thread.document().transcript_generation() != self.generation {
            return None;
        }
        let entry = thread.transcript().entries.get(self.index)?;
        // Agent text and user parts can append within a generation. Keep
        // the extent the button had when drawn, including unrevealed text.
        Some(match (&self.extent, entry) {
            (CopyExtent::UserParts(count), Entry::User(parts)) => parts
                .get(..*count)?
                .iter()
                .filter_map(|part| match part {
                    Content::Text(text) => Some(text.text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n"),
            (CopyExtent::AgentBytes(bytes), Entry::Agent(text)) => text.get(..*bytes)?.to_owned(),
            _ => return None,
        })
    }
}

/// `seconds` since the epoch as local time: the clock time today, the date
/// as well on other days.
pub(super) fn sent_at(seconds: u64) -> String {
    sent_at_in_zone(
        seconds,
        jiff::Timestamp::now(),
        &jiff::tz::TimeZone::system(),
    )
}

fn sent_at_in_zone(seconds: u64, now: jiff::Timestamp, zone: &jiff::tz::TimeZone) -> String {
    let Some(time) = i64::try_from(seconds)
        .ok()
        .and_then(|seconds| jiff::Timestamp::from_second(seconds).ok())
    else {
        return String::new();
    };
    let time = zone.to_datetime(time);
    if time.date() == zone.to_datetime(now).date() {
        time.strftime("%H:%M").to_string()
    } else {
        time.strftime("%-d %b %Y, %H:%M").to_string()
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
    pub(super) fn render(self, copied: bool, cx: &Context<AgentPanel>) -> AnyElement {
        let Self {
            thread,
            copy,
            time,
            user,
        } = self;
        let index = copy.index;
        let (icon, label) = if copied {
            (IconName::Check, "Copied")
        } else {
            (IconName::Copy, "Copy")
        };
        let muted = cx.theme().muted_foreground;
        h_flex()
            .id(("message-actions", index))
            .test_support()
            .gap_1()
            .when(user, |row| row.flex_row_reverse())
            .opacity(if copied { 1. } else { 0. })
            .group_hover(MESSAGE_GROUP, |row| row.opacity(1.))
            .child(
                Button::new(("copy-message", index))
                    .ghost()
                    .xsmall()
                    .icon(icon)
                    .accessibility_label(label)
                    .tooltip(label)
                    .on_click(cx.listener(move |panel, _, _, cx| {
                        copy.copy(panel, cx);
                    })),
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
    use super::{escape_markdown, sent_at_in_zone};

    #[test]
    fn message_dates_follow_the_local_day_and_historical_offset() {
        let zone = jiff::tz::TimeZone::get("America/New_York").unwrap();
        let now = "2024-03-10T12:00:00Z".parse().unwrap();
        let before: jiff::Timestamp = "2024-03-10T06:59:00Z".parse().unwrap();
        let after: jiff::Timestamp = "2024-03-10T07:01:00Z".parse().unwrap();
        let yesterday: jiff::Timestamp = "2024-03-10T04:59:00Z".parse().unwrap();
        assert_eq!(
            sent_at_in_zone(before.as_second() as u64, now, &zone),
            "01:59"
        );
        assert_eq!(
            sent_at_in_zone(after.as_second() as u64, now, &zone),
            "03:01"
        );
        assert_eq!(
            sent_at_in_zone(yesterday.as_second() as u64, now, &zone),
            "9 Mar 2024, 23:59"
        );
        assert_eq!(sent_at_in_zone(u64::MAX, now, &zone), "");
    }

    #[test]
    fn message_dates_handle_repeated_local_time_after_dst() {
        let zone = jiff::tz::TimeZone::get("America/New_York").unwrap();
        let now = "2024-11-03T12:00:00Z".parse().unwrap();
        for stamp in ["2024-11-03T05:30:00Z", "2024-11-03T06:30:00Z"] {
            let stamp: jiff::Timestamp = stamp.parse().unwrap();
            assert_eq!(
                sent_at_in_zone(stamp.as_second() as u64, now, &zone),
                "01:30"
            );
        }
    }

    #[test]
    fn escaped_text_keeps_punctuation_and_lines() {
        assert_eq!(escape_markdown("*a*\nb"), "\\*a\\*  \nb");
    }
}
