//! User snippet pasting and guarded agent input share transport encoding.
use crate::file_drop::FileDropError;

use super::{Terminal, TerminalEvent};
use crate::credentials::answering_credential;
use gpui_kit::{App, Context, Task};
use nocterm_session::{CredentialStoreError, HostKeyDecision, Prompt, Secret, SecretRequest};
use nocterm_workspace::{LiveCommandLease, LocalDirectoryError, TerminalError};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use nocterm_session::{Charset, TextEncodingError};
use nocterm_vt::{Modes, ShellInput, ShellIntegration, TextCodec};
use std::cell::RefCell;

mod clipboard;
use clipboard::{ClipboardQueue, ClipboardRead, clipboard_text, take_ready_read};

#[derive(Clone, Copy)]
enum SubmissionPolicy {
    User,
    Agent,
    Protocol,
}
#[derive(Clone, Copy)]
enum InputPresentation {
    None,
    Edit,
    FileDrop,
}
struct PreparedInput {
    bytes: Vec<u8>,
    policy: SubmissionPolicy,
    presentation: InputPresentation,
}

#[derive(Default)]
struct AgentInput {
    lease: Option<Arc<AtomicBool>>,
}
impl AgentInput {
    fn revoke(&mut self) {
        if let Some(lease) = self.lease.take() {
            lease.store(false, Ordering::Release);
        }
    }
    fn active(&self) -> bool {
        self.lease
            .as_ref()
            .is_some_and(|lease| lease.load(Ordering::Acquire))
    }
}

