use crate::chat_host::ChatHostError;
use crate::thread::AgentThread;
use account_notice::AccountNotice;
use gpui_kit::{
    AnyElement, App, Context, Entity, EntityId, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, TestSupportExt as _, Window, component::v_flex, div, prelude::*,
};
use nocterm_ai::model::controls::ConfigCategory;
use nocterm_plugin_model::Side;
use nocterm_ui::IconName;
use nocterm_workspace::{ExpandablePanel, Panel, PanelRequest, WorkspaceEvent};

mod account_notice;
mod approvals;
mod attach;
mod attach_files;
mod attachments;
mod bindings;
mod chat;
mod chat_actions;
mod chat_servers;
pub(crate) mod commands;
mod composer;
mod composer_frame;
mod composer_renderer;
mod composer_view;
mod entries;
mod history;
mod history_column;
mod image_pipeline;
mod image_preparation;
mod images;
mod layout;
mod lifecycle;
mod local_attachment;
mod menu;
mod menu_view;
mod message_actions;
mod message_list;
mod message_markdown;
mod message_menu;
mod navigation;
mod notices;
mod other_windows;
mod parts;
mod preview_operation;
mod queue;
mod queue_image_preparation;
mod servers;
mod shell;
mod sign_in;
mod stream;
mod transcript;
mod usage;
mod widgets;

#[derive(Clone, PartialEq, Eq)]
enum MenuKind {
    Agents,
    Context,
    Config(String),
    Modes,
    /// The context usage card, over the chat rather than in a popover.
    Usage,
}

pub(crate) struct AgentPanel {
    focus: FocusHandle,
    host: crate::chat_host::ChatHost,
    chats: crate::roster::ChatRoster,
    sign_ins: sign_in::SignInCards,
    notices: notices::PanelNotices,
    _bindings: bindings::PanelBindings,
    messages: message_list::MessageList,
    composer: composer_view::ComposerView,
    history: history_column::HistoryColumn,
    layout: layout::PanelLayout,
    menus: menu_view::MenuView,
    settings: nocterm_store::SettingsHandle,
    source: nocterm_workspace::ProjectSurfaceReceipt,
}
impl EventEmitter<PanelRequest> for AgentPanel {}

#[cfg(test)]
mod tests;

