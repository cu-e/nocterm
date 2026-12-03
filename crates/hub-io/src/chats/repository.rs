//! The history of a hub window: the local chats of its account and the hub's chats.
//!
//! Local chats stay in the local repository. Chats of hub agents live on the hub: the list
//! comes from `ListChats` and is kept in a private file per account, so it shows at once after a
//! restart and while the hub cannot be reached; a hub chat's transcript comes from the hub
//! when the chat opens. Renaming, pinning and deleting a hub chat goes to the hub. A hub chat
//! started on this device keeps the id the chat had here; the file remembers which hub chat
//! that is.

mod list;
mod refresh;

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nocterm_ai::agents::AgentLaunch;
use nocterm_ai::history::{ChatSummary, ContextId, MAX_RESTORED, SavedChat, SharedChat};
use nocterm_ai::local_environment::{ChatScope, LocalEnvironment};
use nocterm_ai::storage::{
    AgentStorageError, ChatRepository, PreparedChatBytes, PreparedChatLoad, StorageFuture,
};
use nocterm_hub_proto::v2;
use nocterm_hubs_model::HubId;
use nocterm_hubs_model::source_identity::{LegacyConfiguredAccount, LocalAccountPartition};
use tokio::runtime::Handle;

use self::list::{ChatList, Row};
use self::refresh::AccountChats;
use super::ChatHints;
use super::connector::call;
use crate::devices::Captured;
use crate::links::HubLinks;
use crate::pool::Pool;

/// The most chats of a hub the history lists.
const MAX_CHATS: u32 = 500;

/// Puts the chats of hub agents beside the local history of hub windows.
pub struct HubChatRepository {
    local: Arc<dyn ChatRepository>,
    handle: Handle,
    pool: Arc<Pool>,
    root: PathBuf,
    hints: Arc<ChatHints>,
    lists: Mutex<HashMap<LegacyConfiguredAccount, Arc<AccountChats>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The account whose remote chats belong beside the local history of `scope`.
fn account_of(scope: &ChatScope) -> Option<&LegacyConfiguredAccount> {
    match scope.environment() {
        LocalEnvironment::HubAccount(LocalAccountPartition::LegacyConfigured(account)) => {
            Some(account)
        }
        _ => None,
    }
}

impl HubChatRepository {
    /// Hub chats beside `local`, with separate private lists per account under `root`.
    pub fn new(links: &HubLinks, local: Arc<dyn ChatRepository>, root: PathBuf) -> Self {
        let (handle, pool) = links.agent_parts();
        Self {
            local,
            handle,
            pool,
            root,
            hints: links.chat_hints(),
            lists: Mutex::default(),
        }
    }

    fn list(&self, account: &LegacyConfiguredAccount) -> Arc<AccountChats> {
        let mut lists = lock(&self.lists);
        if let Some(list) = lists.get(account) {
            return list.clone();
        }
        lists.retain(|key, list| key.hub() != account.hub() || Arc::strong_count(list) > 1);
        let list = Arc::new(AccountChats::open(&self.root, account));
        lists.insert(account.clone(), list.clone());
        list
    }

    fn capture(&self, account: &LegacyConfiguredAccount) -> Option<Captured> {
        let captured = Captured::new(self.pool.clone(), account.hub()).ok()?;
        let subject = captured.observed.original_subject().ok()??;
        let scope = crate::account::source::partition_of(account.hub(), subject.account()).ok()?;
        matches!(scope, LocalAccountPartition::LegacyConfigured(owner) if &owner == account)
            .then_some(captured)
    }

    /// A hub chat as a saved chat without transcript: the session reopens on the hub.
    fn hub_chat(
        &self,
        scope: &ChatScope,
        account: &LegacyConfiguredAccount,
        id: &str,
    ) -> Option<SavedChat> {
        self.list(account)
            .list()
            .row_for(id)
            .map(|row| saved_chat(row, scope, account.hub(), id))
    }

    /// Sends what changed of a hub chat's name or pin to the hub.
    fn publish(&self, account: &LegacyConfiguredAccount, chat: &SharedChat) {
        let header = &chat.metadata.header;
        let list = self.list(account);
        let changes = {
            let mut cache = list.list();
            if let Some(session) = &chat.metadata.session_id {
                cache.remember(&header.id, session);
            }
            let Some(row) = cache.row_for(&header.id) else {
                return;
            };
            let rename = header
                .name
                .as_ref()
                .filter(|name| !name.is_empty() && **name != row.title);
            let pin = (header.pinned != row.pinned).then_some(header.pinned);
            let changes =
                (rename.is_some() || pin.is_some()).then(|| (row.id.clone(), rename.cloned(), pin));
            if let Some((id, rename, pin)) = &changes {
                cache.apply(id, rename.as_deref(), *pin);
            }
            list.save(&mut cache);
            changes
        };
        let Some((id, rename, pin)) = changes else {
            return;
        };
        let Some(captured) = self.capture(account) else {
            return;
        };
        let captured = Arc::new(captured);
        let sent = call(&self.handle, &captured, move |client| async move {
            if let Some(title) = rename {
                let request = v2::RenameChatRequest {
                    id: id.clone(),
                    title,
                };
                client.chats().rename_chat(request).await?;
            }
            if let Some(pinned) = pin {
                client
                    .chats()
                    .pin_chat(v2::PinChatRequest { id, pinned })
                    .await?;
            }
            Ok(())
        });
        self.handle.spawn(async move {
            if let Err(error) = sent.await {
                tracing::warn!(%error, "the hub did not take the chat's new name or pin");
            }
        });
    }

