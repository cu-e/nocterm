//! A thread is a client of the runtime: it applies the runtime's events to itself.
use super::tools::unreachable;
use super::{AgentThread, approval_inbox::ApprovalToken, permissions::PermissionGate};
use super::{
    approval_inbox::{ToolDecision, ToolRejection},
    bound_call::BoundToolCall,
    execution::WaitSubject,
    tool_runtime::TransferAdmission,
};
use crate::runtime::SessionEvent;
use gpui::{App, Context};
use nocterm_ai::PermissionResponder;
use nocterm_ai::model::auth::ProviderPermission;
use nocterm_ai::model::ids::{PermissionOptionId, SessionId};
use nocterm_ai::model::session::{PromptOutcome, SessionNotice, SessionUpdate, StopReason};
use nocterm_ai::{
    AgentCommands, AgentInfo, BridgeCall, BridgeRejection, TerminalCall, ToolFailure,
    thread::ThreadChange,
    tool_display::{self, ToolDisplay},
};

use nocterm_workspace_ports::TerminalEntry;
use std::path::PathBuf;
use std::sync::Arc;

impl AgentThread {
    pub fn source_current(&self) -> bool {
        self.deps.runtime().check_current().is_ok()
    }
    pub(super) fn on_tool_completion(
        &mut self,
        call: BridgeCall,
        result: Result<serde_json::Value, ToolFailure>,
        cx: &mut Context<Self>,
    ) {
        self.finish(call, result);
        cx.notify();
    }

    /// Offers the agent the file tools while an attached terminal takes them.
    pub(super) fn offer_tools(&mut self, cx: &gpui::App) {
        let input = super::tool_runtime::resolution::Resolution::observe(self.deps.seat(), cx);
        let registration = self.session.registration().as_ref();
        self.tools.offer_tools(
            &input,
            self.composer.default_attachments(),
            registration,
            cx,
        );
    }

    pub fn revoke_executions(&mut self, cx: &gpui::App) {
        if !self.tools.has_active_executions() && self.tools.live_empty() {
            return;
        }
        let resolved = self.resolved(cx);
        self.tools.revoke_replaced(resolved, cx);
    }

    pub(super) fn on_execution_watch(&mut self, cx: &gpui::App) -> bool {
        if !self.deps.enabled(cx) {
            self.cancel_execution();
        } else {
            self.revoke_executions(cx);
        }
        if !self.tools.has_active_executions() {
            self.tools.finish_watch();
            false
        } else {
            true
        }
    }

    pub(super) fn cancel_execution(&mut self) {
        self.tools.cancel_execution();
    }

    pub(super) fn start_transfer(&mut self, admission: TransferAdmission, cx: &mut Context<Self>) {
        let source = self
            .resolved(cx)
            .into_iter()
            .find(|(id, _, _)| admission.reads_from(id))
            .map(|(_, entry, _)| entry);
        match self.tools.start_transfer(admission, source, cx) {
            Ok(started) => {
                let (call, id, yield_ms) = started.into_parts();
                self.start_execution_watch(cx);
                self.wait_tool(WaitSubject::transfer(&id.to_string()), yield_ms, call, cx);
            }
            Err(rejected) => {
                let (call, error) = rejected.into_parts();
                self.finish(call, Err(error));
            }
        }
    }

    pub(super) fn read_transfer(&mut self, call: BridgeCall, cx: &mut Context<Self>) {
        let TerminalCall::ReadTransfer(request) = &call.call else {
            return;
        };
        let subject = WaitSubject::transfer(&request.transfer_id);
        self.wait_tool(subject, request.yield_ms.unwrap_or(0), call, cx);
    }

    pub(super) fn cancel_transfer(&mut self, call: BridgeCall, cx: &mut Context<Self>) {
        let TerminalCall::CancelTransfer(request) = &call.call else {
            return;
        };
        let redact = self.deps.ai(cx).approval.redact_secrets;
        let result = self.tools.cancel_transfer(&request.transfer_id, redact);
        self.finish(call, result);
    }

    pub(super) fn command_payload(
        &self,
        id: &str,
        state: super::tool_runtime::CommandSnapshot,
        cx: &gpui::App,
    ) -> serde_json::Value {
        super::tool_runtime::presentation::command_payload(
            id,
            state,
            self.deps.ai(cx).approval.redact_secrets,
        )
    }

