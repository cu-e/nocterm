//! One `Watch` per open chat: its new items, the text its agent is writing and its settings,
//! told to the chat as session updates until the chat closes.

use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use nocterm_ai::images::ImageCollectionBudget;
use nocterm_ai::model::{
    auth::{PermissionChoice, PermissionEffect, PermissionOutcome, ProviderPermission},
    controls::Change,
    ids::ToolId,
    session::{SessionInfo, SessionNotice, SessionUpdate, TurnActivity},
    tools::{ToolChanges, ToolPatch},
};
use nocterm_ai::{AgentEvent, PermissionResponder};
use nocterm_hub_client::{ClientError, StatusCode};
use nocterm_hub_proto::v2;

use super::connector::{CallFailure, Inner, fresh};
use super::history::{HISTORY_PAGE, smaller_page};
use super::images::Pictures;
use super::options::ChatOptions;
use super::state::{ChatState, Output};

/// How long a broken stream waits before it is opened again.
const RETRY: Duration = Duration::from_secs(3);

const ALLOW: &str = "allow";
const ALLOW_IN_CHAT: &str = "allow_chat";
const DENY: &str = "deny";

/// The task that follows one chat. It holds the connection weakly: closing the chat or the
/// connection ends it.
pub(super) struct Follow {
    pub(super) inner: Weak<Inner>,
    pub(super) chat: String,
    pub(super) state: Arc<Mutex<ChatState>>,
    pub(super) options: Arc<Mutex<ChatOptions>>,
}

impl Follow {
    /// Follows the chat; `opening` are the questions a reopened chat left open, and `running`
    /// says a run was under way when it was read.
    pub(super) async fn run(self, opening: Vec<Output>, running: bool) {
        let mut first = Some((opening, running));
        // Reconnecting or rapidly replaying a backlog cannot multiply the
        // image bytes waiting in the connection's bounded event queue.
        let mut budget = ImageCollectionBudget::default();
        loop {
            let Some(inner) = self.inner.upgrade() else {
                return;
            };
            let after = self
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .last_seq();
            let stream = async {
                let client = fresh(&inner.captured).await.ok()?;
                let request = v2::WatchRequest {
                    chats_after_rev: 0,
                    open: vec![v2::OpenChat {
                        chat_id: self.chat.clone(),
                        after_seq: after,
                    }],
                };
                client
                    .chats()
                    .watch(request)
                    .await
                    .ok()
                    .map(|s| s.into_inner())
            }
            .await;
            drop(inner);
            if let Some(mut stream) = stream {
                if let Some((opening, running)) = first.take() {
                    if running {
                        self.notice(SessionUpdate::Turn(TurnActivity::Started {
                            prompt: Vec::new(),
                        }))
                        .await;
                    }
                    self.perform(opening).await;
                }
                let mut reload = false;
                while let Ok(Some(event)) = stream.message().await {
                    match self.event(event, &mut budget).await {
                        Next::Continue => {}
                        Next::Reopen => break,
                        Next::Reload => {
                            reload = true;
                            break;
                        }
                        Next::End => return,
                    }
                }
                drop(stream);
                if reload {
                    match self.recover_history(&mut budget).await {
                        Ok(true) => continue,
                        Err(CallFailure::Client(ClientError::Status {
                            code: StatusCode::NotFound,
                            ..
                        })) => {
                            self.deleted();
                            return;
                        }
                        _ => {}
                    }
                }
            }
            tokio::time::sleep(RETRY).await;
        }
    }

