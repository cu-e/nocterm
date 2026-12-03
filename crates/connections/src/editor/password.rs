//! The password a connection signs in with: typed here to keep it in the window's vault, or one
//! the vault already keeps, which may sign in to other servers as well.
//!
//! [`PasswordField`] owns the typed text, the chosen record, the vault's list of passwords and
//! the search that narrows it; the editor reads them when it saves and decides what to keep or
//! attach.
use crate::{SavedPassword, SavedPasswords};
use gpui_kit::{
    AppContext as _, Context, Entity, ScrollStrategy, Subscription, Task, UniformListScrollHandle,
    Window,
    component::input::{InputEvent, InputState},
};
use nocterm_session::{CredentialId, Secret};
use std::sync::Arc;

pub(super) struct PasswordField {
    passwords: Arc<dyn SavedPasswords>,
    /// A new password to keep; empty keeps the chosen one.
    input: Entity<InputState>,
    /// The saved password the connection signs in with, until another is chosen or it is
    /// forgotten.
    chosen: Option<CredentialId>,
    listed: Vec<ListedPassword>,
    /// Positions within `listed`. With no query, every position is visible.
    matches: Option<Vec<usize>>,
    normalized_query: String,
    scroll: UniformListScrollHandle,
    /// What the list is narrowed to.
    query: Entity<InputState>,
    /// Bumped by every listing, so that a superseded answer is dropped.
    epoch: u64,
    listing: Option<Task<()>>,
    _query_changed: Subscription,
}

struct ListedPassword {
    record: SavedPassword,
    normalized_label: String,
}

impl PasswordField {
    pub(super) fn new(
        passwords: Arc<dyn SavedPasswords>,
        chosen: Option<CredentialId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Password")
                .masked(true)
        });
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search saved passwords"));
        let query_changed = cx.subscribe(&query, |this, query, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let normalized = query.read(cx).value().trim().to_lowercase();
                if this.normalized_query != normalized {
                    this.normalized_query = normalized;
                    this.update_matches();
                    this.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
                    cx.notify();
                }
            }
        });
        Self {
            passwords,
            input,
            chosen,
            listed: Vec::new(),
            matches: None,
            normalized_query: String::new(),
            scroll: UniformListScrollHandle::new(),
            query,
            epoch: 0,
            listing: None,
            _query_changed: query_changed,
        }
    }

    pub(super) fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    pub(super) fn chosen(&self) -> Option<CredentialId> {
        self.chosen
    }

    pub(super) fn has_saved_passwords(&self) -> bool {
        !self.listed.is_empty()
    }

    pub(super) fn query(&self) -> &Entity<InputState> {
        &self.query
    }

    pub(super) fn scroll(&self) -> UniformListScrollHandle {
        self.scroll.clone()
    }

    pub(super) fn matching_count(&self) -> usize {
        self.matches.as_ref().map_or(self.listed.len(), Vec::len)
    }

    /// A filtered row with its original position for the editor's element ID.
    pub(super) fn matching_password(&self, position: usize) -> Option<(usize, &SavedPassword)> {
        let index = match &self.matches {
            Some(matches) => *matches.get(position)?,
            None => position,
        };
        self.listed.get(index).map(|row| (index, &row.record))
    }

    fn update_matches(&mut self) {
        if self.normalized_query.is_empty() {
            self.matches = None;
            return;
        }
        let matches = self.matches.get_or_insert_with(Vec::new);
        matches.clear();
        matches.extend(self.listed.iter().enumerate().filter_map(|(index, row)| {
            row.normalized_label
                .contains(&self.normalized_query)
                .then_some(index)
        }));
    }

    /// The saved password the connection signs in with, as listed.
    pub(super) fn chosen_listed(&self) -> Option<&SavedPassword> {
        let chosen = self.chosen?;
        self.listed
            .iter()
            .map(|row| &row.record)
            .find(|password| password.id == chosen)
    }

    /// The password typed to keep, if any.
    pub(super) fn typed(&self, cx: &gpui_kit::App) -> Option<Secret> {
        let typed = self.input.read(cx).value().to_string();
        (!typed.is_empty()).then(|| Secret::new(typed))
    }

    /// Signs in with a password from the current vault list; a typed one is dropped.
    pub(super) fn choose(&mut self, id: CredentialId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.listed.iter().any(|row| row.record.id == id) {
            return;
        }
        self.chosen = Some(id);
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    /// Unlinks the saved password: the connection asks for it again.
    pub(super) fn forget(&mut self, cx: &mut Context<Self>) {
        self.chosen = None;
        cx.notify();
    }

    /// Reads the vault's passwords again; a vault that cannot list them offers none.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.epoch = self.epoch.wrapping_add(1);
        let epoch = self.epoch;
        let listed = self.passwords.list();
        self.listing = Some(cx.spawn(async move |this, cx| {
            let listed = listed.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                if this.epoch == epoch {
                    this.listed = listed
                        .into_iter()
                        .map(|record| ListedPassword {
                            normalized_label: record.label.to_lowercase(),
                            record,
                        })
                        .collect();
                    this.update_matches();
                    cx.notify();
                }
            });
        }));
    }
}