impl AgentPanel {
    pub(crate) fn new(
        host: crate::chat_host::ChatHost,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let images = host.images().clone();
        let layout = host.layout().clone();
        let settings = host.settings().clone();
        let composer = composer_view::ComposerView::new(window, cx);
        let menus = menu_view::MenuView::new(composer.focus(cx), window, cx);
        let history = history_column::HistoryColumn::new(window, cx);
        let layout = layout::PanelLayout::new(layout, window, cx);
        let messages = message_list::MessageList::new(images, cx);
        let subscriptions = Self::bind_panel(&host, &settings, window, cx);
        // Whatever the panel redraws for, its cached regions redraw too; thread changes
        // and typing redraw only their regions instead of notifying the panel.
        cx.observe_self(|panel, cx| panel.layout.parts().invalidate(cx))
            .detach();
        cx.on_release(|panel, cx| panel.messages.clear_previews(cx))
            .detach();
        let panel = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = panel.update(cx, |panel, cx| panel.on_runtime_changed(window, cx));
        });
        Self {
            focus: cx.focus_handle(),
            chats: crate::roster::ChatRoster::new(host.deps().clone()),
            source: host.source(),
            host,
            notices: notices::PanelNotices::default(),
            _bindings: bindings::PanelBindings::new(subscriptions),
            sign_ins: sign_in::SignInCards::default(),
            messages,
            composer,
            history,
            layout,
            menus,
            settings,
        }
    }
    fn bind_panel(
        host: &crate::chat_host::ChatHost,
        settings: &nocterm_store::SettingsHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let panel = cx.weak_entity();
        let originating_window = window.window_handle();
        let settings = settings.observe(cx, move |cx| {
            let _ = cx.update_window(originating_window, |_, window, cx| {
                let _ = panel.update(cx, |panel, cx| panel.on_panel_settings_changed(window, cx));
            });
        });
        let workspace = host.workspace().upgrade().map(|workspace| {
            cx.subscribe_in(&workspace, window, |panel, _, event, window, cx| {
                panel.on_workspace_event(*event, window, cx);
            })
        });
        let panel = cx.weak_entity();
        let runtime = host.runtime().observe(cx, move |cx| {
            let _ = cx.update_window(originating_window, |_, window, cx| {
                let _ = panel.update(cx, |panel, cx| panel.on_runtime_changed(window, cx));
            });
        });
        let panel = cx.weak_entity();
        let holders = host.runtime().observe_holders(cx, move |event, cx| {
            let event = *event;
            let _ = cx.update_window(originating_window, |_, window, cx| {
                let _ = panel.update(cx, |panel, cx| panel.on_holder_event(event, window, cx));
            });
        });
        let hubs = host.hub_agents().map(|access| {
            let hub = access.hub().cloned();
            cx.subscribe(access.agents(), move |panel, _, event, cx| {
                panel.on_hub_agents_event(hub.as_ref(), event, cx);
            })
        });
        [
            Some(settings),
            workspace,
            Some(runtime),
            Some(holders),
            hubs,
        ]
        .into_iter()
        .flatten()
        .collect()
    }
    fn on_runtime_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let retired = self.chats.retire_stale_sources(cx);
        let removed = !retired.removed().is_empty();
        if let Some(error) = retired.into_error() {
            self.notices.set_error(Some(error.to_string()));
        }
        let deps = self.host.deps_for_source(self.source, cx);
        let account_notice = match &deps {
            Ok(_) => None,
            Err(ChatHostError::Account(error)) => AccountNotice::from_capture(error),
            Err(ChatHostError::WindowMismatch) => None,
        };
        self.notices.set_account(account_notice);
        let switched = deps
            .ok()
            .is_some_and(|deps| self.chats.switch_context(deps, cx));
        if switched || removed {
            self.composer.clear();
            self.history.switch_context(window, cx);
            self.sign_ins.clear();
            self.reset_chat_view(cx);
            self.restore_context_input(window, cx);
        }
        self.chats.release_quiet_hidden(cx);
        if !self.settings.setting::<nocterm_ai::AiSettings>(cx).enabled {
            return;
        }
        if account_notice.is_some() {
            cx.notify();
            return;
        }
        self.load_history(cx);
        self.adopt_saved_chats(window, cx);
        self.refresh_other_windows(cx);
        cx.notify();
    }
    /// Asks for the history of the captured context; a failure of the account becomes the
    /// account notice, any other the error line.
    fn load_history(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.chats.host().runtime().ensure_history(cx) {
            tracing::warn!(error = %nocterm_ai::redact::redact(&format!("{error:?}")), "could not load chat history");
            match AccountNotice::from_catalog(&error) {
                Some(notice) => self.notices.set_account(Some(notice)),
                None => self.notices.set_error(Some(error.to_string())),
            }
        }
    }
    fn select_context(
        &mut self,
        source: nocterm_workspace::ProjectSurfaceReceipt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if source == self.source {
            return;
        }
        let deps = match self.host.deps_for_source(source, cx) {
            Ok(deps) => deps,
            Err(error) => {
                match &error {
                    ChatHostError::Account(cause) => match AccountNotice::from_capture(cause) {
                        Some(notice) => self.notices.set_account(Some(notice)),
                        None => self.notices.set_error(Some(error.to_string())),
                    },
                    ChatHostError::WindowMismatch => {
                        self.notices.set_error(Some(error.to_string()));
                    }
                }
                cx.notify();
                return;
            }
        };
        self.notices.set_account(None);
        self.leave_composer(cx);
        self.chats.switch_context(deps, cx);
        self.source = source;
        self.composer.clear();
        self.history.switch_context(window, cx);
        self.sign_ins.clear();
        self.notices.set_error(None);
        self.reset_chat_view(cx);
        self.restore_context_input(window, cx);
        self.load_history(cx);
        self.adopt_saved_chats(window, cx);
        self.refresh_other_windows(cx);
        self.sync_approval_attention(window, cx);
        cx.notify();
    }
    fn restore_context_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(thread) = self.current() {
            let binding = self.composer.bind_loading(thread.entity_id(), cx);
            let archived = thread.read(cx).is_archived();
            let draft = thread.read(cx).draft_text().unwrap_or_default().to_owned();
            let images = thread.read(cx).composer().images().len();
            self.composer
                .finish_loading(&binding, draft, images, archived, window, cx);
        } else {
            self.composer.set_text("", window, cx);
        }
    }
    fn on_workspace_event(
        &mut self,
        event: WorkspaceEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event == WorkspaceEvent::ContextChanged {
            // This synchronous committed event captures the original source once.
            // Async history/runtime callbacks never consult current UI selection.
            if let Some(workspace) = self.host.workspace().upgrade() {
                let source = workspace.read(cx).context_source(cx);
                self.select_context(source, window, cx);
            }
        }
        if event == WorkspaceEvent::PanelVisibilityChanged {
            let visible = self.history_is_visible(cx);
            self.history.set_visible(visible, cx);
            if !self
                .host
                .workspace()
                .upgrade()
                .is_some_and(|workspace| workspace.read(cx).panel_is_open(&crate::plugin::CHATS.id))
            {
                self.sync_composer_draft(cx);
                if let Some(thread) = self.current() {
                    thread.update(cx, |thread, cx| thread.flush_draft(cx));
                }
            }
            self.sync_approval_attention(window, cx);
        }
        cx.notify();
    }
    fn on_panel_settings_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = self.settings.setting::<nocterm_ai::AiSettings>(cx).enabled;
        if !enabled {
            self.clear_chats(window, cx);
        }
        let workspace = self.host.workspace().clone();
        window.defer(cx, move |window, cx| {
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.set_panel_available(&crate::plugin::CHATS.id, enabled, window, cx)
            });
        });
        cx.notify();
    }
    fn on_history_clock_tick(
        &mut self,
        ticket: &history_column::HistoryClockTicket,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.history.clock_current(ticket) {
            return false;
        }
        if !self.history_is_visible(cx) {
            self.history.stop_clock(ticket);
            return false;
        }
        cx.notify();
        true
    }
    fn history_is_visible(&self, cx: &App) -> bool {
        self.layout.history()
            && (!self.chats.is_empty() || !self.history.others().listed(cx).is_empty())
            && self
                .host
                .workspace()
                .upgrade()
                .is_some_and(|workspace| workspace.read(cx).panel_is_open(&crate::plugin::CHATS.id))
    }
    fn on_history_split_settling(
        &mut self,
        slot: usize,
        ticket: &std::sync::Arc<()>,
        cx: &mut Context<Self>,
    ) {
        if self.history_is_visible(cx) && self.layout.settling_current(slot, ticket) {
            cx.notify();
        }
    }
    fn on_history_split_resized(
        &mut self,
        _index: usize,
        size: gpui_kit::Pixels,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) = self.layout.on_split_resized(size, cx) {
            self.notices.set_error(Some(error.to_string()));
            cx.notify();
        }
    }
    fn on_shared_history_width_changed(
        &mut self,
        value: Option<gpui_kit::Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.layout.on_shared_width_changed(value, cx) {
            cx.notify();
        }
    }
    pub(crate) fn current(&self) -> Option<Entity<AgentThread>> {
        self.chats.current()
    }
    /// The hub's agents or chats changed: a hub window lists the hub's chats again and offers
    /// the agents it lists now.
    fn on_hub_agents_event(
        &mut self,
        window_hub: Option<&nocterm_hubs_model::HubId>,
        event: &nocterm_hub_agents::HubAgentsEvent,
        cx: &mut Context<Self>,
    ) {
        use nocterm_hub_agents::HubAgentsEvent;
        let result = match event {
            HubAgentsEvent::ChatsChanged(hub) if Some(hub) == window_hub => {
                self.host.runtime().history_changed(cx)
            }
            HubAgentsEvent::ChatCatalogPublished(hub) if Some(hub) == window_hub => {
                self.host.runtime().history_cache_changed(cx)
            }
            HubAgentsEvent::Changed(hub) if Some(hub) == window_hub => {
                cx.notify();
                return;
            }
            _ => return,
        };
        if let Err(error) = result {
            tracing::debug!(%error, "could not update hub history");
        }
    }
    #[cfg(test)]
    pub(crate) fn chat_documents(&self) -> impl ExactSizeIterator<Item = &Entity<AgentThread>> {
        self.chats.iter()
    }
    #[cfg(test)]
    pub(crate) fn composer_text(&self, cx: &App) -> SharedString {
        self.composer.text(cx)
    }
    pub(crate) fn composer_focus(&self, cx: &App) -> FocusHandle {
        self.composer.focus(cx)
    }
    pub(crate) fn focus_composer(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.composer_focus(cx), cx);
    }
    /// The agent `NewThreadWithLastAgent` starts: the last one used, else
    /// the default, else the first enabled one.
    fn last_agent(&self, cx: &App) -> Option<String> {
        let agents = self.host.window_agents(cx);
        let known = |id: &&String| agents.get(id).is_some();
        self.host
            .runtime()
            .favorites(cx)
            .last_agent
            .as_ref()
            .filter(known)
            .or(self
                .settings
                .setting::<nocterm_ai::AiSettings>(cx)
                .default_agent
                .as_ref()
                .filter(known))
            .cloned()
            .or_else(|| agents.iter().next().map(|agent| agent.id().to_owned()))
    }
    pub(super) fn set_history(&mut self, open: bool, cx: &mut Context<Self>) {
        let chat = self.current().is_some();
        if let Some(width) = self.layout.set_history(open, chat, cx) {
            cx.emit(PanelRequest::Widen(width));
        }
        if !open && chat {
            self.notices.cancel_redraw();
        }
        cx.notify();
    }
    pub(super) fn render_split(
        &mut self,
        chat: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let history = self.layout.parts().history().into_any_element();
        self.layout.render_split(chat, history, window, cx)
    }
    /// Draws one region of the panel for its view in [`parts`].
    fn render_part(
        &mut self,
        kind: parts::PartKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match kind {
            parts::PartKind::Transcript => self.render_transcript_part(cx),
            parts::PartKind::Approvals => self
                .current()
                .and_then(|thread| self.render_approvals(&thread, window, cx))
                .unwrap_or_else(|| div().into_any_element()),
            parts::PartKind::Status => self
                .current()
                .and_then(|thread| self.chat_status(&thread, cx))
                .unwrap_or_else(|| div().into_any_element()),
            parts::PartKind::Footer => self.render_footer(window, cx),
            parts::PartKind::Queue => self.render_queue_part(cx),
        }
    }
    fn render_history(
        &mut self,
        viewport: &mut history::HistoryViewport,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hub_window = self
            .host
            .hub_agents()
            .is_some_and(|access| access.hub().is_some());
        if viewport.needs_prepare(self.history.query_revision(cx)) {
            let stamp = history::HistoryProjection::stamp(&self.chats, &self.history, cx);
            self.layout.parts_mut().drew_history(stamp);
            viewport.prepare(
                &self.chats,
                &self.history,
                self.host.agents(),
                hub_window,
                cx,
            );
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(history::HistoryProjection::render(
                viewport,
                &self.history,
                hub_window,
                self.host.timestamp(),
                cx,
            ))
            .into_any_element()
    }
    fn toggle_history(&mut self, cx: &mut Context<Self>) {
        self.set_history(!self.layout.history(), cx);
    }
    /// Lists the chats of `side` in the history of a hub window.
    fn show_history_side(&mut self, side: history_column::HistorySide, cx: &mut Context<Self>) {
        if self.history.show_side(side) {
            self.layout.parts().invalidate(cx);
            cx.notify();
        }
    }
    fn new_thread_with_last(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.last_agent(cx) {
            self.new_thread(id, window, cx);
        }
    }
    fn stop_generation(&mut self, cx: &mut Context<Self>) {
        if let Some(thread) = self.current() {
            thread.update(cx, |thread, cx| thread.stop(cx));
        }
    }
    fn toggle_model_picker(&mut self, cx: &mut Context<Self>) {
        if let Some(thread) = self.current()
            && let Some(option) = thread
                .read(cx)
                .config_options()
                .iter()
                .find(|option| option.category == Some(ConfigCategory::Model))
        {
            self.toggle_menu(MenuKind::Config(option.id.to_string()), cx);
        }
    }
}