    async fn event(&self, event: v2::WatchEvent, budget: &mut ImageCollectionBudget) -> Next {
        use v2::watch_event::Event;
        let outputs = match event.event {
            Some(Event::Item(event)) if event.chat_id == self.chat => match event.item {
                Some(item) => {
                    let pictures = match self.pictures(std::slice::from_ref(&item), budget).await {
                        Ok(pictures) => pictures,
                        Err(_) => return Next::End,
                    };
                    self.state().item(&pictures, item)
                }
                None => Vec::new(),
            },
            Some(Event::Draft(draft)) if draft.chat_id == self.chat => {
                let update = self.state().draft(draft);
                if let Some(update) = update {
                    self.notice(update).await;
                }
                return Next::Continue;
            }
            Some(Event::Chat(chat)) if chat.id == self.chat => self.settings(&chat),
            Some(Event::ChatDeleted(id)) if id == self.chat => {
                self.deleted();
                return Next::End;
            }
            Some(Event::Account(changed))
                if changed.list == i32::from(v2::AccountList::Servers) =>
            {
                self.servers_changed().await;
                return Next::Continue;
            }
            Some(Event::Resync(resync)) if resync.chat_id == self.chat => return Next::Reload,
            Some(Event::Resync(_)) => return Next::Reopen,
            _ => Vec::new(),
        };
        self.perform(outputs).await;
        Next::Continue
    }

    async fn pictures(
        &self,
        items: &[v2::ChatItem],
        budget: &mut ImageCollectionBudget,
    ) -> Result<Pictures, CallFailure> {
        if !items
            .iter()
            .any(|item| matches!(item.body, Some(v2::chat_item::Body::User(_))))
        {
            return Ok(Pictures::default());
        }
        let wanted = {
            let state = self.state();
            items
                .iter()
                .rev()
                .filter(|item| state.needs_pictures(item))
                .collect::<Vec<_>>()
        };
        if wanted.is_empty() {
            return Ok(Pictures::default());
        }
        let captured = {
            let inner = self
                .inner
                .upgrade()
                .ok_or(nocterm_hubs_model::HubError::Stale)?;
            // Once the consumer takes the preceding batch, the transcript
            // has its own admission policy. Only queued bytes count here.
            if inner.events.is_empty() {
                *budget = ImageCollectionBudget::default();
            }
            inner.captured.clone()
        };
        let pictures = captured
            .observed
            .during(Pictures::load(
                &captured.client,
                wanted.into_iter(),
                budget,
                Duration::from_millis(750),
            ))
            .await?;
        Ok(pictures)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, ChatState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn deleted(&self) {
        if let Some(done) = self.state().abandon() {
            let _ = done.send(Err(nocterm_ai::AgentError::Io(
                "The chat was deleted.".into(),
            )));
        }
    }

    /// A chat-specific resync means Watch cannot replay this much history. Read bounded
    /// ascending windows using History's exclusive upper cursor and a fixed high-water mark.
    async fn recover_history(
        &self,
        budget: &mut ImageCollectionBudget,
    ) -> Result<bool, CallFailure> {
        let Some(captured) = self.inner.upgrade().map(|inner| inner.captured.clone()) else {
            return Ok(false);
        };
        let client = fresh(&captured).await?;
        let mut chats = client.chats();
        let last = captured
            .observed
            .during(chats.get_chat(v2::IdRequest {
                id: self.chat.clone(),
            }))
            .await??
            .into_inner()
            .last_seq;
        let start = self.state().last_seq();
        let mut after = start;
        let mut limit = HISTORY_PAGE;
        while after < last {
            let count = u64::from(limit).min(last - after) as u32;
            let end = after + u64::from(count);
            let before_seq = end
                .checked_add(1)
                .ok_or_else(|| CallFailure::Refused("Invalid Hub history position.".into()))?;
            let page = captured
                .observed
                .during(chats.history(v2::HistoryRequest {
                    chat_id: self.chat.clone(),
                    before_seq,
                    limit: count,
                }))
                .await?;
            let items = match page {
                Ok(page) => page.into_inner().items,
                Err(status) => {
                    let Some(smaller) = smaller_page(count, &status) else {
                        return Err(status.into());
                    };
                    limit = smaller;
                    continue;
                }
            };
            // Check the entire window before publishing, so a gap cannot advance Watch.
            if !items.iter().map(|item| item.seq).eq(after + 1..=end) {
                return Err(CallFailure::Refused("Incomplete Hub chat history.".into()));
            }
            let pictures = if end == last {
                self.pictures(&items, budget).await?
            } else {
                Pictures::default()
            };
            for item in items {
                let outputs = self.state().item(&pictures, item);
                self.perform(outputs).await;
            }
            after = end;
        }
        Ok(after > start)
    }

    /// A changed title, model or set of servers of the chat, told as metadata and options.
    fn settings(&self, chat: &v2::Chat) -> Vec<Output> {
        let mut options = self.options.lock().unwrap_or_else(PoisonError::into_inner);
        let mut outputs = Vec::new();
        if chat.title != options.title() && !chat.title.is_empty() {
            outputs.push(Output::notice(SessionUpdate::SessionInfoUpdate(
                SessionInfo {
                    title: Change::Set(chat.title.clone()),
                    activity: None,
                    meta: None,
                },
            )));
        }
        let differs = options.differs(chat);
        *options = options.stored(chat);
        if differs && let Some(inner) = self.inner.upgrade() {
            outputs.push(Output::notice(SessionUpdate::ConfigOptionUpdate(
                inner.config(&options),
            )));
        }
        outputs
    }

    /// The account's servers changed: they are listed again and the chat shows them.
    async fn servers_changed(&self) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        if inner.list_servers().await {
            let shown = inner.config(&self.options.lock().unwrap_or_else(PoisonError::into_inner));
            drop(inner);
            self.notice(SessionUpdate::ConfigOptionUpdate(shown)).await;
        }
    }