    /// Every response while the chat exists passes through its recorded result.
    pub(super) fn finish(
        &mut self,
        call: BridgeCall,
        result: Result<serde_json::Value, ToolFailure>,
    ) {
        self.tools
            .finish_display(call.display_token, result.clone());
        self.normalize_tool_displays();
        let _ = call.respond.send(result);
    }

    fn apply_tool_decision(&mut self, decision: ToolDecision, cx: &mut Context<Self>) {
        match decision {
            ToolDecision::Respond(call, reason) => {
                let error = match reason {
                    ToolRejection::Unavailable => ToolFailure::from("Chat is unavailable."),
                    ToolRejection::Denied => ToolFailure::from("User denied this request."),
                    ToolRejection::Detached => {
                        unreachable("Terminal was detached or chat is unavailable.")
                    }
                };
                self.finish(call, Err(error));
            }
            ToolDecision::Execute(call) => self.execute_tool(call, cx),
            ToolDecision::Queue => {}
            ToolDecision::Unchanged => return,
        }
        cx.notify();
    }

    pub fn approve_tool(
        &mut self,
        token: ApprovalToken,
        allow: bool,
        grant: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(call) = self.tools.approval_tool(token).cloned() else {
            return;
        };
        let gate = self.tool_gate(&call, cx);
        let decision = self.tools.approval_choose_tool(token, allow, grant, &gate);
        self.apply_tool_decision(decision, cx);
    }

    pub fn handle_tool(&mut self, mut call: BridgeCall, cx: &mut Context<Self>) {
        if !self.deps.enabled(cx)
            || !self.session.accepts_updates()
            || self.registration().as_ref().map(|value| value.id) != Some(call.registration_id)
        {
            self.finish(call, Err("Chat is unavailable.".into()));
            return;
        }
        self.notice.received_response();
        self.record_tool_display(&mut call, None, cx);
        if let Err(error) = call.call.validate() {
            self.finish(call, Err(error.into()));
            return;
        }
        let gate = self.tool_gate(&call.call, cx);
        let expected = gate.expected();
        let decision = self.tools.approval_receive_tool(
            BoundToolCall::new(call, expected).with_source(gate.source_expected()),
            &gate,
            &self.deps.ai(cx).approval,
        );
        self.apply_tool_decision(decision, cx);
    }

    fn normalize_tool_displays(&mut self) {
        let patches = self.tools.normalize_displays(self.state.entries());
        self.state.patch_tool_rows(patches, self.deps.timestamp());
    }

    pub(super) fn finalize_tool_displays(&mut self) {
        self.tools.finalize_displays(self.session.turn());
        self.normalize_tool_displays();
    }

    pub fn record_rejected_tool(&mut self, rejected: BridgeRejection, cx: &mut Context<Self>) {
        if !self.deps.enabled(cx)
            || !self.session.accepts_updates()
            || self.session.stopped()
            || self.registration().as_ref().map(|value| value.id) != Some(rejected.registration_id)
        {
            return;
        }
        let server = tool_display::bridge_server_name(rejected.registration_id);
        let mut display = ToolDisplay::requested(rejected.tool.clone(), rejected.arguments.clone());
        display.finish(Err(rejected.error.into()));
        if self.deps.ai(cx).approval.redact_secrets {
            display.redact();
        }
        self.tools
            .prepare_displays(self.session.turn(), self.state.entries().len());
        self.tools
            .record_display(server, (rejected.tool, rejected.arguments), display);
        self.normalize_tool_displays();
        cx.notify();
    }