impl AgentPanel {
    pub(super) fn render_menu(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.menus.current().cloned();
        let value = self.menus.query(cx);
        let query = if kind == Some(MenuKind::Context) {
            value.trim().to_lowercase()
        } else {
            value.to_lowercase()
        };
        let attachment = matches!(kind, Some(MenuKind::Context)).then(|| match self.current() {
            Some(thread) if chat_servers::takes_servers(thread.read(cx)) => {
                chat_servers::ChatServersRenderer::render_menu(&thread, &query, cx)
            }
            thread => attach::AttachmentMenuRenderer::render_attach_menu(
                thread,
                self.host.workspace().clone(),
                &query,
                cx,
            ),
        });
        let frame = menu::MenuFrame::new(
            kind,
            self.current(),
            self.menus.query_input(),
            query,
            self.host.window_agents(cx),
            self.last_agent(cx),
            self.focus.clone(),
            self.host.runtime().favorites(cx).clone(),
            attachment,
        );
        menu::ConfigMenuRenderer::render_menu(frame, window, cx)
    }
}

impl AgentPanel {
    pub(super) fn on_config_query_changed(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }
}

impl Focusable for AgentPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for AgentPanel {
    fn title(&self, cx: &App) -> SharedString {
        self.current()
            .map(|thread| thread.read(cx).title())
            .unwrap_or_else(|| "New Agent".into())
            .into()
    }
    fn icon(&self, _: &App) -> IconName {
        IconName::Bot
    }
    fn attention(&self, cx: &App) -> Option<SharedString> {
        self.chats
            .iter()
            .any(|thread| thread.read(cx).has_pending_approvals())
            .then(|| "An agent needs permission to continue.".into())
    }
}