    async fn perform(&self, outputs: Vec<Output>) {
        for output in outputs {
            match output {
                Output::Notice(update) => self.notice(*update).await,
                Output::Permission {
                    approval,
                    call,
                    title,
                } => self.ask(approval, call, title).await,
                Output::Resolve(done, result) => {
                    let _ = done.send(result);
                }
            }
        }
    }

    async fn notice(&self, update: SessionUpdate) {
        let notice = SessionNotice::new(self.chat.clone(), update);
        self.send(AgentEvent::Session(notice)).await;
    }

    async fn send(&self, event: AgentEvent) -> bool {
        let (sender, observed, event) = {
            let Some(inner) = self.inner.upgrade() else {
                return false;
            };
            match inner.events.try_send(event) {
                Ok(()) => return true,
                Err(async_channel::TrySendError::Closed(_)) => return false,
                Err(async_channel::TrySendError::Full(event)) => {
                    (inner.events.clone(), inner.captured.observed.clone(), event)
                }
            }
        };
        matches!(observed.during(sender.send(event)).await, Ok(Ok(())))
    }

    /// Asks the person about a tool call and sends the answer to the hub. Any device may answer
    /// first; a later answer here changes nothing.
    async fn ask(&self, approval: String, call: String, title: String) {
        let (respond, answer) = PermissionResponder::channel();
        let request = ProviderPermission::new(
            self.chat.clone(),
            ToolPatch::new(ToolId::new(call), ToolChanges::default().title(title)),
            vec![
                PermissionChoice::new(ALLOW, "Allow", PermissionEffect::AllowOnce),
                PermissionChoice::new(
                    ALLOW_IN_CHAT,
                    "Allow in this chat",
                    PermissionEffect::AllowRemembered,
                ),
                PermissionChoice::new(DENY, "Deny", PermissionEffect::DenyOnce),
            ],
        );
        if !self.send(AgentEvent::Permission { request, respond }).await {
            return;
        }
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let chat = self.chat.clone();
        let captured = inner.captured.clone();
        inner.handle.spawn(async move {
            let Ok(PermissionOutcome::Selected(choice)) = answer.await else {
                return;
            };
            let decision = match choice.as_str() {
                ALLOW => v2::ApprovalDecision::AllowOnce,
                ALLOW_IN_CHAT => v2::ApprovalDecision::AllowChat,
                _ => v2::ApprovalDecision::Deny,
            };
            let Ok(client) = fresh(&captured).await else {
                return;
            };
            let request = v2::ResolveApprovalRequest {
                chat_id: chat,
                approval_id: approval,
                decision: decision.into(),
            };
            if let Err(status) = client.chats().resolve_approval(request).await {
                tracing::debug!(code = ?status.code(), "the approval was not taken");
            }
        });
    }
}

enum Next {
    Continue,
    Reopen,
    Reload,
    End,
}
