//! The chat transcript: messages, reasoning, tool calls and images.
use nocterm_ai::model::content::Content;
use nocterm_ai::model::tools::ToolRecord;

use gpui_kit::{
    Context, SharedString, TestSupportExt as _,
    component::{ActiveTheme as _, h_flex, v_flex},
    div, img,
    prelude::*,
    px, relative, rems,
};
use nocterm_ai::thread::Entry;
use nocterm_ui::IconName;

use super::{
    AgentPanel,
    image_chip::ImageChip,
    image_pipeline::PreviewState,
    message_actions::{
        CopyExtent, MESSAGE_GROUP, MessageCopy, MessageRowActions, escape_markdown, user_parts,
    },
    widgets::{chat_markdown, chat_markdown_in, disclosure_header, safe_markdown},
};

#[derive(Debug, thiserror::Error)]
pub(super) enum PreviewError {
    #[error("{0}")]
    Base64(#[from] base64::DecodeError),
    #[error("{0}")]
    Codec(#[from] nocterm_ai::images::ImageCodecError),
    #[error("Could not decode the preview for rendering")]
    Render(#[source] Box<dyn std::error::Error + Send + Sync>),
}
mod inline_prompt;
mod literal_viewport;
pub(super) mod tool_input;
pub(super) mod tool_output;

pub(super) struct RowPresentation {
    chat: gpui_kit::EntityId,
    binding: Option<super::message_list::ActiveListBinding>,
    generation: u64,
    index: usize,
    expanded: bool,
    live: bool,
    generating: bool,
    time: Option<u64>,
    redact: bool,
    can_fork: bool,
}
pub(super) struct EntryRenderer;
impl EntryRenderer {
    pub(super) fn image(state: Option<&PreviewState>) -> gpui_kit::AnyElement {
        match state {
            Some(PreviewState::Ready(image)) => img(image.rendered().clone())
                .max_w_full()
                .h(rems(10.))
                .into_any_element(),
            Some(PreviewState::Failed) => {
                div().child("Image could not be loaded.").into_any_element()
            }
            _ => div().child("Loading image…").into_any_element(),
        }
    }
    pub(super) fn render(
        frame: RowPresentation,
        entry: &Entry,
        messages: &super::message_list::MessageList,
        cx: &Context<AgentPanel>,
    ) -> (
        gpui_kit::AnyElement,
        Vec<super::image_pipeline::PreviewSource>,
    ) {
        let row = v_flex()
            .id(("agent-entry", frame.index))
            .w_full()
            .min_w_0()
            .gap_1()
            .px_3()
            .py_2()
            .text_sm();
        let mut pending = Vec::new();
        let row = match entry {
            Entry::User(parts) => Self::user(row, &frame, parts, messages, &mut pending, cx),
            Entry::Agent(text) => Self::agent(row, &frame, text, messages, cx),
            Entry::Thought(text) => Self::thought(row, &frame, text, messages, cx),
            Entry::Tool(call) => Self::tool(row, &frame, call, cx),
            Entry::Content(Content::Image(image)) => {
                row.child(Self::image(Self::preview(image, messages, &mut pending)))
            }
            Entry::Content(_) => row.child("Agent supplied additional content."),
        };
        let row = messages.menu().row(row, frame.index);
        (row.test_support().into_any_element(), pending)
    }
    fn preview<'a>(
        image: &nocterm_ai::model::content::Image,
        messages: &'a super::message_list::MessageList,
        pending: &mut Vec<super::image_pipeline::PreviewSource>,
    ) -> Option<&'a PreviewState> {
        let source = super::image_pipeline::PreviewSource::Encoded(image.data.clone());
        let state = messages.preview_state(&source.key());
        if matches!(state, None | Some(PreviewState::Loading(_))) {
            pending.push(source);
        }
        state
    }
    fn user(
        mut row: gpui_kit::Stateful<gpui_kit::Div>,
        frame: &RowPresentation,
        parts: &[Content],
        messages: &super::message_list::MessageList,
        pending: &mut Vec<super::image_pipeline::PreviewSource>,
        cx: &Context<AgentPanel>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        row = row.items_end().group(MESSAGE_GROUP);
        let mut bubble = v_flex()
            .id(("agent-user-bubble", frame.index))
            .test_support()
            .min_w_0()
            .max_w(relative(0.88))
            // Stretch can rewrap inline objects at a narrower final width
            // while retaining the height measured for the wider paragraph.
            .items_start()
            .gap_1()
            .px_3()
            .py_2()
            .rounded(px(12.))
            .bg(cx.theme().muted);
        let mut files = h_flex().flex_wrap().gap_1();
        let mut has_files = false;
        let mut source = String::new();
        let mut pictures = inline_prompt::Pictures::default();
        for (part_index, (line_break, part)) in user_parts(parts).enumerate() {
            match part {
                Content::Text(content) => {
                    if line_break {
                        source.push_str("  \n");
                    }
                    escape_markdown(&mut source, &content.text);
                }
                Content::Image(image) => {
                    let state = Self::preview(image, messages, pending);
                    pictures.push(
                        &mut source,
                        part_index,
                        inline_prompt::Picture::Chip(ImageChip::from_preview(state)),
                    );
                }
                Content::ResourceReference(link) if nocterm_ai::images::is_picture(part) => {
                    pictures.push(
                        &mut source,
                        part_index,
                        inline_prompt::Picture::Reference(link.name.clone()),
                    );
                }
                Content::ResourceReference(link) => {
                    has_files = true;
                    files = files.child(Self::file(&link.name, IconName::Paperclip, cx));
                }
                _ => {}
            }
        }
        if !source.is_empty() {
            let text = chat_markdown(("user-text", frame.index), source);
            bubble = bubble.child(pictures.embed(text));
        }
        if has_files {
            bubble = bubble.child(files);
        }
        row.child(bubble).child(frame.actions(
            CopyExtent::UserParts(parts.len()),
            true,
            messages,
            cx,
        ))
    }
    /// A file the message carried: its name beside a paperclip.
    fn file(name: &str, icon: IconName, cx: &gpui_kit::App) -> gpui_kit::Div {
        h_flex()
            .gap_1()
            .px_1p5()
            .py_0p5()
            .rounded(px(6.))
            .border_1()
            .border_color(cx.theme().border)
            .text_xs()
            .child(
                gpui_kit::component::Icon::new(icon)
                    .size_3()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(div().min_w_0().truncate().child(name.to_owned()))
    }
    fn agent(
        mut row: gpui_kit::Stateful<gpui_kit::Div>,
        frame: &RowPresentation,
        text: &str,
        messages: &super::message_list::MessageList,
        cx: &Context<AgentPanel>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let markdown = match messages.markdown(frame.index) {
            Some(state) => chat_markdown_in(state),
            None => chat_markdown(
                ("agent-message", frame.index),
                safe_markdown(&messages.revealed_text(frame.index, text)),
            ),
        };
        row = row
            .group(MESSAGE_GROUP)
            .child(markdown.stream_fade(frame.generating || messages.revealing()));
        if !frame.live {
            row = row.child(frame.actions(CopyExtent::AgentBytes(text.len()), false, messages, cx));
        }
        row
    }
    fn thought(
        mut row: gpui_kit::Stateful<gpui_kit::Div>,
        frame: &RowPresentation,
        text: &str,
        messages: &super::message_list::MessageList,
        cx: &Context<AgentPanel>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let index = frame.index;
        let binding = frame.binding.clone();
        let label = if frame.live {
            text.lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("Thinking…")
                .chars()
                .take(100)
                .collect()
        } else {
            "Reasoning".into()
        };
        row = row.text_color(cx.theme().muted_foreground).child(
            disclosure_header(
                ("thought", index),
                (
                    SharedString::from(format!("live-thought-{}", frame.chat)),
                    index,
                ),
                IconName::Brain,
                label,
                frame.live,
                frame.expanded,
                cx,
            )
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.on_message_expanded(binding.clone(), index, cx)
            })),
        );
        if frame.expanded {
            row = row.child(
                div()
                    .id(("thought-output", index))
                    .test_support()
                    .w_full()
                    .min_w_0()
                    .max_w_full()
                    .overflow_x_scroll()
                    .child(
                        match messages.markdown(index) {
                            Some(state) => chat_markdown_in(state),
                            None => chat_markdown(("thought-text", index), safe_markdown(text)),
                        }
                        .text_color(cx.theme().muted_foreground)
                        .w_full()
                        .max_w_full(),
                    ),
            );
        }
        row
    }
    fn tool(
        mut row: gpui_kit::Stateful<gpui_kit::Div>,
        frame: &RowPresentation,
        call: &ToolRecord,
        cx: &Context<AgentPanel>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let index = frame.index;
        let binding = frame.binding.clone();
        let title = nocterm_ai::tool_display::header(call);
        let title = if frame.redact {
            nocterm_ai::redact::redact(&title)
        } else {
            title
        };
        row = row.text_color(cx.theme().muted_foreground).child(
            disclosure_header(
                ("tool-call", index),
                (
                    SharedString::from(format!("live-tool-{}", frame.chat)),
                    index,
                ),
                IconName::Wrench,
                title,
                frame.live,
                frame.expanded,
                cx,
            )
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.on_message_expanded(binding.clone(), index, cx)
            })),
        );
        if frame.expanded {
            if let Some(input) = tool_input::source(call) {
                let input = if frame.redact { input.redact() } else { input };
                row = row.child(tool_input::render(index, input, cx));
            }
            if let Some(output) = tool_output::source(call, frame.redact) {
                row = row.child(tool_output::render(index, output, cx));
            }
        }
        row
    }
}

impl RowPresentation {
    pub(super) fn new(
        chat: gpui_kit::EntityId,
        binding: Option<super::message_list::ActiveListBinding>,
        generation: u64,
        index: usize,
        expanded: bool,
        live: bool,
        generating: bool,
        time: Option<u64>,
        redact: bool,
    ) -> Self {
        Self {
            chat,
            binding,
            generation,
            index,
            expanded,
            live,
            generating,
            time,
            redact,
            can_fork: false,
        }
    }
    pub(super) fn with_fork_available(mut self, available: bool) -> Self {
        self.can_fork = available;
        self
    }
    fn actions(
        &self,
        extent: CopyExtent,
        user: bool,
        messages: &super::message_list::MessageList,
        cx: &Context<AgentPanel>,
    ) -> gpui_kit::AnyElement {
        MessageRowActions::new(
            self.can_fork.then_some(self.chat),
            MessageCopy::new(self.binding.clone(), self.generation, self.index, extent),
            self.time,
            user,
        )
        .render(messages.copied(self.index), cx)
    }
}
