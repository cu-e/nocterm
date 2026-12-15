//! A single confirmed erasure runs after any in-flight document write.
//! Replay at shutdown must not turn a reported failure into a second deletion.
use super::publication::Writer;
use super::{CandidateStamp, ChatIntent, ContextId, Publication, StoreError};
use gpui::Context;
use nocterm_ai::{execution_origin::ChatKey, storage::WorkspaceHistoryErase};
use std::{collections::HashSet, sync::Arc};

#[derive(Clone)]
pub(super) struct EraseRequest {
    eraser: Arc<dyn WorkspaceHistoryErase>,
    scopes: Vec<ContextId>,
    reply: async_channel::Sender<Result<(), StoreError>>,
}

impl EraseRequest {
    pub(super) async fn run(self) -> Result<(), StoreError> {
        let result = self
            .eraser
            .erase(self.scopes)
            .await
            .map_err(StoreError::backend);
        // A live caller owns the outcome, including retry. A captured writer
        // without a caller instead reports any error to shutdown.
        match self.reply.try_send(result) {
            Ok(()) => Ok(()),
            Err(error) => error.into_inner(),
        }
    }
}

pub(super) fn enqueue(
    writer: &mut Writer,
    eraser: Arc<dyn WorkspaceHistoryErase>,
    contexts: &HashSet<ContextId>,
    cx: &mut Context<Writer>,
) -> Result<async_channel::Receiver<Result<(), StoreError>>, StoreError> {
    let mut keys = HashSet::new();
    writer.visit_retained_values(|intent| {
        if let ChatIntent::Save(chat) = intent
            && contexts.contains(&chat.header.scope)
        {
            keys.insert(ChatKey::in_environment(
                chat.header.chat_scope(),
                chat.header.id.clone(),
            ));
        }
    });
    // Ready tokens can be reordered at capacity. Replace pending writes
    // including failed ones so none can recreate an erased document.
    for key in keys {
        writer.update_latest(
            Publication::Document(key),
            ChatIntent::Superseded,
            CandidateStamp::Discard,
            cx,
        )?;
    }
    let (reply, result) = async_channel::bounded(1);
    let request = EraseRequest {
        eraser,
        scopes: contexts.iter().copied().collect(),
        reply,
    };
    writer.update_latest(
        Publication::WorkspaceErase,
        ChatIntent::Erase(request),
        CandidateStamp::Discard,
        cx,
    )?;
    Ok(result)
}
