//! Scoped cache and serialized background listings of one Hub account.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use nocterm_hub_proto::v2;
use nocterm_hubs_model::source_identity::LegacyConfiguredAccount;
use tokio::runtime::Handle;

use super::{
    MAX_CHATS, call,
    list::{ChatList, Row},
    lock,
};
use crate::{chats::ChatHints, devices::Captured};

#[derive(Default)]
enum Refresh {
    #[default]
    Idle,
    Reading {
        next: Option<Captured>,
    },
}

pub(super) struct AccountChats {
    path: PathBuf,
    legacy: PathBuf,
    list: Mutex<ChatList>,
    refresh: Mutex<Refresh>,
}

impl AccountChats {
    pub(super) fn open(root: &Path, account: &LegacyConfiguredAccount) -> Self {
        let path = ChatList::path(root, account);
        let list = Mutex::new(ChatList::load(&path));
        Self {
            path,
            legacy: ChatList::legacy_path(root, account),
            list,
            refresh: Mutex::default(),
        }
    }

    pub(super) fn list(&self) -> MutexGuard<'_, ChatList> {
        lock(&self.list)
    }

    pub(super) fn save(&self, list: &mut ChatList) {
        list.save(&self.path);
    }

    pub(super) fn request(
        self: &Arc<Self>,
        captured: Captured,
        handle: &Handle,
        hints: Arc<ChatHints>,
    ) {
        let observed = captured.observed.clone();
        let Ok(Some(captured)) = observed.with_current(|| match &mut *lock(&self.refresh) {
            Refresh::Reading { next } => {
                *next = Some(captured);
                Ok(None)
            }
            state @ Refresh::Idle => {
                *state = Refresh::Reading { next: None };
                Ok(Some(captured))
            }
        }) else {
            return;
        };
        let entry = self.clone();
        let executor = handle.clone();
        handle.spawn(async move {
            entry.read_loop(captured, &executor, &hints).await;
        });
    }

    async fn read_loop(&self, mut captured: Captured, handle: &Handle, hints: &ChatHints) {
        loop {
            let owner = Arc::new(captured);
            let read = call(handle, &owner, |client| async move {
                let request = v2::ListChatsRequest {
                    cursor: String::new(),
                    limit: MAX_CHATS,
                };
                Ok(client.chats().list_chats(request).await?.into_inner().chats)
            })
            .await;
            if let Ok(chats) = read
                && self.publish(&owner, chats)
            {
                let _ = owner.observed.with_current(|| {
                    hints.raise(&owner.hub);
                    Ok(())
                });
            }
            let mut state = lock(&self.refresh);
            if let Refresh::Reading { next } = &mut *state
                && let Some(next) = next.take()
            {
                captured = next;
            } else {
                *state = Refresh::Idle;
                break;
            }
        }
    }

    fn publish(&self, owner: &Captured, chats: Vec<v2::Chat>) -> bool {
        let rows: Vec<_> = chats.iter().map(Row::of).collect();
        let mut list = self.list();
        let legacy =
            (!list.has_snapshot() && !rows.is_empty()).then(|| ChatList::load(&self.legacy));
        let updated = owner.observed.with_current(|| {
            let changed = list.replace(rows);
            if let Some(legacy) = legacy {
                list.recover_aliases(legacy);
            }
            Ok(changed)
        });
        if let Ok(changed) = updated {
            self.save(&mut list);
            changed
        } else {
            false
        }
    }
}