    pub fn record_tool_display(
        &mut self,
        call: &mut BridgeCall,
        provided_entry: Option<&TerminalEntry>,
        cx: &mut Context<Self>,
    ) {
        let Some(registration) = &self.registration() else {
            return;
        };
        let server = tool_display::bridge_server_name(registration.id);
        let (tool, normalized) = tool_display::request(&call.call);
        let arguments = call.arguments.clone().unwrap_or(normalized);
        let entry = self
            .resolved(cx)
            .into_iter()
            .find(|(id, _, _)| Some(id.as_str()) == call.call.terminal_id())
            .map(|(_, entry, _)| entry);
        let input = super::tool_runtime::resolution::Resolution::observe(self.deps.seat(), cx);
        let (entry, defaults) = (
            provided_entry.or(entry.as_ref()),
            self.composer.default_attachments(),
        );
        let destination = self
            .tools
            .destination(&call.call, entry, &input, defaults, cx);
        let mut display = ToolDisplay::requested(tool.into(), arguments.clone());
        display.destination = destination.map(|text| nocterm_ai::redact::redact(&text));
        if self.deps.ai(cx).approval.redact_secrets {
            display.redact();
        }
        self.tools
            .prepare_displays(self.session.turn(), self.state.entries().len());
        call.display_token = self
            .tools
            .record_display(server, (tool.into(), arguments), display)
            .map(|id| (self.session.turn(), id));
        self.normalize_tool_displays();
        cx.notify();
    }

    pub fn apply_presented_update(
        &mut self,
        update: SessionUpdate,
    ) -> Result<ThreadChange, nocterm_ai::history::HistoryCodecError> {
        self.apply_presented_update_with_row(update)
            .map(|(change, _)| change)
    }

    fn apply_presented_update_with_row(
        &mut self,
        mut update: SessionUpdate,
    ) -> Result<(ThreadChange, Option<usize>), nocterm_ai::history::HistoryCodecError> {
        self.tools
            .prepare_displays(self.session.turn(), self.state.entries().len());
        tool_display::strip_provider_meta(&mut update);
        let tools_changed = matches!(
            &update,
            SessionUpdate::ToolCall(_) | SessionUpdate::ToolCallUpdate(_)
        );
        let change = if self.config.report_control(&update) {
            (ThreadChange::Controls, None)
        } else {
            self.state.apply_transcript(update, self.deps.timestamp())?
        };
        if tools_changed {
            let patches = self.tools.normalize_displays(self.state.entries());
            self.state.patch_tool_rows(patches, self.deps.timestamp());
        }
        Ok(change)
    }

    pub(super) fn on_prompt_completion(
        &mut self,
        authority: super::session_driver::SessionAuthority,
        result: Result<PromptOutcome, nocterm_ai::AgentError>,
        is_command: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.deps.enabled(cx) || !self.session.accepts_authority(&authority) {
            return;
        }
        let completed = matches!(
            &result,
            Ok(response) if response.stop_reason != StopReason::Cancelled
        ) && !self.session.stopped();
        if !self.session.finish_turn(authority.ticket(), completed) {
            return;
        }
        self.tools.clear_scope();
        self.cancel_pending();
        self.finalize_tool_displays();
        self.persist(cx);
        match result {
            Ok(response) => {
                if response.usage.is_some() {
                    self.state.tokens(response.usage);
                }
                self.notice.present(if self.session.stopped() {
                    "Stopped".into()
                } else {
                    format!("{:?}", response.stop_reason)
                });
                if !is_command && completed {
                    self.state.set_pending_history(false, self.deps.timestamp());
                    self.persist(cx);
                }
                self.resume_observed_turn();
                self.dispatch_next(cx);
                cx.notify();
            }
            Err(nocterm_ai::AgentError::AuthRequired(message)) => {
                self.require_authentication(&message, cx);
            }
            // Some agents answer a cancelled prompt with an error; the
            // session itself goes on.
            Err(error) if self.session.stopped() => {
                tracing::debug!(%error, "stopped prompt ended with an error");
                self.notice.present("Stopped".into());
                self.dispatch_next(cx);
                cx.notify();
            }
            Err(error) => self.fail(&error.to_string(), cx),
        }
    }

    /// The chat's connection stopped. With AI turned off, the chat also
    /// forgets its transcript and what was attached.
    pub fn connection_stopped(&mut self, message: &str, cx: &mut Context<Self>) {
        self.fail(message, cx);
        self.clear_settled_disabled_document(cx);
    }