pub(super) struct TerminalInput {
    codec: TextCodec,
    text_error: Option<String>,
    input_error: RefCell<Option<String>>,
    integration: RefCell<ShellIntegration>,
    agent: RefCell<AgentInput>,
    clipboard: RefCell<ClipboardQueue>,
    shell_program: String,
    shell_syntax: Option<nocterm_workspace::ShellSyntax>,
}
impl TerminalInput {
    pub(super) fn new(charset: Charset) -> Self {
        Self {
            codec: TextCodec::new(charset),
            text_error: None,
            input_error: RefCell::default(),
            integration: RefCell::default(),
            agent: RefCell::default(),
            clipboard: RefCell::default(),
            shell_program: String::new(),
            shell_syntax: None,
        }
    }
    pub(super) fn reset_charset(&mut self, charset: Charset) {
        self.codec = TextCodec::new(charset);
    }
    pub(super) fn clear_errors(&mut self) {
        self.text_error = None;
        *self.input_error.borrow_mut() = None;
    }
    pub(super) fn set_shell(&mut self, program: String, local: bool) {
        self.shell_program = program;
        if local {
            *self.integration.borrow_mut() = ShellIntegration::default();
        }
    }
    /// Forgets the directory and prompt the shell last reported: a restored
    /// screen says nothing about them until the shell speaks again.
    pub(super) fn forget_shell_state(&self) {
        *self.integration.borrow_mut() = ShellIntegration::default();
    }
    pub(super) fn set_shell_syntax(&mut self, syntax: Option<nocterm_workspace::ShellSyntax>) {
        self.shell_syntax = syntax;
    }
    pub(super) fn revoke(&self) {
        self.cancel_clipboard();
        self.agent.borrow_mut().revoke();
        *self.integration.borrow_mut() = ShellIntegration::default();
    }
    pub(super) fn cancel_clipboard(&self) {
        self.clipboard.borrow_mut().clear();
    }
    pub(super) fn decode(&mut self, bytes: &[u8], last: bool) -> Vec<u8> {
        self.codec.decode(bytes, last)
    }
    pub(super) fn advance_integration(&self, bytes: &[u8]) -> bool {
        self.integration.borrow_mut().advance(bytes)
    }
    pub(super) fn cwd(&self) -> Option<std::path::PathBuf> {
        self.integration.borrow().cwd().map(Path::to_path_buf)
    }
    pub(super) fn text_error(&self) -> Option<String> {
        self.text_error
            .clone()
            .or_else(|| self.input_error.borrow().clone())
    }
    pub(super) fn has_input_error(&self) -> bool {
        self.input_error.borrow().is_some()
    }
    pub(super) fn set_text_error(&mut self, error: Option<String>) {
        self.text_error = error;
    }
    fn record_encoding(
        &mut self,
        prepared: Result<PreparedInput, TextEncodingError>,
    ) -> Option<PreparedInput> {
        self.set_text_error(prepared.as_ref().err().map(ToString::to_string));
        prepared.ok()
    }
    fn shell_syntax(&self) -> Option<nocterm_workspace::ShellSyntax> {
        self.shell_syntax
    }
    fn shell_program(&self) -> &str {
        &self.shell_program
    }
    fn live_active(&self) -> bool {
        self.agent.borrow().active()
    }
    fn prompt_state(&self) -> (Option<bool>, bool) {
        let integration = self.integration.borrow();
        integration.prompt_state()
    }
    fn prepare_directory(
        &self,
        path: &Path,
        alt_screen: bool,
    ) -> Result<PreparedInput, LocalDirectoryError> {
        let stem = Path::new(&self.shell_program)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let path = path.to_str().ok_or(LocalDirectoryError::NonUtf8Path)?;
        if path.contains(['\0', '\r', '\n']) {
            return Err(LocalDirectoryError::ControlCharacters);
        }
        let command = match stem {
            "bash" | "zsh" | "fish" => format!("cd -- {}", nocterm_session::quote_posix(path)),
            "pwsh" | "powershell" => format!(
                "Set-Location -LiteralPath {}",
                nocterm_session::quote_powershell(path)
            ),
            _ => return Err(LocalDirectoryError::UnsupportedShell),
        };
        let integration = self.integration.borrow();
        if !integration.at_prompt() || integration.dirty_input() || alt_screen {
            return Err(LocalDirectoryError::Busy { command });
        }
        Ok(PreparedInput {
            bytes: self.codec.encode(&format!("{command}\r"))?,
            policy: SubmissionPolicy::User,
            presentation: InputPresentation::None,
        })
    }
    fn prepare_agent(
        &self,
        text: &str,
        command: bool,
        alt_screen: bool,
    ) -> Result<PreparedInput, TerminalError> {
        if text.len() > 16 * 1024 {
            return Err(TerminalError::InputTooLarge);
        }
        if command {
            if text.contains(['\0', '\r', '\n']) {
                return Err(TerminalError::CommandControlCharacters);
            }
            let integration = self.integration.borrow();
            if alt_screen
                || !integration.known()
                || !integration.at_prompt()
                || integration.dirty_input()
            {
                return Err(TerminalError::CommandPromptUnavailable);
            }
        }
        if self.agent.borrow().active() {
            return Err(TerminalError::LiveCommandOwned);
        }
        let text = if command {
            format!("{text}\r")
        } else {
            text.to_owned()
        };
        Ok(PreparedInput {
            bytes: self.codec.encode(&text)?,
            policy: SubmissionPolicy::Agent,
            presentation: InputPresentation::None,
        })
    }
    fn prepare_paste(
        &self,
        text: &str,
        execute: bool,
        modes: Modes,
        presentation: InputPresentation,
    ) -> Result<PreparedInput, TextEncodingError> {
        Ok(PreparedInput {
            bytes: self.codec.encode_paste(text, modes, execute)?,
            policy: SubmissionPolicy::User,
            presentation,
        })
    }
    fn prepare_text(
        &self,
        text: &str,
        presentation: InputPresentation,
    ) -> Result<PreparedInput, TextEncodingError> {
        Ok(PreparedInput {
            bytes: self.codec.encode(text)?,
            policy: SubmissionPolicy::User,
            presentation,
        })
    }
    fn submit(&self, session: &nocterm_session::Session, prepared: PreparedInput) -> bool {
        let input = (!matches!(prepared.policy, SubmissionPolicy::Protocol))
            .then(|| ShellInput::classify(&prepared.bytes));
        let accepted = session.input(prepared.bytes);
        if accepted && let Some(input) = input {
            self.integration.borrow_mut().admit_input(input);
            if matches!(prepared.policy, SubmissionPolicy::User) {
                self.agent.borrow_mut().revoke();
            }
        }
        self.record_admission(accepted);
        accepted
    }
    fn record_admission(&self, accepted: bool) {
        *self.input_error.borrow_mut() = if accepted {
            None
        } else {
            Some("Input was not sent: the connection's input queue is full or the paste exceeds 4 MiB. Wait and retry with a smaller selection.".into())
        };
    }
    fn commit_live(&self, session: Option<nocterm_session::Session>) -> LiveCommandLease {
        let active = Arc::new(AtomicBool::new(true));
        self.agent.borrow_mut().lease = Some(active.clone());
        LiveCommandLease::new(active, session)
    }
}

