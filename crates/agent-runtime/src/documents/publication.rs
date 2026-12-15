//! The document writer serializes saves, single deletes and confirmed workspace erasure.
//! Only completions for the current owner are delivered to a live session.
use super::{
    AgentStorage, CandidateStamp, ChatIntent, DocumentRegistry, Publication, Runtime, SessionEvent,
    StoreError,
};
use gpui::{AppContext as _, Context, Entity};
use nocterm_store::{KeyedPersisted, KeyedRetention};
use std::{cell::RefCell, num::NonZeroUsize, rc::Rc, sync::Arc};

pub(super) type Writer = KeyedPersisted<Publication, ChatIntent, CandidateStamp>;

pub(super) fn writer(
    storage: &AgentStorage,
    owner: Rc<RefCell<DocumentRegistry>>,
    cx: &mut Context<Runtime>,
) -> Entity<Writer> {
    let runtime = cx.weak_entity();
    let backend = storage.chats();
    cx.new(|_| {
        KeyedPersisted::<Publication, ChatIntent, CandidateStamp>::new(
            Arc::new(move |id, intent| {
                let backend = backend.clone();
                Box::pin(publish(id, intent, backend))
            }),
            NonZeroUsize::new(32).expect("nonzero constant"),
        )
        .with_completion_hook(move |stamp, result, cx| {
            let Publication::Document(_) = stamp.key() else {
                return KeyedRetention::ForgetClean;
            };
            if matches!(stamp.tag(), CandidateStamp::Discard) {
                return KeyedRetention::ForgetClean;
            }
            let succeeded = result.is_ok();
            let retained = owner.borrow().target(stamp, succeeded).is_some();
            let registry = owner.clone();
            let stamp = stamp.clone();
            let runtime = runtime.clone();
            // A client may synchronously reenter Runtime and its writer. Deliver only
            // after the keyed entity borrow ends, and revalidate identity at delivery.
            cx.defer(move |cx| {
                let Publication::Document(key) = stamp.key() else {
                    return;
                };
                if succeeded && !retained {
                    let _ = runtime.update(cx, |runtime, cx| {
                        let _ = runtime.chats.reload(key.chat_scope(), cx);
                        cx.notify();
                    });
                }
                let target = registry.borrow().target(&stamp, succeeded);
                if let Some(client) = target
                    && client
                        .state(cx)
                        .is_some_and(|state| state.origin().key() == key)
                {
                    let CandidateStamp::Save { revision, .. } = *stamp.tag() else {
                        return;
                    };
                    let event = match result {
                        Ok(()) => SessionEvent::Saved { revision },
                        Err(error) => SessionEvent::SaveFailed {
                            revision,
                            error: error.into(),
                        },
                    };
                    client.emit(event, cx);
                }
            });
            if retained {
                KeyedRetention::Retain
            } else {
                KeyedRetention::ForgetClean
            }
        })
    })
}

async fn publish(
    id: Publication,
    intent: ChatIntent,
    backend: Arc<dyn nocterm_ai::storage::ChatRepository>,
) -> Result<(), StoreError> {
    match intent {
        ChatIntent::Save(chat) => backend.save(chat).await.map_err(StoreError::backend),
        ChatIntent::Delete => {
            let Publication::Document(id) = id else {
                return Err(StoreError::CompletionDropped);
            };
            backend
                .delete_in(id.chat_scope(), id.id().to_owned())
                .await
                .map_err(StoreError::backend)
        }
        ChatIntent::Superseded => Ok(()),
        ChatIntent::Erase(request) => request.run().await,
    }
}