    /// Applies one notification from the chat's connection. Notifications
    /// for other sessions sharing the connection are ignored.
    pub fn session_update(&mut self, notification: &SessionNotice, cx: &mut Context<Self>) {
        if self.session.opening() && self.session().is_none() {
            self.config
                .keep_control(self.session.ticket(), notification);
        }
        if self.session().as_ref() != Some(&notification.session) {
            return;
        }
        if let SessionUpdate::Turn(activity) = &notification.update {
            self.external_turn(activity, cx);
            return;
        }
        if let SessionUpdate::SessionInfoUpdate(info) = &notification.update
            && let Some(activity) = info.activity
        {
            self.observe_session_activity(activity, cx);
            if matches!(info.title, nocterm_ai::model::controls::Change::Keep) {
                return;
            }
        }
        if !self.session.accepts_updates()
            || matches!(notification.update, SessionUpdate::UserMessageChunk(_))
        {
            return;
        }
        let configuration = matches!(
            notification.update,
            SessionUpdate::ConfigOptionUpdate(_) | SessionUpdate::CurrentModeUpdate(_)
        );
        let (change, index) =
            match self.apply_presented_update_with_row(notification.update.clone()) {
                Ok(change) => change,
                Err(error) => {
                    self.fail(&error.to_string(), cx);
                    return;
                }
            };
        match change {
            ThreadChange::Transcript => {
                self.notice.received_response();
                if let Some(index) = index {
                    self.mark_dirty(index);
                }
                if let Some(index) = self.state.entries().len().checked_sub(1) {
                    self.mark_dirty(index);
                }
            }
            ThreadChange::Metadata => self.persist(cx),
            // The agent changed its configuration itself, e.g. left plan mode.
            ThreadChange::Controls if configuration => self.sync_config(true, cx),
            _ => {}
        }
        cx.notify();
    }

    fn on_configuration_complete(
        &mut self,
        ticket: nocterm_ai::session::Ticket,
        reconciling: bool,
        response: super::config::operation::ConfigurationResult,
        cx: &mut Context<Self>,
    ) {
        use super::config::operation::ConfigurationResult;
        if !self.session.session_current(ticket)
            || !self.deps.enabled(cx)
            || (reconciling && !self.session.opening())
        {
            return;
        }
        let option = matches!(&response, ConfigurationResult::Option(_));
        let result = match response {
            ConfigurationResult::Option(result) => self.config.accept_option_result(ticket, result),
            ConfigurationResult::Mode(id, result) => {
                self.config
                    .accept_mode_result(ticket, id, result, reconciling)
            }
        };
        let Some(result) = result else {
            return;
        };
        if reconciling {
            if let Err(error) = result {
                tracing::warn!(%error, "{}", super::config::operation::rejection_description(option));
                if option {
                    self.notice.present(format!(
                        "The agent kept its own setting: {}",
                        nocterm_ai::redact::redact(&error.to_string())
                    ));
                }
            }
            self.configure(ticket, cx);
        } else {
            match result {
                Ok(()) => {
                    self.notice.clear_error();
                    if option {
                        self.remember_options(cx);
                    }
                }
                Err(error) => {
                    self.notice
                        .present(nocterm_ai::redact::redact(&error.to_string()));
                    self.notice.mark_error();
                }
            }
            self.sync_config(true, cx);
            cx.notify();
        }
    }

    pub(super) fn start_configuration(
        &mut self,
        ticket: nocterm_ai::session::Ticket,
        reconciling: bool,
        commands: Arc<dyn AgentCommands>,
        session: SessionId,
        request: super::config::operation::ConfigurationRequest,
        cx: &mut Context<Self>,
    ) {
        let operation = super::config::operation::ConfigurationOperation::new(
            ticket,
            reconciling,
            self.hold_operation(),
            commands,
            session,
            request,
        );
        let future = cx.background_executor().spawn(operation.run());
        cx.spawn(async move |this, cx| {
            let (ticket, reconciling, result) = future.await;
            let _ = this.update(cx, |this, cx| {
                this.on_configuration_complete(ticket, reconciling, result, cx)
            });
        })
        .detach();
    }

    pub(super) fn configure(
        &mut self,
        ticket: nocterm_ai::session::Ticket,
        cx: &mut Context<Self>,
    ) {
        use super::config::{ConfigStep, operation::ConfigurationRequest};
        let step = self.config.next_request(ticket);
        let (Some(commands), Some(session)) = (self.commands().clone(), self.session().clone())
        else {
            return;
        };
        let request = match step {
            ConfigStep::Stale => return,
            ConfigStep::Ready => return self.configured(cx),
            ConfigStep::SetOption(id, value) => {
                ConfigurationRequest::Option(id, value.to_setting())
            }
            ConfigStep::SetMode(id) => ConfigurationRequest::Mode(id),
        };
        self.start_configuration(ticket, true, commands, session, request, cx);
    }

