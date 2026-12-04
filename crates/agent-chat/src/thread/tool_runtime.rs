//! Session-authorized terminal work retains its original scope, jobs and receipts.
use super::{
    Attachment, SignInWait, ToolApprovalCard,
    approval_inbox::{ApprovalInbox, ApprovalToken, ToolDecision, ToolGate},
    bound_call::BoundToolCall,
    permissions::{PermissionCard, PermissionGate},
};
use gpui::{EntityId, Task};
use nocterm_ai::model::auth::ProviderPermission;
use nocterm_ai::model::ids::PermissionOptionId;
use nocterm_ai::{
    ApprovalPolicy, ApprovalSettings, BridgeCall, TerminalCall, ToolFailure, thread::Entry,
    tool_display::ToolDisplay,
};
use nocterm_workspace_ports::{ExpectedSession, LiveCommandLease};
use std::sync::Arc;
mod command_jobs;
pub(in crate::thread) mod dispatch;
pub(in crate::thread) mod file_dispatch;
mod live_observations;
pub(in crate::thread) mod presentation;
pub(in crate::thread) mod reconnect_dispatch;
pub(in crate::thread) mod reconnect_operation;
pub(in crate::thread) mod resolution;
pub(in crate::thread) mod source_execution;
mod terminal_sessions;
mod transfer_dispatch;
mod transfers;
mod turn_context;
use command_jobs::CommandJobs;
pub(super) use command_jobs::{CommandSnapshot, CommandStart};
use live_observations::LiveObservations;
use reconnect_dispatch::{DispatchEffect, DispatchScope, DispatchTicket, ReconnectDispatch};
use terminal_sessions::TerminalSessions;
pub(super) use transfer_dispatch::{RejectedTransfer, StartedTransfer, TransferAdmission};
use transfers::ChatTransfers;
use turn_context::TurnContext;
pub(super) struct ToolRuntime {
    approvals: ApprovalInbox,
    turn: TurnContext,
    commands: CommandJobs,
    live: LiveObservations,
    terminals: TerminalSessions,
    displays: super::tool_display::ToolDisplays,
    reconnect_dispatch: ReconnectDispatch,
    transfers: ChatTransfers,
}
impl ToolRuntime {
    /// A chat's tools over what its installed runtime supplies.
    pub(super) fn attached(runtime: &nocterm_agent_runtime::RuntimeHandle, cx: &gpui::App) -> Self {
        Self::new(runtime.command_jobs(cx), runtime.transfers(cx))
    }
    pub(super) fn new(
        jobs: Box<dyn nocterm_session::command_jobs::CommandJobs>,
        transfers: Arc<dyn nocterm_transfers::TransferRequests>,
    ) -> Self {
        Self {
            approvals: Default::default(),
            turn: Default::default(),
            commands: CommandJobs::new(jobs),
            live: Default::default(),
            terminals: Default::default(),
            displays: Default::default(),
            reconnect_dispatch: Default::default(),
            transfers: ChatTransfers::new(transfers),
        }
    }

    pub(super) fn prepare_reconnect(
        &mut self,
        entry: &nocterm_workspace_ports::TerminalEntry,
        expected: ExpectedSession,
        cx: &mut gpui::App,
    ) -> Result<ExpectedSession, super::connection_wait::ConnectionWaitError> {
        if let Some(receipt) = self.reconnect_receipt(expected) {
            return Ok(receipt);
        }
        let receipt = entry
            .capabilities
            .reconnect()
            .ok_or(nocterm_workspace_ports::TerminalError::Unsupported(
                nocterm_workspace_ports::TerminalCapability::Reconnect,
            ))
            .and_then(|port| port.reconnect(expected, cx))
            .map_err(super::connection_wait::ConnectionWaitError::Terminal)?;
        self.accept_reconnect(receipt);
        Ok(receipt)
    }
    pub(super) fn admit_reconnect(
        &mut self,
        scope: DispatchScope,
        call: BoundToolCall,
        guard: super::session_driver::OperationGuard,
    ) -> DispatchTicket {
        self.reconnect_dispatch.admit(scope, call, guard)
    }
    pub(super) fn ready_reconnect(
        &mut self,
        ticket: &DispatchTicket,
        result: Result<ExpectedSession, super::connection_wait::ConnectionWaitError>,
    ) -> Option<DispatchScope> {
        self.reconnect_dispatch.ready(ticket, result)
    }
    pub(super) fn take_ready_reconnect(&mut self, scope: DispatchScope) -> Option<DispatchEffect> {
        self.reconnect_dispatch.take_ready(scope)
    }
    /// Revokes the transfers, live terminals and command executors whose terminals detached or
    /// changed session, given the attachments `resolved` now.
    pub(super) fn revoke_replaced(
        &mut self,
        resolved: Vec<(
            String,
            nocterm_workspace_ports::TerminalEntry,
            nocterm_ai::context::TerminalDescriptor,
        )>,
        cx: &gpui::App,
    ) {
        self.revoke_replaced_transfers(&resolved, cx);
        let attached = resolved
            .iter()
            .map(|(id, _, _)| id.clone())
            .collect::<Vec<_>>();
        let current = resolved
            .into_iter()
            .map(|(id, entry, _)| {
                let executor = entry.capabilities.state().info(cx).and_then(|info| {
                    entry
                        .capabilities
                        .execution()?
                        .executor(info.expected, cx)
                        .ok()
                });
                (id, executor)
            })
            .collect::<Vec<_>>();
        self.live.revoke_detached(&attached);
        self.commands.revoke_replaced(&current);
    }