impl Terminal {
    /// Changes a known idle, empty local prompt. Otherwise returns a prepared command.
    pub fn change_directory(
        &mut self,
        path: &Path,
        _cx: &mut Context<Self>,
    ) -> Result<(), LocalDirectoryError> {
        if !self.is_local() || !self.is_connected() {
            return Err(LocalDirectoryError::NotConnectedLocal);
        }
        if self.input.clipboard.borrow().pending() {
            return Err(LocalDirectoryError::QueueFull);
        }
        let prepared = self
            .input
            .prepare_directory(path, self.emulator().modes().alt_screen)?;
        if !self.submit_prepared(prepared) {
            return Err(LocalDirectoryError::QueueFull);
        }
        Ok(())
    }
    pub(crate) fn drop_syntax(&self) -> Option<nocterm_workspace::ShellSyntax> {
        self.input.shell_syntax()
    }

    /// Effective program for the running connection, including per-tab overrides.
    pub(crate) fn drop_shell(&self) -> &str {
        self.input.shell_program()
    }

    pub(crate) fn agent_prompt_state(&self) -> (Option<bool>, bool) {
        self.input.prompt_state()
    }

    pub(crate) fn agent_send(
        &mut self,
        text: &str,
        command: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), TerminalError> {
        if !self.is_connected() || self.prompt().is_some() {
            return Err(TerminalError::Unavailable);
        }
        if self.input.clipboard.borrow().pending() {
            return Err(TerminalError::InputQueueRejected);
        }
        let prepared =
            self.input
                .prepare_agent(text, command, self.emulator().modes().alt_screen)?;
        if !self.submit_prepared(prepared) {
            return Err(TerminalError::InputQueueRejected);
        }
        cx.emit(TerminalEvent::Changed);
        Ok(())
    }

    pub(crate) fn agent_executor(&self) -> Option<Arc<dyn nocterm_session::HostExec>> {
        self.lifecycle
            .session()
            .and_then(nocterm_session::Session::exec)
    }

    pub(crate) fn begin_live_command(
        &mut self,
        command: &str,
        cx: &mut Context<Self>,
    ) -> Result<LiveCommandLease, TerminalError> {
        if self.input.live_active() {
            return Err(TerminalError::LiveCommandOwned);
        }
        self.agent_send(command, true, cx)?;
        Ok(self.input.commit_live(self.lifecycle.session().cloned()))
    }

    /// Delivers user bytes and revokes any live agent ownership on accepted input.
    pub fn send(&self, bytes: impl Into<Vec<u8>>) -> bool {
        self.send_bytes(bytes.into(), true)
    }
    pub(crate) fn send_protocol(&self, bytes: impl Into<Vec<u8>>) -> bool {
        self.send_bytes(bytes.into(), false)
    }
    fn send_bytes(&self, bytes: Vec<u8>, user: bool) -> bool {
        let policy = if user {
            SubmissionPolicy::User
        } else {
            SubmissionPolicy::Protocol
        };
        self.submit_prepared(PreparedInput {
            bytes,
            policy,
            presentation: InputPresentation::None,
        })
    }
    fn submit_prepared(&self, prepared: PreparedInput) -> bool {
        if !self.is_connected() {
            return false;
        }
        if matches!(prepared.policy, SubmissionPolicy::User)
            && self.input.clipboard.borrow().pending()
        {
            let accepted = self.input.clipboard.borrow_mut().enqueue(prepared);
            self.input.record_admission(accepted);
            return accepted;
        }
        self.submit_to_session(prepared)
    }

    fn submit_to_session(&self, prepared: PreparedInput) -> bool {
        let Some(session) = self.lifecycle.session() else {
            return false;
        };
        self.input.submit(session, prepared)
    }