impl ExpandablePanel for AgentPanel {
    fn set_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        self.layout.set_maximized(expanded);
        cx.notify();
    }
    fn set_side(&mut self, side: Side, cx: &mut Context<Self>) {
        self.layout.set_docked_left(side == Side::Left);
        cx.notify();
    }
}

impl Render for AgentPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.current();
        self.history.set_visible(self.history_is_visible(cx), cx);
        let agent = current.as_ref().map(|thread| {
            let id = thread.read(cx).document().agent_id();
            crate::agent_icon::agent_icon(self.host.agents().profile(id, cx))
        });
        let header = shell::ShellRenderer::header(
            agent,
            self.title(cx),
            current
                .clone()
                .map(|thread| chat_actions::ChatActions::button(thread, cx)),
            self.layout.history(),
            self.layout.maximized(),
            &self.menus,
            cx,
        );
        let mut body = shell::ShellRenderer::body(&self.focus, cx).child(header);
        body = if current.is_none() {
            body.child(self.layout.parts().history())
        } else {
            let chat = v_flex()
                .size_full()
                .min_w_0()
                .min_h_0()
                .child(self.layout.parts().transcript())
                .child(self.layout.parts().approvals())
                .child(self.layout.parts().status())
                .child(self.layout.parts().footer(self.menus.current().is_some()))
                .into_any_element();
            if self.layout.history() {
                body.child(self.render_split(chat, window, cx))
            } else {
                body.child(chat)
            }
        };
        if let Some(notice) = self.notices.account() {
            body = body.child(notice.strip(cx));
        }
        if let Some(error) = self.notices.error() {
            body = body.child(
                shell::ShellRenderer::error(error.to_owned(), cx)
                    .id("agent-error")
                    .test_support(),
            );
        }
        if let Some(error) = self.host.runtime().favorites_error(cx) {
            body = body.child(shell::ShellRenderer::error(
                format!("Favorites were not saved: {error}"),
                cx,
            ));
        }
        body
    }
}