    fn on_open_session_completion(
        &mut self,
        completion: super::session_driver::open_operation::OpenSessionCompletion,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.deps.enabled(cx) || !self.session.accepts_authority(completion.authority()) {
            return false;
        }
        let (authority, result, restored, workdir, pending_restore) = completion.into_parts();
        let ticket = authority.ticket();
        if restored.is_none() && result.is_err() {
            self.session.retain_failed_restore(ticket, pending_restore);
        }
        match result {
            Ok(mut response) => {
                let history = response.history.take().filter(|_| restored == Some(true));
                if let Some(history) = history
                    && let Err(error) = self.state.replace_history(history, self.deps.timestamp())
                {
                    self.fail(&error.to_string(), cx);
                    return true;
                }
                let session = response.session;
                if !self.session.accept_open(
                    ticket,
                    session.clone(),
                    (restored == Some(false)).then_some(workdir),
                ) {
                    return false;
                }
                self.config.start_open(
                    ticket,
                    response.modes,
                    response.configuration.unwrap_or_default(),
                );
                self.config.begin_reconciliation(&session, ticket);
                self.state.set_pending_history(
                    self.state.pending_history()
                        || (restored != Some(true) && !self.state.entries().is_empty()),
                    self.deps.timestamp(),
                );
                self.notice.present(if self.state.pending_history() {
                    "Reconnected in a new session. Saved conversation will accompany the next message.".into()
                } else {
                    "Ready".into()
                });
                self.accept_document_inputs(cx, false);
                self.save(cx);
                self.configure(ticket, cx);
            }
            Err(nocterm_ai::AgentError::AuthRequired(message)) => {
                self.require_authentication(&message, cx)
            }
            Err(error) => self.fail(&error.to_string(), cx),
        }
        true
    }

    /// Opens the chat's agent session on a fresh connection. A saved session
    /// is reopened, or copied for a fork; when the agent cannot do that, a
    /// new session starts and the saved conversation goes with the next
    /// message. Only a sign-in keeps the chat from going on.
    pub fn create_session(
        &mut self,
        commands: Arc<dyn AgentCommands>,
        info: AgentInfo,
        workdir: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if !self.deps.enabled(cx) {
            return;
        }
        let Some(server) = self.registration().as_ref().map(|r| r.endpoint()) else {
            self.fail("Terminal bridge is unavailable.", cx);
            return;
        };
        // An agent that keeps its sessions reopens one even when nothing of it was saved here.
        let keeps_history = info.capabilities.keeps_history;
        if !self
            .session
            .begin_open(commands.clone(), info, workdir.clone())
        {
            return;
        }
        self.notice.present("Starting chat…".into());
        self.notice.clear_error();
        self.session.discard_broken_restore();
        let restore = self
            .session
            .restore()
            .clone()
            .filter(|restore| {
                keeps_history || (!self.state.entries().is_empty() && restore.workdir.is_absolute())
            })
            .map(|mut restore| {
                restore.workdir = workdir.clone();
                restore
            });
        let authority = self.session.authority();
        self.config.opening_started(authority.ticket());
        let operation = super::session_driver::open_operation::OpenSessionOperation::new(
            commands.clone(),
            authority,
            restore,
            workdir,
            vec![server],
            cx.background_executor().clone(),
        );
        let future = cx.background_executor().spawn(operation.run());
        cx.spawn(async move |this, cx| {
            let completion = future.await;
            let orphan = completion.orphan();
            let transferred = this
                .update(cx, |this, cx| {
                    this.on_open_session_completion(completion, cx)
                })
                .unwrap_or(false);
            if !transferred && let Some(session) = orphan {
                let cleanup = commands.close_session(session);
                cx.background_executor()
                    .spawn(async move {
                        let _ = cleanup.await;
                        let _ = commands.shutdown_gracefully().await;
                    })
                    .detach();
            }
        })
        .detach();
        cx.notify();
    }