    /// Encodes only user text. Protocol replies and mouse messages use send unchanged.
    pub fn send_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        self.submit_user_text(self.input.prepare_text(text, InputPresentation::None), cx)
    }

    pub(crate) fn edit_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        self.submit_user_text(self.input.prepare_text(text, InputPresentation::Edit), cx)
    }

    pub(crate) fn paste_clipboard(
        &mut self,
        mut read: Task<ClipboardRead>,
        cx: &mut Context<Self>,
    ) {
        if !self.is_connected() || self.prompt().is_some() {
            return;
        }
        let modes = self.emulator().modes();
        if let Some(result) = take_ready_read(&mut read) {
            if let Some(item) = result.ok().flatten()
                && let Some(text) = clipboard_text(&item)
            {
                let prepared =
                    self.input
                        .prepare_paste(&text, false, modes, InputPresentation::Edit);
                self.submit_user_text(prepared, cx);
            }
            return;
        }
        if !self.input.clipboard.borrow_mut().begin(|id| {
            cx.spawn(async move |this, cx| {
                let result = read.await;
                let _ = this.update(cx, |terminal, cx| {
                    terminal.finish_clipboard(id, modes, result, cx)
                });
            })
        }) {
            self.input.record_admission(false);
            cx.emit(TerminalEvent::Changed);
        }
    }

    fn finish_clipboard(
        &mut self,
        id: u64,
        modes: Modes,
        result: ClipboardRead,
        cx: &mut Context<Self>,
    ) {
        if !self.input.clipboard.borrow().contains(id) {
            return;
        }
        let previous = self.text_error();
        let prepared = result
            .ok()
            .flatten()
            .as_ref()
            .and_then(clipboard_text)
            .and_then(|text| {
                let prepared =
                    self.input
                        .prepare_paste(&text, false, modes, InputPresentation::Edit);
                self.input.record_encoding(prepared)
            });
        let admitted = self.input.clipboard.borrow_mut().resolve(id, prepared);
        loop {
            let input = self.input.clipboard.borrow_mut().pop_ready();
            let Some(input) = input else { break };
            let presentation = input.presentation;
            if self.submit_to_session(input) {
                self.present_input(presentation, cx);
            }
        }
        if !admitted {
            self.input.record_admission(false);
        }
        if previous != self.text_error() {
            cx.emit(TerminalEvent::Changed);
        }
    }

    fn submit_user_text(
        &mut self,
        prepared: Result<PreparedInput, TextEncodingError>,
        cx: &mut Context<Self>,
    ) -> bool {
        let previous = self.text_error();
        let accepted = self
            .input
            .record_encoding(prepared)
            .is_some_and(|prepared| self.submit_presented(prepared, cx));
        if previous != self.text_error() {
            cx.emit(TerminalEvent::Changed);
        }
        accepted
    }

    fn submit_presented(&mut self, prepared: PreparedInput, cx: &mut Context<Self>) -> bool {
        let presentation = prepared.presentation;
        let pending = self.input.clipboard.borrow().pending();
        let accepted = self.submit_prepared(prepared);
        if accepted && !pending {
            self.present_input(presentation, cx);
        }
        accepted
    }

    fn present_input(&mut self, presentation: InputPresentation, cx: &mut Context<Self>) {
        match presentation {
            InputPresentation::None => {}
            InputPresentation::Edit => self.prepare_input(cx),
            InputPresentation::FileDrop => self.complete_native_paste(cx),
        }
    }

    /// Paste a user-selected snippet in one transport submission. Shell integration
    /// is optional: Windows shells and SSH sessions follow the normal paste protocol.
    pub(crate) fn paste_snippet(
        &mut self,
        text: &str,
        execute: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), TerminalError> {
        if !self.is_connected() || self.prompt().is_some() || self.awaiting_vault() {
            return Err(TerminalError::Unavailable);
        }
        if self.emulator().modes().alt_screen {
            return Err(TerminalError::SnippetAlternateScreen);
        }
        if text.trim().is_empty() {
            return Err(TerminalError::EmptySnippet);
        }
        if text.len() > 256 * 1024 {
            return Err(TerminalError::SnippetTooLarge);
        }
        if text.contains(['\0', '\x1b']) {
            return Err(TerminalError::SnippetControlCharacters);
        }
        let text = if execute {
            text.trim_end_matches(['\r', '\n'])
        } else {
            text
        };
        self.send_paste(text, execute, InputPresentation::None, cx)
    }

    /// Explorer drops follow native paste, including programs in the alternate screen.
    pub(crate) fn paste_paths(
        &mut self,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), FileDropError> {
        if !self.is_connected() || self.prompt().is_some() || self.awaiting_vault() {
            return Err(FileDropError::NotConnected);
        }
        if text.is_empty() || text.len() > 256 * 1024 || text.chars().any(char::is_control) {
            return Err(FileDropError::UnsafeSelection);
        }
        self.send_paste(text, false, InputPresentation::FileDrop, cx)
            .map_err(FileDropError::from)
    }

    fn send_paste(
        &mut self,
        text: &str,
        execute: bool,
        presentation: InputPresentation,
        cx: &mut Context<Self>,
    ) -> Result<(), TerminalError> {
        let prepared =
            self.input
                .prepare_paste(text, execute, self.emulator().modes(), presentation)?;
        if !self.submit_presented(prepared, cx) {
            return Err(TerminalError::PasteQueueRejected);
        }
        cx.emit(TerminalEvent::Changed);
        Ok(())
    }
}
impl Terminal {
    pub(crate) fn clear_credentials(&mut self) {
        self.credentials.clear();
    }
    pub fn vault_unlocked(&self, cx: &App) -> bool {
        let _ = cx;
        self.deps.source_current()
            && self
                .deps
                .credentials()
                .is_some_and(|provider| provider.store().is_available())
    }
    /// Whether a remembered answer goes to the vault of an account, which keeps the secrets of
    /// its servers for every computer of the account, rather than to this computer's vault.
    pub(crate) fn remembers_for_account(&self) -> bool {
        self.deps.source().is_some()
    }
    /// Whether unlocking the vault would answer the current prompt.
    pub fn awaiting_vault(&self) -> bool {
        self.credentials.awaiting_vault() && self.prompt().is_some()
    }
    pub fn credential_message(&self) -> Option<&str> {
        self.credentials.message()
    }
    pub fn clear_credential_message(&mut self, cx: &mut Context<Self>) {
        self.credentials.set_message(None);
        cx.emit(TerminalEvent::Changed);
    }
    pub(crate) fn retrieve_credential(&mut self, cx: &mut Context<Self>) {
        if !self.deps.source_current() {
            return;
        }
        self.credentials.begin_lookup();
        let Some(Prompt::Secret { request, hop, .. }) = self.prompt() else {
            return;
        };
        let request = request.clone();
        let vault_key = matches!(request, SecretRequest::PrivateKey { .. });
        let credential = answering_credential(self.spec(), hop.as_ref(), &request);
        if !matches!(request, SecretRequest::Interactive { .. }) {
            self.credentials.cancel_candidate();
        }
        if matches!(
            request,
            SecretRequest::Password { retry: true, .. }
                | SecretRequest::KeyPassphrase { retry: true, .. }
        ) {
            return;
        }
        let Some(id) = credential else {
            return;
        };
        let Some(provider) = self.deps.credentials() else {
            if vault_key {
                self.skip_vault_key("No credential vault is available for this key.", cx);
            }
            return;
        };
        if !provider.store().is_available() {
            self.credentials.set_message(Some(
                if vault_key {
                    "Unlock the credential vault to sign in with its key."
                } else {
                    "Unlock the credential vault to use the saved secret, or enter it here."
                }
                .into(),
            ));
            self.credentials.wait_for_vault(true);
            let available = provider.store().wait_available();
            self.wait_for_unlock(available, cx);
            return;
        }
        let future = provider.store().get(id, &request);
        let epoch = self.credentials.epoch();
        self.credentials
            .install_lookup(cx.spawn(async move |this, cx| {
                let result = future.await;
                let _ = this.update(cx, |this, cx| {
                    if !this.credentials.matches(epoch) || this.prompt().is_none() {
                        return;
                    }
                    match result {
                        Ok(secret) => this.answer_secret(Some(secret), cx),
                        Err(CredentialStoreError::NotFound) if vault_key => {
                            this.skip_vault_key("Key not found in the vault.", cx)
                        }
                        Err(error) if vault_key => this
                            .skip_vault_key(&format!("The vault key is unavailable: {error}"), cx),
                        Err(error) => {
                            this.credentials.set_message(Some(format!(
                                "Saved credential unavailable: {error}"
                            )));
                            cx.emit(TerminalEvent::Changed);
                        }
                    }
                });
            }));
    }
    /// Declines the vault key: no one can type it, so the sign-in moves on to
    /// the next method and the reason stays for the person to read.
    fn skip_vault_key(&mut self, message: &str, cx: &mut Context<Self>) {
        self.answer_secret(None, cx);
        self.credentials.set_message(Some(message.to_owned()));
    }
    /// Answers the prompt with the saved secret as soon as the vault is
    /// unlocked, whether from the prompt's link, Settings or device unlock.
    fn wait_for_unlock(
        &mut self,
        available: impl Future<Output = ()> + 'static,
        cx: &mut Context<Self>,
    ) {
        let epoch = self.credentials.epoch();
        self.credentials
            .install_lookup(cx.spawn(async move |this, cx| {
                available.await;
                let _ = this.update(cx, |this, cx| {
                    if this.credentials.matches(epoch) && this.prompt().is_some() {
                        this.credentials.wait_for_vault(false);
                        this.retrieve_credential(cx);
                        cx.emit(TerminalEvent::Changed);
                    }
                });
            }));
    }
    /// Remember is an explicit user choice. It never applies to interactive/MFA
    /// or to a jump host, whose secret cannot be bound to the destination profile.
    pub fn answer_secret_and_remember(
        &mut self,
        secret: Secret,
        remember: bool,
        cx: &mut Context<Self>,
    ) {
        self.credentials.invalidate();
        let interactive = matches!(
            self.prompt(),
            Some(Prompt::Secret {
                request: SecretRequest::Interactive { .. },
                ..
            })
        );
        if !interactive {
            self.credentials.cancel_candidate();
        }
        if remember
            && self.vault_unlocked(cx)
            && let Some(Prompt::Secret {
                request, hop: None, ..
            }) = self.prompt()
            && request.is_storable()
        {
            self.credentials
                .remember_candidate(request.clone(), secret.clone());
        }
        self.answer_secret(Some(secret), cx);
    }
    pub(crate) fn cancel_credential_candidate(&mut self) {
        self.credentials.cancel_candidate();
    }
    pub(crate) fn save_authenticated_credential(&mut self, cx: &mut Context<Self>) {
        if !self.deps.source_current() {
            return;
        }
        let Some((request, secret)) = self.credentials.take_candidate() else {
            return;
        };
        let Some(provider) = self.deps.credentials() else {
            return;
        };
        let saved = provider.association();
        let spec = self.spec().clone();
        // Association is published only after the credential is saved.
        let future = provider
            .store()
            .save(spec.title.to_string(), &request, secret);
        let epoch = self.credentials.epoch();
        cx.spawn(async move |this, cx| {
            let result = future.await;
            let association = this.update(cx, |this, cx| {
                if !this.credentials.matches(epoch) {
                    return None;
                }
                match result {
                    Ok(id) => {
                        this.set_credential_id(id);
                        return Some(saved(&spec, id, cx));
                    }
                    Err(error) => this
                        .credentials
                        .set_message(Some(format!("Could not save credential: {error}"))),
                }
                cx.emit(TerminalEvent::Changed);
                None
            });
            if let Ok(Some(association)) = association {
                let result = association.await;
                let _ = this.update(cx, |this, cx| {
                    if !this.credentials.matches(epoch) {
                        return;
                    }
                    this.credentials.set_message(Some(match result {
                        Ok(()) if this.remembers_for_account() => {
                            "Kept in the account's vault: your other computers sign in with it too."
                                .into()
                        }
                        Ok(()) => "Credential saved in the encrypted vault.".into(),
                        Err(error) => format!(
                            "Credential saved; could not link it to connection history: {error}"
                        ),
                    }));
                    cx.emit(TerminalEvent::Changed);
                });
            }
        })
        .detach();
    }
}

impl Terminal {
    // ── Prompts ──────────────────────────────────────────────────────────────

    /// Answers a pending host key question.
    pub fn answer_host_key(&mut self, decision: HostKeyDecision, cx: &mut Context<Self>) {
        self.lifecycle.answer_host_key(decision);
        cx.emit(TerminalEvent::Changed);
    }

    /// Answers a pending request for a secret; `None` declines it.
    pub fn answer_secret(&mut self, secret: Option<Secret>, cx: &mut Context<Self>) {
        if secret.is_none() {
            self.cancel_credential_candidate();
        }
        self.lifecycle.answer_secret(secret);
        cx.emit(TerminalEvent::Changed);
    }
}

#[cfg(test)]
mod tests;
