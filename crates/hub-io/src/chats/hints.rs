//! Hints that a hub's chat list changed on this device: a refreshed list that differs from the
//! kept one. Watchers of the chat list hear them beside the hub's own changes.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError, Weak},
};

use nocterm_hubs_model::HubId;
use tokio::sync::watch;

#[derive(Default)]
pub(crate) struct ChatHints {
    hubs: Mutex<HashMap<HubId, Weak<watch::Sender<()>>>>,
}

impl ChatHints {
    pub(crate) fn raise(&self, hub: &HubId) {
        let sender = self
            .hubs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(hub)
            .and_then(Weak::upgrade);
        if let Some(sender) = sender {
            let _ = sender.send(());
        }
    }

    pub(crate) fn subscribe(&self, hub: &HubId) -> ChatHintSubscription {
        let mut hubs = self.hubs.lock().unwrap_or_else(PoisonError::into_inner);
        hubs.retain(|_, sender| sender.strong_count() != 0);
        let slot = hubs.entry(hub.clone()).or_default();
        let sender = slot.upgrade().unwrap_or_else(|| {
            let sender = Arc::new(watch::channel(()).0);
            *slot = Arc::downgrade(&sender);
            sender
        });
        ChatHintSubscription {
            receiver: sender.subscribe(),
            _sender: sender,
        }
    }
}

pub(crate) struct ChatHintSubscription {
    receiver: watch::Receiver<()>,
    /// The channel lives as long as any watch for its hub.
    _sender: Arc<watch::Sender<()>>,
}

impl ChatHintSubscription {
    pub(crate) async fn changed(&mut self) {
        let _ = self.receiver.changed().await;
    }
}