    fn permission_gate(&self, cx: &App) -> PermissionGate {
        PermissionGate::new(
            self.deps.enabled(cx),
            self.session.accepts_updates(),
            self.session.stopped(),
            self.session().clone(),
        )
    }
    pub fn permission(
        &mut self,
        request: ProviderPermission,
        respond: PermissionResponder,
        cx: &mut Context<Self>,
    ) {
        let gate = self.permission_gate(cx);
        let policy = self.deps.ai(cx).approval.agent_permissions;
        if self
            .tools
            .approval_receive_provider(request, respond, &gate, policy)
        {
            cx.notify();
        }
    }
    pub fn apply_permission_policy(&mut self, cx: &mut Context<Self>) {
        let gate = self.permission_gate(cx);
        let policy = self.deps.ai(cx).approval.agent_permissions;
        if self.tools.approval_apply_provider_policy(&gate, policy) {
            cx.notify();
        }
    }
    pub fn choose_permission_request(
        &mut self,
        token: ApprovalToken,
        choice: Option<PermissionOptionId>,
        cx: &mut Context<Self>,
    ) {
        let gate = self.permission_gate(cx);
        if self.tools.approval_choose_provider(token, choice, &gate) {
            cx.notify();
        }
    }
    /// Whether the chat still holds connection `key`.
    fn holds(&self, key: u64) -> bool {
        self.connection_key() == Some(key)
    }
    pub fn document_admitted(&mut self, revision: u64, cx: &mut Context<Self>) {
        self.state.acknowledge_admission(revision);
        self.clear_settled_disabled_document(cx);
        cx.notify();
    }
    pub(super) fn document_save_failed(
        &mut self,
        revision: u64,
        error: crate::runtime::AgentPersistenceError,
        cx: &mut Context<Self>,
    ) {
        let message = super::save_failure::message(&error);
        let diagnostic = nocterm_ai::redact::redact(&format!("{error:?}"));
        if !self.state.failed(revision, error) {
            return;
        }
        tracing::warn!(error = %diagnostic, "could not save chat");
        self.notice.present(message);
        self.composer.pause();
        self.notice.mark_error();
        cx.notify();
    }
    pub(super) fn runtime_event(&mut self, event: SessionEvent, cx: &mut Context<Self>) {
        match event {
            SessionEvent::Leased(lease) => {
                self.begin_lease(lease, cx);
                self.offer_tools(cx);
            }
            SessionEvent::Connected {
                connection,
                commands,
                info,
                workdir,
            } => {
                if self.holds(connection) && self.session.opening() {
                    self.create_session(commands, *info, workdir, cx);
                }
            }
            SessionEvent::Update(notification) => self.session_update(&notification, cx),
            SessionEvent::Permission { request, respond } => {
                self.permission(*request, respond, cx);
            }
            SessionEvent::Tool(call) => self.handle_tool(call, cx),
            SessionEvent::ToolRejected(rejected) => self.record_rejected_tool(rejected, cx),
            SessionEvent::Stopped {
                connection,
                message,
            } => {
                if self.holds(connection) {
                    self.connection_stopped(&message, cx);
                }
            }
            SessionEvent::Failed(message) => self.fail(&message, cx),
            SessionEvent::AgentRemoved => {
                self.fail("The agent is no longer configured.", cx);
            }
            SessionEvent::Idle { connection } => {
                if !self.holds(connection) {
                    return;
                }
                self.detach_session(cx);
                self.notice
                    .present("Agent idle; conversation retained.".into());
                cx.notify();
            }
            SessionEvent::CleanupUnconfirmed(error) => {
                self.notice.present(format!(
                    "Agent process cleanup could not be confirmed: {error}"
                ));
                self.notice.mark_error();
                self.composer.pause();
                cx.notify();
            }
            SessionEvent::SessionClosed => {
                self.session.connection_closed();
                cx.notify();
            }
            SessionEvent::SaveAdmitted { revision } => self.document_admitted(revision, cx),
            SessionEvent::Saved { revision } => {
                if self.state.published(revision) {
                    if self.deps.enabled(cx) {
                        self.dispatch_next(cx);
                    } else {
                        self.clear_settled_disabled_document(cx);
                    }
                }
                cx.notify();
            }
            SessionEvent::SaveFailed { revision, error } => {
                self.document_save_failed(revision, error, cx)
            }
            SessionEvent::PolicyChanged => self.apply_permission_policy(cx),
            SessionEvent::Shutdown => self.release_resources(cx),
        }
    }
}
