//! Durable chat transitions own semantic revisions; capture only hands off existing intent.
use gpui::Task;
use nocterm_ai::model::content::Content;
use nocterm_ai::model::session::SessionUpdate;
use nocterm_ai::model::usage::TokenTotals;
use nocterm_ai::{
    execution_origin::ChatKey,
    history::{HistoryCodecError, SavedChat, SharedChat},
    thread::{Entry, ThreadChange, ThreadState},
};
use std::{collections::HashSet, sync::Arc};
mod budget;
mod metadata;
mod revision;
mod transcript;
use budget::BudgetState;
use metadata::{Identity, Metadata};
pub(super) use metadata::{Inputs, Resume};
use revision::PersistenceState;
pub(super) use transcript::ToolMetadataPatch;
use transcript::Transcript;

pub struct ChatDocument {
    identity: Identity,
    metadata: Metadata,
    transcript: Transcript,
    transcript_generation: u64,
    persistence: PersistenceState,
    budget: BudgetState,
    changed_rows: HashSet<usize>,
    draft_debounce: Option<Task<()>>,
}
pub(super) struct DocumentRestart {
    identity: Identity,
    metadata: Metadata,
    transcript: Transcript,
    persistence: PersistenceState,
}
impl DocumentRestart {
    pub(super) fn key(&self) -> &ChatKey {
        self.identity.key()
    }
    pub(super) fn agent_id(&self) -> &str {
        self.identity.agent()
    }
}
impl ChatDocument {
    pub(super) fn new(agent: String, key: ChatKey, updated: u64) -> Self {
        Self {
            identity: Identity::new(
                agent,
                key,
                nocterm_ai::history::TranscriptVersion::ENVIRONMENT.wire(),
            ),
            metadata: Metadata::new(updated),
            transcript: Transcript::default(),
            transcript_generation: 0,
            persistence: PersistenceState::default(),
            budget: BudgetState::default(),
            changed_rows: HashSet::new(),
            draft_debounce: None,
        }
    }
    pub(super) fn restarted(data: DocumentRestart) -> Self {
        let mut document = Self::new(
            data.identity.agent().into(),
            data.identity.key().clone(),
            data.metadata.updated(),
        );
        document.hydrate_restart(data);
        document
    }
    pub(super) fn fork_created(&mut self) {
        self.persistence.fork_created();
    }
    pub fn agent_id(&self) -> &str {
        self.identity.agent()
    }
    pub fn key(&self) -> &ChatKey {
        self.identity.key()
    }
    pub fn chat_id(&self) -> &str {
        self.identity.id()
    }
    pub fn name(&self) -> Option<&str> {
        self.metadata.name()
    }
    pub fn pinned(&self) -> bool {
        self.metadata.pinned()
    }
    pub fn updated(&self) -> u64 {
        self.metadata.updated()
    }
    pub fn pending_history(&self) -> bool {
        self.metadata.pending_history()
    }
    pub fn transcript(&self) -> &ThreadState {
        self.transcript.state()
    }
    /// Within one generation, existing agent and thought text and user parts only grow by appending.
    pub fn transcript_generation(&self) -> u64 {
        self.transcript_generation
    }
    fn install_transcript(&mut self, transcript: Transcript) {
        self.transcript = transcript;
        self.transcript_generation = self.transcript_generation.wrapping_add(1);
    }
    pub fn entries(&self) -> &[Entry] {
        &self.transcript().entries
    }
    pub fn desired_revision(&self) -> u64 {
        self.persistence.desired()
    }
    pub fn published_revision(&self) -> u64 {
        self.persistence.published_revision()
    }
    pub fn persistence_error(&self) -> Option<&crate::runtime::AgentPersistenceError> {
        self.persistence.failure()
    }
    pub fn history_present(&self) -> bool {
        self.persistence.history_present()
    }
    pub fn draft_changed(&self) -> bool {
        self.persistence.draft_changed()
    }
    pub fn clean(&self) -> bool {
        self.persistence.clean()
    }
    fn changed(&mut self, now: u64, draft: bool) {
        self.persistence.changed(draft);
        self.metadata.timestamp(now);
    }
    pub(super) fn imported_clean(&mut self, chat: &mut SavedChat, pending: bool) {
        self.identity = Identity::new(
            chat.header.agent_id.clone(),
            ChatKey::from_header(&chat.header),
            chat.version,
        );
        self.metadata = Metadata::restored(
            chat.header.name.take(),
            chat.header.pinned,
            chat.header.updated,
            pending,
        );
        self.budget = BudgetState::restored(chat.prepared_budget());
        self.install_transcript(Transcript::restored(
            std::mem::take(&mut chat.entries),
            std::mem::take(&mut chat.times),
            chat.header.title.take(),
        ));
        self.persistence.imported_clean();
        self.persistence.begin_hydration();
        self.draft_debounce = None;
        self.changed_rows.clear();
    }
    pub(super) fn imported_with_overlay(
        &mut self,
        chat: &mut SavedChat,
        pending: bool,
        updated: u64,
    ) {
        let persistence = std::mem::take(&mut self.persistence);
        self.imported_clean(chat, pending);
        self.persistence = persistence;
        self.persistence.begin_hydration();
        self.metadata.timestamp(updated);
    }
    pub(super) fn archived_clean(&mut self, summary: &nocterm_ai::history::ChatSummary) {
        self.identity = Identity::new(
            summary.agent_id.clone(),
            ChatKey::from_summary(summary),
            summary.transcript_version().wire(),
        );
        self.metadata =
            Metadata::restored(summary.name.clone(), summary.pinned, summary.updated, false);
        self.persistence.imported_clean();
    }
    pub(super) fn establish_clean_inputs(&mut self, input: &Inputs<'_>) {
        if self.clean() || !self.persistence.inputs_ready() {
            self.persistence.remember_inputs(input);
        }
    }
    pub(super) fn accept_inputs(&mut self, input: &Inputs<'_>, now: u64, draft: bool) -> bool {
        if self.persistence.inputs_match(input) {
            return false;
        }
        self.persistence.remember_inputs(input);
        if !self.history_present()
            && self.name().is_none()
            && !self.pinned()
            && self.entries().is_empty()
            && !input.has_content()
        {
            return false;
        }
        self.changed(now, draft);
        true
    }
    pub(super) fn rename(&mut self, name: Option<String>, now: u64) -> bool {
        if !self.metadata.rename(name) {
            return false;
        }
        self.changed(now, false);
        true
    }
    pub(super) fn pin(&mut self, pinned: bool, now: u64) -> bool {
        if !self.metadata.pin(pinned) {
            return false;
        }
        self.changed(now, false);
        true
    }
    pub(super) fn set_pending_history(&mut self, pending: bool, now: u64) -> bool {
        if !self.metadata.pending(pending) {
            return false;
        }
        self.changed(now, false);
        true
    }
    pub(super) fn edited_archived_draft(&mut self, now: u64) {
        self.changed(now, true);
    }
    pub(super) fn apply_transcript(
        &mut self,
        update: SessionUpdate,
        now: u64,
    ) -> Result<(ThreadChange, Option<usize>), HistoryCodecError> {
        let (change, semantic, row) = self.transcript.apply(update, now)?;
        if semantic {
            self.changed(now, false);
        }
        Ok((change, row))
    }
    /// Adds a prompt another device sent as user rows, marked for redraw.
    pub(super) fn append_prompt(
        &mut self,
        prompt: &[Content],
        now: u64,
    ) -> Result<(), HistoryCodecError> {
        let first = self.entries().len();
        for part in prompt.iter().cloned() {
            self.apply_transcript(SessionUpdate::UserMessageChunk(part), now)?;
        }
        for row in first..self.entries().len() {
            self.mark_row(row);
        }
        Ok(())
    }
    /// Shows the agent's own record of the conversation in place of the saved transcript.
    pub(super) fn replace_history(
        &mut self,
        updates: Vec<SessionUpdate>,
        now: u64,
    ) -> Result<(), HistoryCodecError> {
        let next = self.transcript.replaced(updates, now)?;
        let rows = self.entries().len().max(next.state().entries.len());
        self.install_transcript(next);
        for row in 0..rows {
            self.mark_row(row);
        }
        self.changed(now, false);
        Ok(())
    }
    pub(super) fn append_user(
        &mut self,
        content: Vec<Content>,
        now: u64,
        input: &Inputs<'_>,
    ) -> Result<(), HistoryCodecError> {
        self.transcript.append_user(content, now)?;
        self.persistence.remember_inputs(input);
        self.mark_row(self.entries().len() - 1);
        self.changed(now, false);
        Ok(())
    }
    pub(super) fn tokens(&mut self, usage: Option<TokenTotals>) {
        self.transcript.tokens(usage);
    }
    pub(super) fn patch_tool_rows(&mut self, patches: Vec<ToolMetadataPatch>, now: u64) {
        let first = SavedChat::saved_entry_start(self.entries().len());
        let mut semantic = false;
        for patch in patches {
            let row = patch.row();
            if self.transcript.patch_tool(patch) {
                self.mark_row(row);
                semantic |= row >= first;
            }
        }
        if semantic {
            self.changed(now, false);
        }
    }
    pub(super) fn finish_pending_tools(&mut self, now: u64) {
        let first = SavedChat::saved_entry_start(self.entries().len());
        let rows = self.transcript.finish_pending_tools();
        let semantic = rows.iter().any(|row| *row >= first);
        for row in rows {
            self.mark_row(row);
        }
        if semantic {
            self.changed(now, false);
        }
    }
    pub fn take_changed_rows(&mut self) -> HashSet<usize> {
        std::mem::take(&mut self.changed_rows)
    }
    pub fn has_changed_rows(&self) -> bool {
        !self.changed_rows.is_empty()
    }
    pub(super) fn mark_row(&mut self, row: usize) {
        self.changed_rows.insert(row);
        self.budget.mark(row);
    }
    pub(super) fn refresh_budget(&mut self) -> Result<(), HistoryCodecError> {
        self.budget.refresh(&self.transcript.state().entries)
    }
    pub fn resident_bytes(&self) -> usize {
        self.transcript
            .resident_bytes()
            .max(self.budget.resident_bytes())
    }
    pub(super) fn validate_candidate(
        &mut self,
        metadata: &SavedChat,
        encoded: impl Iterator<Item = usize>,
        memory: impl Iterator<Item = usize>,
    ) -> Result<(), HistoryCodecError> {
        self.refresh_budget()?;
        self.budget.validate(metadata, encoded, memory)
    }
    pub(super) fn metadata(&self, input: &Inputs<'_>) -> SavedChat {
        let mut chat = SavedChat::for_environment(
            self.agent_id().into(),
            self.chat_id().into(),
            self.updated(),
            self.key().chat_scope(),
        );
        chat.version = self.identity.wire_version();
        chat.header.name = self.name().map(str::to_owned);
        chat.header.pinned = self.pinned();
        chat.header.title = self.transcript().title.clone();
        chat.pending_history = self.pending_history();
        chat.times = SavedChat::bounded_times(self.entries().len(), &self.transcript().times);
        input.metadata(&mut chat);
        chat
    }
    pub(super) fn fork_capacity(
        &self,
        input: &Inputs<'_>,
        len: usize,
    ) -> Result<usize, HistoryCodecError> {
        let end = len.min(self.entries().len());
        if end > nocterm_ai::history::MAX_SAVED_ENTRIES {
            return Err(HistoryCodecError::CollectionLimit);
        }
        Ok(self.snapshot_capacity(input)?.saturating_add(
            nocterm_ai::history::retained_value_bytes(&&self.entries()[..end])?,
        ))
    }
    pub(super) fn restart_capacity(&self, input: &Inputs<'_>) -> Result<usize, HistoryCodecError> {
        let state = self.transcript();
        let plan = state.plan.as_ref().map_or(0, |plan| {
            plan.entries.iter().fold(0usize, |total, entry| {
                total
                    .saturating_add(512)
                    .saturating_add(entry.content.len().saturating_mul(2))
            })
        });
        let meta = state
            .usage
            .as_ref()
            .and_then(|usage| usage.meta.as_ref())
            .map(nocterm_ai::history::retained_value_bytes)
            .transpose()?
            .unwrap_or(0);
        Ok(self
            .snapshot_capacity(input)?
            .saturating_add(nocterm_ai::history::retained_value_bytes(&state.entries)?)
            .saturating_add(plan)
            .saturating_add(meta))
    }
    pub(super) fn snapshot_capacity(&self, input: &Inputs<'_>) -> Result<usize, HistoryCodecError> {
        use nocterm_ai::history::retained_value_bytes;
        // The transcript-free snapshot uses the same counter as the retained
        // snapshot, so header, scope, environment, inputs, queue and times are
        // exact. Rows are counted in place, before any transcript is cloned; the
        // fixed 64KiB covers the catalog preview drawn from them.
        let start = SavedChat::saved_entry_start(self.entries().len());
        let frame = SharedChat {
            metadata: self.metadata(input),
            queue: input.queue(),
        }
        .retained_bytes()?;
        Ok((64usize * 1024)
            .saturating_add(frame)
            .saturating_add(retained_value_bytes(&&self.entries()[start..])?))
    }
    pub(super) fn snapshot(&self, input: &Inputs<'_>) -> Option<Arc<SharedChat>> {
        if !self.pinned()
            && self.name().is_none()
            && self.entries().is_empty()
            && !input.has_content()
        {
            return None;
        }
        let mut metadata = self.metadata(input);
        metadata.entries = SavedChat::bounded_entries(self.entries());
        Some(Arc::new(SharedChat {
            metadata,
            queue: input.queue(),
        }))
    }
    pub(super) fn needs_candidate(&self) -> bool {
        !self.clean() && !self.persistence.has_current_candidate()
    }
    pub(super) fn current_snapshot(&self) -> Option<Arc<SharedChat>> {
        self.persistence.current_snapshot()
    }
    pub(super) fn existing_offer(&self) -> Option<(Arc<SharedChat>, u64)> {
        self.persistence.capture_pending()
    }
    #[cfg(test)]
    pub(super) fn propose_candidate(
        &mut self,
        input: &Inputs<'_>,
    ) -> Option<(Arc<SharedChat>, u64)> {
        if self.clean() {
            return None;
        }
        if self.persistence.has_current_candidate() {
            return self.persistence.capture_pending();
        }
        let snapshot = self.candidate_snapshot(input)?;
        self.adopt_candidate(input, snapshot)
    }
    pub(super) fn candidate_snapshot(&self, input: &Inputs<'_>) -> Option<Arc<SharedChat>> {
        self.snapshot(input).or_else(|| {
            self.history_present().then(|| {
                Arc::new(SharedChat {
                    metadata: self.metadata(input),
                    queue: Vec::new(),
                })
            })
        })
    }
    pub(super) fn adopt_candidate(
        &mut self,
        input: &Inputs<'_>,
        snapshot: Arc<SharedChat>,
    ) -> Option<(Arc<SharedChat>, u64)> {
        self.persistence.remember_inputs(input);
        self.persistence.prepare(snapshot);
        self.persistence.capture_pending()
    }
    pub(super) fn capture_patch(
        &mut self,
        snapshot: Arc<SharedChat>,
    ) -> Option<(Arc<SharedChat>, u64)> {
        if self.clean() {
            return None;
        }
        self.persistence.prepare(snapshot);
        self.persistence.capture_pending()
    }
    pub(super) fn mark_normal_offer(&mut self, revision: u64) -> bool {
        self.persistence.mark_normal_offer(revision)
    }
    pub(super) fn acknowledge_admission(&mut self, revision: u64) {
        self.persistence.acknowledge_admission(revision);
        if revision == self.desired_revision() {
            self.draft_debounce = None;
        }
    }
    pub(super) fn published(&mut self, revision: u64) -> bool {
        self.persistence.published(revision)
    }
    pub(super) fn failed(
        &mut self,
        revision: u64,
        error: crate::runtime::AgentPersistenceError,
    ) -> bool {
        self.persistence.failed(revision, error)
    }
    pub(super) fn has_debounce(&self) -> bool {
        self.draft_debounce.is_some()
    }
    pub(super) fn replace_debounce(&mut self, task: Task<()>) {
        self.draft_debounce = Some(task);
    }
    pub(super) fn cancel_debounce(&mut self) {
        self.draft_debounce = None;
    }
    pub(super) fn evict_clean(&mut self) -> bool {
        if !self.clean() || self.draft_changed() {
            return false;
        }
        self.install_transcript(Transcript::default());
        self.budget = BudgetState::default();
        self.changed_rows.clear();
        true
    }
    pub(super) fn release_disabled(&mut self) -> bool {
        if !self.clean() && !self.persistence.writer_owns_current() {
            return false;
        }
        self.install_transcript(Transcript::default());
        self.budget = BudgetState::default();
        self.changed_rows.clear();
        true
    }
    pub(super) fn restart_snapshot(&self) -> DocumentRestart {
        DocumentRestart {
            identity: self.identity.clone(),
            metadata: self.metadata.clone(),
            transcript: self.transcript.clone(),
            persistence: self.persistence.restart_snapshot(),
        }
    }
    pub(super) fn hydrate_restart(&mut self, data: DocumentRestart) {
        self.identity = data.identity;
        self.metadata = data.metadata;
        self.install_transcript(data.transcript);
        self.persistence = data.persistence;
        self.budget = BudgetState::default();
        self.draft_debounce = None;
    }
}

#[cfg(test)]
mod tests;
