//! The composer: attachments, images, the message field and the controls
//! under it.
use gpui_kit::{
    Anchor, AnyElement, App, ClipboardEntry, ClipboardItem, Context, Entity, ObjectFit,
    RenderImage, SharedString, TestSupportExt as _, WeakEntity, Window,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, img,
    prelude::*,
    px,
};
use nocterm_ai::model::auth::AuthFlow;
use nocterm_ui::IconName;
use std::sync::Weak;

use super::{
    AgentPanel, MenuKind,
    widgets::{attachment_icon, menu_variant, mode_label, running_dot},
};
use crate::thread::{AgentThread, config_label};

fn codex_goal_mode_notice(thread: &AgentThread) -> bool {
    thread.document().agent_id() == "codex"
        && thread.draft_text().is_some_and(|draft| {
            nocterm_ai::commands::invocation(draft, thread.configuration().commands())
                .is_some_and(|command| command.name == "goal")
        })
}

const REMOVE_WIDTH: gpui_kit::Pixels = px(16.);

/// The preview cache remains the sole owner even while the tooltip is open.
struct ImageTip(Weak<RenderImage>);

impl Render for ImageTip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(image) = self.0.upgrade() else {
            return div();
        };
        let natural = image.size(0).map(|side| px(side.0 as f32));
        // GPUI flips tooltips across the pointer near window edges. Leave room
        // for the frame and a transparent pointer gap in either direction.
        let gap = px(8.);
        let frame = px(6.);
        let inset = (gap + frame + px(1.)) * 2. + px(1.);
        let available = window.viewport_size().map(|side| side * 0.5 - inset);
        let scale = (available.width.min(px(320.)) / natural.width)
            .min(available.height.min(px(240.)) / natural.height)
            .min(1.);
        if scale <= 0. {
            return div();
        }
        div().p(gap).child(
            div()
                .id("composer-image-preview")
                .test_support()
                .rounded(px(9.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().muted)
                .shadow_md()
                .p(frame)
                .child(
                    img(image)
                        .w(natural.width * scale)
                        .h(natural.height * scale)
                        .object_fit(ObjectFit::Contain)
                        .rounded(px(4.)),
                ),
        )
    }
}

fn image_chip(
    index: usize,
    preview: Option<Weak<RenderImage>>,
    height: gpui_kit::Pixels,
    selected: bool,
    cx: &App,
) -> impl IntoElement {
    let label = h_flex().h_full().gap_1();
    let label = match preview.and_then(|image| image.upgrade()) {
        Some(image) => {
            // An edit can put a different picture at the same document index.
            let weak = std::sync::Arc::downgrade(&image);
            label
                .id(("image-tip", image.id.0))
                .child(img(image).size_3().rounded(px(2.)))
                .child("Image")
                .tooltip(move |_, cx| cx.new(|_| ImageTip(weak.clone())).into())
                .into_any_element()
        }
        None => label
            .child(Icon::new(IconName::Image).size_3())
            .child("Image")
            .into_any_element(),
    };
    h_flex()
        .id(("composer-image", index))
        .test_support()
        .h(height)
        .gap_1()
        .pl_1()
        .rounded(px(4.))
        .bg(if selected {
            cx.theme().accent
        } else {
            cx.theme().background
        })
        .text_xs()
        .child(label)
        .child(
            h_flex()
                .id(("remove-image", index))
                .test_support()
                .cursor_pointer()
                .w(REMOVE_WIDTH)
                .h_full()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .hover(|style| style.text_color(cx.theme().foreground))
                .child(Icon::new(IconName::X).size_3()),
        )
}

/// Pasted files and images become attachments where the composer takes them; anything else
/// is text.
pub(super) fn paste(
    panel: &WeakEntity<AgentPanel>,
    clipboard: &ClipboardItem,
    cx: &mut App,
) -> bool {
    if !panel
        .upgrade()
        .is_some_and(|panel| panel.read(cx).composer_attaches(cx))
    {
        return false;
    }
    let paths = clipboard
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
            _ => None,
        })
        .flatten()
        .collect::<Vec<_>>();
    if !paths.is_empty() {
        let _ = panel.update(cx, |panel, cx| panel.attach_paths(paths, cx));
        return true;
    }
    let image = clipboard.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => Some(image.clone()),
        _ => None,
    });
    if let Some(image) = image {
        let _ = panel.update(cx, |panel, cx| panel.add_image_bytes(image.bytes, cx));
        return true;
    }
    false
}