    fn read_catalog(&self, scope: ChatScope, refresh: bool) -> StorageFuture<Vec<ChatSummary>> {
        let local = if refresh {
            self.local.catalog_in(scope.clone())
        } else {
            self.local.catalog_cached_in(scope.clone())
        };
        let Some(account) = account_of(&scope) else {
            return local;
        };
        let list = self.list(account);
        if refresh && let Some(captured) = self.capture(account) {
            list.request(captured, &self.handle, self.hints.clone());
        }
        let hub = account.hub().clone();
        Box::pin(async move {
            let rows = local.await?;
            Ok(merge_catalog(rows, &list.list(), &scope, &hub))
        })
    }
}

impl ChatRepository for HubChatRepository {
    fn prepare_load_in(
        &self,
        scope: ChatScope,
        id: String,
    ) -> StorageFuture<Box<dyn PreparedChatLoad>> {
        let Some(account) = account_of(&scope) else {
            return self.local.prepare_load_in(scope, id);
        };
        let Some(chat) = self.hub_chat(&scope, account, &id) else {
            return self.local.prepare_load_in(scope, id);
        };
        Box::pin(async move {
            let bytes = nocterm_ai::history::encode(&chat)?;
            let prepared = PreparedChatBytes::new(bytes, scope, id, Some(chat.version))?;
            Ok(Box::new(prepared) as Box<dyn PreparedChatLoad>)
        })
    }

    fn catalog_in(&self, scope: ChatScope) -> StorageFuture<Vec<ChatSummary>> {
        self.read_catalog(scope, true)
    }

    fn catalog_cached_in(&self, scope: ChatScope) -> StorageFuture<Vec<ChatSummary>> {
        self.read_catalog(scope, false)
    }

    fn load_in(&self, scope: ChatScope, id: String) -> StorageFuture<SavedChat> {
        match account_of(&scope).and_then(|account| self.hub_chat(&scope, account, &id)) {
            Some(chat) => Box::pin(async move { Ok(chat) }),
            None => self.local.load_in(scope, id),
        }
    }

    fn delete_in(&self, scope: ChatScope, id: String) -> StorageFuture<()> {
        let local = self.local.delete_in(scope.clone(), id.clone());
        let Some(account) = account_of(&scope) else {
            return local;
        };
        let list = self.list(account);
        let chat = {
            let mut cache = list.list();
            let Some(chat) = cache.forget(&id) else {
                return local;
            };
            list.save(&mut cache);
            chat
        };
        let deleted = self.capture(account).map(|captured| {
            call(&self.handle, &Arc::new(captured), |client| async move {
                client
                    .chats()
                    .delete_chat(v2::IdRequest { id: chat })
                    .await?;
                Ok(())
            })
        });
        Box::pin(async move {
            if let Some(deleted) = deleted
                && let Err(error) = deleted.await
            {
                tracing::warn!(%error, "the hub did not delete the chat");
            }
            match local.await {
                Ok(()) | Err(AgentStorageError::NotFound(_)) => Ok(()),
                Err(error) => Err(error),
            }
        })
    }

    fn catalog(&self, scope: ContextId) -> StorageFuture<Vec<ChatSummary>> {
        self.local.catalog(scope)
    }

    fn load(&self, scope: ContextId, id: String) -> StorageFuture<SavedChat> {
        self.local.load(scope, id)
    }

    fn save(&self, chat: Arc<SharedChat>) -> StorageFuture<()> {
        let scope = chat.metadata.header.chat_scope();
        match account_of(&scope) {
            Some(account) if nocterm_ai::agents::is_hub_agent(&chat.metadata.header.agent_id) => {
                self.publish(account, &chat);
                Box::pin(async { Ok(()) })
            }
            _ => self.local.save(chat),
        }
    }

    fn delete(&self, scope: ContextId, id: String) -> StorageFuture<()> {
        self.local.delete(scope, id)
    }
}

fn merge_catalog(
    mut local: Vec<ChatSummary>,
    list: &ChatList,
    scope: &ChatScope,
    hub: &HubId,
) -> Vec<ChatSummary> {
    let mut remote: Vec<_> = list.catalog_rows().collect();
    if !local.is_empty() {
        let remote_ids: HashSet<_> = remote.iter().map(|(id, _)| *id).collect();
        local.retain(|row| !remote_ids.contains(row.id.as_str()));
    }
    remote.sort_by_key(|(_, row)| Reverse((row.pinned, row.updated())));
    local.extend(
        remote
            .into_iter()
            .take(MAX_RESTORED)
            .map(|(id, row)| ChatSummary::from_chat(&saved_chat(row, scope, hub, id))),
    );
    local.sort_by_key(|row| Reverse((row.pinned, row.updated)));
    local.truncate(MAX_RESTORED);
    local
}

/// The hub row as a saved chat without transcript: the session reopens on the hub.
fn saved_chat(row: &Row, scope: &ChatScope, hub: &HubId, id: &str) -> SavedChat {
    let agent = AgentLaunch::hub_agent(hub.clone(), row.agent_id.clone(), row.agent_name.clone());
    let mut chat =
        SavedChat::for_environment(agent.id, id.to_owned(), row.updated(), scope.clone());
    chat.header.title = Some(row.title.clone()).filter(|title| !title.is_empty());
    chat.header.pinned = row.pinned;
    chat.session_id = Some(row.id.clone());
    chat
}

#[cfg(test)]
mod tests;