    /// Where a tool call runs, as its row names it: the attached terminal `entry`, else the
    /// offline server the request names.
    pub(super) fn destination(
        &mut self,
        request: &TerminalCall,
        entry: Option<&nocterm_workspace_ports::TerminalEntry>,
        input: &resolution::Resolution,
        defaults: &[Attachment],
        cx: &gpui::App,
    ) -> Option<String> {
        if let Some(entry) = entry {
            let info = entry.capabilities.state().info(cx)?;
            if info.local {
                return Some("This computer".into());
            }
            let target = info.target?;
            return Some(format!("{} · {target}", entry.title));
        }
        let server = request.server_id()?;
        self.offline_servers(input, defaults, cx)
            .into_iter()
            .find(|(descriptor, _)| descriptor.server_id == server)
            .map(|(descriptor, summary)| format!("{} · {}", descriptor.name, summary.target))
    }

    pub(super) fn prepare_open(
        &mut self,
        server: &str,
        input: &resolution::Resolution,
        defaults: &[Attachment],
        cx: &gpui::App,
    ) -> resolution::OpenSelection {
        use resolution::OpenSelection;
        let summary = self
            .turn
            .offline_servers(input, defaults, cx)
            .into_iter()
            .find(|(descriptor, _)| descriptor.server_id == server)
            .map(|(_, summary)| summary);
        let Some(summary) = summary else {
            let open =
                self.turn
                    .resolved(input, defaults, cx)
                    .into_iter()
                    .find(|(_, _, descriptor)| {
                        descriptor.connection.as_ref().is_some_and(|connection| {
                            self.turn.resolve_server(server) == Some(connection.id.as_str())
                        })
                    });
            return match open {
                Some((_, _, descriptor)) => {
                    OpenSelection::Respond(serde_json::json!({"terminal": descriptor}))
                }
                None => OpenSelection::Unknown,
            };
        };
        let background = self.terminals.background();
        let closed =
            self.turn
                .resolved(input, defaults, cx)
                .into_iter()
                .find(|(_, entry, descriptor)| {
                    background.contains(&entry.item)
                        && descriptor
                            .connection
                            .as_ref()
                            .is_some_and(|connection| connection.id == summary.id.as_ref())
                        && entry.capabilities.state().info(cx).is_some_and(|info| {
                            info.status == nocterm_workspace_ports::TerminalStatus::Closed
                        })
                });
        if let Some((_, entry, _)) = closed {
            return match entry
                .capabilities
                .state()
                .info(cx)
                .map(|info| info.expected)
            {
                Some(expected) => OpenSelection::Reconnect(entry, expected),
                None => OpenSelection::Closed,
            };
        }
        OpenSelection::Create(summary)
    }

    pub(super) fn dispatch(
        &mut self,
        call: BridgeCall,
        entry: nocterm_workspace_ports::TerminalEntry,
        expected: ExpectedSession,
        redact: bool,
        available: bool,
        cx: &mut gpui::App,
    ) -> dispatch::DispatchAction {
        if !available {
            return dispatch::DispatchAction::Respond(call, Err("Chat is unavailable.".into()), 0);
        }
        let action = dispatch::TerminalDispatch::new(call, entry, expected).prepare(redact, cx);
        if let dispatch::DispatchAction::Respond(_, _, bytes) = &action {
            self.turn.account_outcome(*bytes);
        }
        action
    }