pub(super) struct ComposerRenderer;
impl ComposerRenderer {
    /// Removable chips for the attached terminals, servers and files.
    pub(super) fn render_attachment_chips(
        thread: &Entity<AgentThread>,
        labels: &super::attachments::AttachmentLabels,
        cx: &mut Context<AgentPanel>,
    ) -> Option<AnyElement> {
        let servers = super::chat_servers::ChatServersRenderer::chips(thread, cx);
        let composer = thread.read(cx).composer();
        if composer.attachments().is_empty() && composer.files().is_empty() && servers.is_empty() {
            return None;
        }
        let origin = thread.entity_id();
        let mut chips = h_flex()
            .id("agent-attachment-chips")
            .test_support()
            .min_w_0()
            .gap_1()
            .flex_wrap()
            .items_start()
            .children(servers);
        for attachment in thread.read(cx).composer().attachments() {
            let value = attachment.clone();
            let label = labels.label(attachment);
            let running = labels.connected(attachment);
            chips = chips.child(
                Button::new(SharedString::from(format!("chip-{label}")))
                    .custom(menu_variant(cx))
                    .small()
                    .icon(attachment_icon(attachment))
                    .max_w_full()
                    .label(label.clone())
                    .tooltip(format!(
                        "Remove {label}{}",
                        if running { " · Running session" } else { "" }
                    ))
                    .when(running, |button| {
                        button.child(
                            running_dot(cx)
                                .id(SharedString::from(format!("attachment-connected-{label}")))
                                .test_support(),
                        )
                    })
                    .child(gpui_kit::component::Icon::new(IconName::X).xsmall())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.on_attachment_selected(origin, value.clone(), cx);
                    })),
            );
        }
        for (index, file) in thread.read(cx).composer().files().iter().enumerate() {
            let name = file.name().to_owned();
            chips = chips.child(
                Button::new(("file-chip", index))
                    .custom(menu_variant(cx))
                    .small()
                    .icon(IconName::Paperclip)
                    .max_w_full()
                    .label(name.clone())
                    .tooltip(format!("Remove {name}"))
                    .child(gpui_kit::component::Icon::new(IconName::X).xsmall())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.on_file_removed(origin, index, cx);
                    })),
            );
        }
        Some(chips.into_any_element())
    }
    /// Slash-command tokens and image chips share the native input's caret, selection
    /// and undo handling. Each preview is a handle to an already admitted thumbnail.
    pub(super) fn render_input(
        composer: &super::composer_view::ComposerView,
        previews: Vec<Option<Weak<RenderImage>>>,
        cx: &mut Context<AgentPanel>,
    ) -> AnyElement {
        let weak = cx.weak_entity();
        let command_panel = cx.weak_entity();
        let command_input = cx.weak_entity();
        let ids = composer.image_ids().to_vec();
        composer
            .textarea()
            .appearance(false)
            .bordered(false)
            .token(move |token, _, cx| {
                if super::composer_view::is_image(token.token()) {
                    let index = ids
                        .iter()
                        .position(|id| id == token.token().id())
                        .unwrap_or(ids.len());
                    let preview = previews.get(index).cloned().flatten();
                    return image_chip(
                        index,
                        preview,
                        token.line_height(),
                        token.is_selected(),
                        cx,
                    )
                    .into_any_element();
                }
                let name = token.token().id().to_string();
                let owner = command_panel.clone();
                div()
                    .id("composer-command-token")
                    .test_support()
                    .h(token.line_height())
                    .rounded(px(4.))
                    .px_1()
                    .bg(cx.theme().accent)
                    .text_color(cx.theme().accent_foreground)
                    .child(token.token().label().clone())
                    .hoverable_tooltip(move |_, cx| {
                        super::commands::tooltip(name.clone(), owner.clone(), cx)
                    })
                    .into_any_element()
            })
            .on_token_click(move |event, window, cx| {
                let _ = command_input.update(cx, |panel, cx| {
                    if super::composer_view::is_image(event.token())
                        && event.click().position().x >= event.bounds().right() - REMOVE_WIDTH
                    {
                        panel.composer.remove_image(event.token().id(), window, cx);
                    } else {
                        panel.on_command_token_clicked(event.range(), window, cx)
                    }
                });
            })
            .on_paste(move |clipboard, _, cx| paste(&weak, clipboard, cx))
            .into_any_element()
    }
    /// The session's configuration and mode pickers.
    pub(super) fn render_config_controls(
        _composer: &super::composer_view::ComposerView,
        menus: &super::menu_view::MenuView,
        thread: &Entity<AgentThread>,
        cx: &mut Context<AgentPanel>,
    ) -> AnyElement {
        let generating = thread.read(cx).session_generating();
        let mut controls = h_flex().w_full().min_w_0().gap_1().flex_wrap();
        let options = thread.read(cx).config_options();
        // Servers are attached from the attach menu, not configured here.
        for option in options
            .iter()
            .filter(|option| !super::chat_servers::is_server(option))
        {
            let id = option.id.to_string();
            controls = controls.child(super::menu::ConfigMenuRenderer::popover(
                menus,
                SharedString::from(format!("config-popover-{id}")),
                MenuKind::Config(id.clone()),
                Button::new(SharedString::from(format!("config-picker-{id}")))
                    .ghost()
                    .small()
                    .max_w_full()
                    .label(config_label(option))
                    .dropdown_caret(true)
                    .tooltip(super::commands::config_hint(option))
                    .disabled(generating),
                Anchor::BottomLeft,
                cx,
            ));
        }
        if !thread.read(cx).configuration().config_overrides_modes()
            && thread.read(cx).configuration().modes().is_some()
        {
            controls = controls.child(super::menu::ConfigMenuRenderer::popover(
                menus,
                "mode-popover",
                MenuKind::Modes,
                Button::new("mode-picker")
                    .ghost()
                    .small()
                    .max_w_full()
                    .label(mode_label(thread.read(cx).configuration()))
                    .dropdown_caret(true)
                    .disabled(generating),
                Anchor::BottomLeft,
                cx,
            ));
        }
        controls.into_any_element()
    }
    /// The attach controls, the session's options, usage and send.
    pub(super) fn render_footer(
        frame: &super::composer_frame::ComposerFrame,
        composer: &super::composer_view::ComposerView,
        menus: &super::menu_view::MenuView,
        thread: &Entity<AgentThread>,
        stop: super::composer_frame::RenderedStop,
        cx: &mut Context<AgentPanel>,
    ) -> AnyElement {
        let images = !thread.read(cx).composer().images().is_empty();
        let stops = frame.stops(composer, images, cx);
        let attach = Self::render_attach(composer, menus, thread, cx);
        let options = Self::render_config_controls(composer, menus, thread, cx);
        let usage = super::usage::UsageCard::usage_button(
            menus.is_open(&MenuKind::Usage),
            frame.usage(),
            cx,
        );
        let send = Self::send_button(
            frame.origin(),
            stops,
            frame.send_disabled(stops, composer),
            stop,
            composer.input_ticket(cx).ok(),
            cx,
        );
        h_flex()
            .gap_1()
            .children(attach)
            .child(div().flex_1().min_w_0().child(options))
            .child(usage)
            .child(send)
            .into_any_element()
    }
    /// Attach a terminal or server, and an image.
    fn render_attach(
        composer: &super::composer_view::ComposerView,
        menus: &super::menu_view::MenuView,
        thread: &Entity<AgentThread>,
        cx: &mut Context<AgentPanel>,
    ) -> [AnyElement; 2] {
        let context_tooltip = if super::chat_servers::takes_servers(thread.read(cx)) {
            "Attach servers the agent may sign in to".to_owned()
        } else {
            format!(
                "Attach terminal or server\n{} attached terminals · sent metadata {} B · terminal \
                 output {} B",
                thread.read(cx).composer().attachments().len(),
                thread.read(cx).context_bytes(),
                thread.read(cx).tool_bytes()
            )
        };
        [
            super::menu::ConfigMenuRenderer::popover(
                menus,
                "context-popover",
                MenuKind::Context,
                Button::new("agent-attach-context")
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .tooltip(context_tooltip),
                Anchor::BottomLeft,
                cx,
            )
            .into_any_element(),
            Button::new("agent-attach-files")
                .ghost()
                .small()
                .icon(IconName::Paperclip)
                .tooltip("Attach files")
                .disabled(composer.preparing())
                .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx)))
                .into_any_element(),
        ]
    }
    fn send_button(
        origin: gpui_kit::EntityId,
        stop: bool,
        disabled: bool,
        captured: super::composer_frame::RenderedStop,
        input: Option<super::composer_view::InputTicket>,
        cx: &mut Context<AgentPanel>,
    ) -> AnyElement {
        Button::new("agent-send")
            .primary()
            .small()
            .icon(if stop {
                IconName::CircleStop
            } else {
                IconName::ArrowUp
            })
            .rounded(px(999.))
            .accessibility_label(if stop {
                "Stop generation"
            } else {
                "Send message"
            })
            .flex_shrink_0()
            .tooltip(if stop { "Stop" } else { "Send" })
            .disabled(disabled || input.is_none())
            .on_click(cx.listener(move |panel, _, window, cx| {
                if input
                    .as_ref()
                    .is_none_or(|input| !panel.composer.input_current(input, cx))
                {
                    return;
                }
                if stop {
                    captured.activate(cx);
                } else {
                    panel.on_send_clicked(origin, window, cx);
                }
            }))
            .into_any_element()
    }
    /// Image preparation, restart and sign-in rows under the controls.
    pub(super) fn render_notices(
        composer: &super::composer_view::ComposerView,
        terminal: bool,
        thread: &Entity<AgentThread>,
        cx: &mut Context<AgentPanel>,
    ) -> Vec<AnyElement> {
        let origin = thread.entity_id();
        let mut notices = Vec::new();
        if composer.preparing() {
            notices.push(
                h_flex()
                    .gap_1()
                    .child(running_dot(cx))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Preparing images…"),
                    )
                    .into_any_element(),
            );
        }
        if codex_goal_mode_notice(thread.read(cx)) {
            notices.push(
                div()
                    .id("codex-goal-mode-notice")
                    .test_support()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Codex goal commands may retain the last applied permission mode. After changing mode, send a regular message before starting or resuming a goal.")
                    .into_any_element(),
            );
        }
        if thread.read(cx).ended() && !thread.read(cx).session_generating() {
            notices.push(
                Button::new("agent-restart")
                    .label("Restart chat")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.on_restart_clicked(origin, window, cx)
                    }))
                    .into_any_element(),
            );
        }
        if thread.read(cx).session_sign_in_required()
            && let Some(info) = &thread.read(cx).agent_info()
        {
            for method in &info.auth_methods {
                if matches!(method.flow, AuthFlow::TerminalSetup(_)) && !terminal {
                    continue;
                }
                let id = method.id.clone();
                notices.push(
                    Button::new(SharedString::from(format!("authenticate-{id}")))
                        .ghost()
                        .small()
                        .label(format!("Sign in: {}", method.label))
                        .disabled(thread.read(cx).session_signing_in())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.on_authenticate_clicked(origin, id.clone(), window, cx)
                        }))
                        .into_any_element(),
                );
            }
        }
        notices
    }
}

impl ComposerRenderer {
    pub(super) fn compose(
        chips: Option<AnyElement>,
        input: AnyElement,
        footer: AnyElement,
        notices: Vec<AnyElement>,
        commands: Vec<usize>,
        cx: &gpui_kit::App,
    ) -> AnyElement {
        v_flex()
            .id("agent-composer")
            .test_support()
            .when(!commands.is_empty(), |composer| {
                composer.key_context("AgentSlashCommands")
            })
            .m_3()
            .p_2()
            .gap_2()
            .min_w_0()
            .rounded(px(16.))
            .bg(cx.theme().muted)
            .border_1()
            .border_color(cx.theme().border)
            .children(chips)
            .child(input)
            .child(footer)
            .children(notices)
            .into_any_element()
    }
}