    pub(super) fn resolved(
        &mut self,
        input: &resolution::Resolution,
        defaults: &[Attachment],
        cx: &gpui::App,
    ) -> Vec<(
        String,
        nocterm_workspace_ports::TerminalEntry,
        nocterm_ai::context::TerminalDescriptor,
    )> {
        self.turn.resolved(input, defaults, cx)
    }

    pub(super) fn offline_servers(
        &mut self,
        input: &resolution::Resolution,
        defaults: &[Attachment],
        cx: &gpui::App,
    ) -> Vec<(
        nocterm_ai::context::ServerDescriptor,
        nocterm_workspace_ports::ConnectionSummary,
    )> {
        self.turn.offline_servers(input, defaults, cx)
    }

    pub(super) fn context(
        &mut self,
        input: &resolution::Resolution,
        defaults: &[Attachment],
        workspace: Option<&nocterm_ai::context::WorkspaceDescriptor>,
        cx: &gpui::App,
    ) -> String {
        self.turn.context(input, defaults, workspace, cx)
    }
    /// Tells the chat's bridge what it offers the agent: the file tools only while an attached
    /// terminal takes them. The bridge tells a connected agent when that changes.
    pub(super) fn offer_tools(
        &mut self,
        input: &resolution::Resolution,
        defaults: &[Attachment],
        registration: Option<&nocterm_ai::BridgeRegistration>,
        cx: &gpui::App,
    ) {
        let Some(registration) = registration else {
            return;
        };
        let files = self
            .turn
            .resolved(input, defaults, cx)
            .iter()
            .any(|(_, _, descriptor)| descriptor.file_tools);
        registration.offer(nocterm_ai::ToolOffer::new(files));
    }
    pub(super) fn describe_target(
        &mut self,
        call: &TerminalCall,
        input: &resolution::Resolution,
        defaults: &[Attachment],
        cx: &gpui::App,
    ) -> String {
        self.turn.describe_target(call, input, defaults, cx)
    }

    pub(super) fn busy(&self) -> bool {
        self.approvals.pending() || self.commands.has_active() || self.live.active()
    }
    pub(super) fn capture_scope(&mut self, scope: Vec<Attachment>) {
        self.turn.capture_scope(scope);
    }
    pub(super) fn clear_scope(&mut self) {
        self.turn.clear_scope();
    }
    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn prompt_scope(&self) -> Option<&[Attachment]> {
        self.turn.prompt_scope()
    }
    pub(super) fn attachment_scope<'a>(&'a self, defaults: &'a [Attachment]) -> &'a [Attachment] {
        self.turn.prompt_scope().unwrap_or(defaults)
    }
    pub(super) fn detach_attachment(&mut self, attachment: &Attachment) {
        self.turn.detach_attachment(attachment);
    }
    #[cfg(test)]
    pub(super) fn terminal_id(&mut self, key: &str) -> String {
        self.turn.terminal_id(key)
    }
    #[cfg(test)]
    pub(super) fn server_id(&mut self, key: &str) -> String {
        self.turn.server_id(key)
    }
    #[cfg(test)]
    pub(super) fn resolve_server(&self, key: &str) -> Option<&str> {
        self.turn.resolve_server(key)
    }
    pub(super) fn account_context(&mut self, bytes: usize) {
        self.turn.account_context(bytes);
    }
    pub(super) fn account_outcome(&mut self, bytes: usize) {
        self.turn.account_outcome(bytes);
    }
    pub(super) fn usage(&self) -> (usize, usize) {
        self.turn.usage()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn background(&self) -> &[EntityId] {
        self.terminals.background()
    }
    pub(super) fn remember_opened(&mut self, item: EntityId) {
        self.terminals.remember_opened(item);
    }
    pub(super) fn forget_opened(&mut self, item: EntityId) {
        self.terminals.forget_opened(item);
    }
    pub(super) fn take_close_effects(&mut self) -> Vec<EntityId> {
        self.terminals.take_close_effects()
    }
    pub(super) fn prune_background(&mut self, retained: &[EntityId]) -> Vec<EntityId> {
        self.terminals.prune_background(retained)
    }
    pub(super) fn sign_ins(&self) -> &[SignInWait] {
        self.terminals.sign_ins()
    }
    pub(super) fn observe_prompt(&mut self, item: EntityId, wait: Option<SignInWait>) -> bool {
        self.terminals.observe_prompt(item, wait)
    }
    pub(super) fn clear_wait(&mut self, expected: ExpectedSession) {
        self.terminals.clear_wait(expected);
    }
    pub(super) fn reconnecting(&self, item: &EntityId) -> bool {
        self.terminals.reconnecting(item)
    }
    pub(super) fn reconnect_receipt(&self, expected: ExpectedSession) -> Option<ExpectedSession> {
        self.terminals.reconnect_receipt(expected)
    }
    pub(super) fn accept_reconnect(&mut self, expected: ExpectedSession) {
        self.terminals.accept_reconnect(expected);
    }
    pub(super) fn finish_reconnect(&mut self, expected: ExpectedSession) {
        self.terminals.finish_reconnect(expected);
    }
    pub(super) fn install_live(&mut self, id: String, lease: Arc<LiveCommandLease>) {
        self.live.install(id, lease);
    }
    pub(super) fn finish_live_if_same(&mut self, id: &str, lease: &Arc<LiveCommandLease>) {
        self.live.finish_if_same(id, lease);
    }
    pub(super) fn live_empty(&self) -> bool {
        self.live.empty()
    }

    pub(super) fn cancel_execution(&mut self) {
        self.commands.cancel_all();
        self.live.cancel_all();
        self.transfers.cancel_all();
    }
    /// Commands and transfers still running for this chat.
    pub(super) fn has_active_executions(&mut self) -> bool {
        self.commands.has_active() || self.transfers.has_active()
    }
    pub(super) fn start_transfer(
        &mut self,
        admission: TransferAdmission,
        source: Option<nocterm_workspace_ports::TerminalEntry>,
        cx: &gpui::App,
    ) -> Result<StartedTransfer, Box<RejectedTransfer>> {
        transfer_dispatch::start(&mut self.transfers, admission, source, cx)
    }
    pub(super) fn transfer_progress(
        &mut self,
        id: &str,
    ) -> Result<nocterm_transfers::Progress, ToolFailure> {
        self.transfers.progress(id)
    }
    pub(super) fn cancel_transfer(
        &mut self,
        id: &str,
        redact: bool,
    ) -> Result<serde_json::Value, ToolFailure> {
        let progress = self.transfers.cancel(id)?;
        Ok(presentation::transfer_payload(&progress, redact))
    }
    /// Cancels transfers whose endpoint terminals detached or changed session.
    fn revoke_replaced_transfers(
        &mut self,
        resolved: &[(
            String,
            nocterm_workspace_ports::TerminalEntry,
            nocterm_ai::context::TerminalDescriptor,
        )],
        cx: &gpui::App,
    ) {
        let current = resolved
            .iter()
            .map(|(id, entry, _)| {
                let session = entry
                    .capabilities
                    .state()
                    .info(cx)
                    .map(|info| info.expected);
                (id.clone(), session)
            })
            .collect::<Vec<_>>();
        self.transfers.revoke_replaced(&current);
    }
    pub(super) fn start_command(
        &mut self,
        terminal: String,
        executor: Arc<dyn nocterm_session::HostExec>,
        request: nocterm_session::ExecRequest,
        deadline: impl std::future::Future<Output = ()> + Send + 'static,
    ) -> Result<CommandStart, ToolFailure> {
        self.commands.start(terminal, executor, request, deadline)
    }
    pub(super) fn command_snapshot(
        &self,
        id: &str,
        terminal: &str,
    ) -> Result<CommandSnapshot, ToolFailure> {
        self.commands.snapshot(id, terminal)
    }
    pub(super) fn cancel_command(
        &self,
        id: &str,
        terminal: &str,
    ) -> Result<CommandSnapshot, ToolFailure> {
        self.commands.cancel(id, terminal)
    }

    pub(super) fn has_watch(&self) -> bool {
        self.commands.has_watch()
    }
    pub(super) fn install_watch(&mut self, watch: Task<()>) {
        self.commands.install_watch(watch);
    }
    pub(super) fn finish_watch(&mut self) {
        self.commands.finish_watch();
    }
    pub(super) fn prepare_displays(&mut self, turn: u64, rows: usize) {
        self.displays.prepare(turn, rows);
    }
    pub(super) fn normalize_displays(
        &mut self,
        entries: &[Entry],
    ) -> Vec<super::document::ToolMetadataPatch> {
        self.displays.normalize(entries)
    }
    pub(super) fn record_display(
        &mut self,
        server: String,
        request: (String, serde_json::Value),
        display: ToolDisplay,
    ) -> Option<u64> {
        self.displays.record_raw(server, request, display)
    }
    pub(super) fn finish_display(
        &mut self,
        token: Option<(u64, u64)>,
        result: Result<serde_json::Value, ToolFailure>,
    ) {
        self.displays.finish(token, result);
    }
    pub(super) fn finalize_displays(&mut self, turn: u64) {
        self.displays.finalize(turn);
    }
    pub(super) fn clear_displays(&mut self) {
        self.displays = Default::default();
    }
    pub(super) fn approval_receive_provider(
        &mut self,
        request: ProviderPermission,
        respond: nocterm_ai::PermissionResponder,
        gate: &PermissionGate,
        policy: ApprovalPolicy,
    ) -> bool {
        self.approvals
            .receive_provider(request, respond, gate, policy)
    }
    pub(super) fn approval_apply_provider_policy(
        &mut self,
        gate: &PermissionGate,
        policy: ApprovalPolicy,
    ) -> bool {
        self.approvals.apply_provider_policy(gate, policy)
    }
    pub(super) fn approval_choose_provider(
        &mut self,
        token: ApprovalToken,
        choice: Option<PermissionOptionId>,
        gate: &PermissionGate,
    ) -> bool {
        self.approvals.choose_provider(token, choice, gate)
    }
    pub(super) fn approval_receive_tool(
        &mut self,
        call: BoundToolCall,
        gate: &ToolGate,
        policy: &ApprovalSettings,
    ) -> ToolDecision {
        self.approvals.receive_tool(call, gate, policy)
    }
    pub(super) fn approval_choose_tool(
        &mut self,
        token: ApprovalToken,
        allow: bool,
        grant: bool,
        gate: &ToolGate,
    ) -> ToolDecision {
        self.approvals.choose_tool(token, allow, grant, gate)
    }
    pub(super) fn approval_tool(&self, token: ApprovalToken) -> Option<&TerminalCall> {
        self.approvals.tool(token)
    }
    pub(super) fn approval_cancel_pending(&mut self) -> Vec<BridgeCall> {
        let mut calls = self.approvals.cancel_pending();
        calls.extend(self.reconnect_dispatch.cancel());
        calls
    }
    pub(super) fn approval_revoke_scope(&mut self) {
        self.approvals.revoke_scope()
    }
    pub(super) fn approval_end_session(&mut self) -> Vec<BridgeCall> {
        let mut calls = self.approvals.end_session();
        calls.extend(self.reconnect_dispatch.cancel());
        calls
    }
    pub(super) fn approval_pending(&self) -> bool {
        self.approvals.pending()
    }
    pub(super) fn approval_generation(&self) -> u64 {
        self.approvals.generation()
    }
    pub(super) fn approval_permission_cards(&self) -> Vec<PermissionCard> {
        self.approvals.permission_cards()
    }
    pub(super) fn approval_tool_tokens(&self) -> Vec<ApprovalToken> {
        self.approvals.tool_tokens()
    }
    pub(super) fn approval_tool_cards(&self) -> Vec<ToolApprovalCard> {
        self.approvals.tool_cards()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn running_scope_does_not_follow_future_defaults_and_detachment_revokes_only_that_scope() {
        let mut tools = ToolRuntime::new(
            Box::<nocterm_session::testing::ScriptedCommandJobs>::default(),
            Arc::new(nocterm_transfers::testing::FakeTransfers::default()),
        );
        let fixed = Attachment::Group("accepted turn".into());
        let future = vec![Attachment::Group("next turn".into())];
        tools.capture_scope(vec![fixed.clone()]);
        assert_eq!(
            tools.attachment_scope(&future),
            std::slice::from_ref(&fixed)
        );
        tools.detach_attachment(&fixed);
        assert!(tools.attachment_scope(&future).is_empty());
        assert_eq!(future, vec![Attachment::Group("next turn".into())]);
        tools.clear_scope();
        assert_eq!(tools.attachment_scope(&future), future);
    }
    #[test]
    fn clearing_a_turn_preserves_opaque_terminal_identity_and_usage_accounting() {
        let mut tools = ToolRuntime::new(
            Box::<nocterm_session::testing::ScriptedCommandJobs>::default(),
            Arc::new(nocterm_transfers::testing::FakeTransfers::default()),
        );
        let id = tools.terminal_id("original item");
        let server = tools.server_id("profile");
        tools.account_context(40);
        tools.account_outcome(9);
        tools.capture_scope(vec![Attachment::Group("turn".into())]);
        tools.clear_scope();
        assert_eq!(tools.terminal_id("original item"), id);
        assert_eq!(tools.resolve_server(&server), Some("profile"));
        assert_ne!(tools.terminal_id("replacement item"), id);
        assert_eq!(tools.usage(), (40, 9));
    }
}
