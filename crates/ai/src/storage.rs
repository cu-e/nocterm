//! Narrow storage contracts. Implementations are composed by the application.
use crate::{
    favorites::AgentStateFile,
    history::{ChatSummary, HistoryCodecError, SavedChat, SharedChat},
};
use futures::future::BoxFuture;
use nocterm_project_model::{ContextId, MAX_PROJECTS, ProjectId};
use std::collections::BTreeSet;
use std::{path::PathBuf, sync::Arc};
mod prepared;
pub use prepared::{PreparedChatBytes, PreparedChatLoad};

#[derive(Clone, Debug, thiserror::Error)]
pub enum AgentStorageError {
    #[error("Chat history is busy. Close an unused chat or try again shortly.")]
    PayloadCapacity,
    #[error("The history repository cannot prepare a charged decoded load")]
    AllocationUnsupported,
    #[error("Chat history needs more memory. Close an unused chat and try again.")]
    ResidentCapacity {
        retained: usize,
        incoming: usize,
        limit: usize,
    },
    #[error("Storage operation was interrupted before completion")]
    Interrupted,
    #[error("Invalid chat identity: {0}")]
    InvalidId(String),
    #[error("Choose only workspaces for private chat history deletion")]
    InvalidWorkspaceTargets,
    #[error("Saved chat was not found: {0}")]
    NotFound(String),
    #[error(
        "Saved chat ownership differs from the requested context: expected {expected:?}, found {actual:?}"
    )]
    ScopeMismatch {
        expected: nocterm_project_model::ContextId,
        actual: nocterm_project_model::ContextId,
    },
    #[error("Saved chat belongs to another original environment")]
    EnvironmentMismatch {
        expected: Arc<crate::local_environment::LocalEnvironment>,
        actual: Arc<crate::local_environment::LocalEnvironment>,
    },
    #[error(
        "The local filesystem cannot hold the directories this chat environment's history requires"
    )]
    EnvironmentUnsupported(Arc<crate::local_environment::LocalEnvironment>),
    #[error("The hub account could not be captured")]
    AccountCapture(#[from] nocterm_hubs_model::HubError),
    #[error("The captured account source is no longer available")]
    AccountSource(#[from] nocterm_hubs_model::source_identity::LocalAccountSourceError),
    #[error(
        "The local filesystem cannot hold the directories this context's history requires: {0:?}"
    )]
    ScopeUnsupported(nocterm_project_model::ContextId),
    #[error("The local history filesystem operation failed: {0}")]
    Filesystem(#[source] nocterm_core::SharedError<nocterm_session::local_fs::LocalFsError>),
    #[error("History publication failed: {operation}; staging cleanup also failed: {cleanup}")]
    StageCleanup {
        #[source]
        operation: nocterm_core::SharedError<nocterm_session::local_fs::LocalFsError>,
        cleanup: nocterm_core::SharedError<nocterm_session::local_fs::LocalFsError>,
    },
    #[error(transparent)]
    Codec(#[from] HistoryCodecError),
    #[error("Could not decode agent state: {0}")]
    StateDecode(#[source] Arc<toml::de::Error>),
    #[error("Could not read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: Arc<std::io::Error>,
    },
    #[error("Could not publish {path}: {source}")]
    Publish {
        path: PathBuf,
        #[source]
        source: Arc<nocterm_core::fs::FileError>,
    },
    #[error("Could not create private directory {path}: {source}")]
    Directory {
        path: PathBuf,
        #[source]
        source: Arc<std::io::Error>,
    },
    #[error("Could not save agent state at {path}: {source}")]
    StatePublication {
        path: PathBuf,
        #[source]
        source: Arc<nocterm_core::persist::PersistError>,
    },
    #[error("Could not delete {path}: {source}")]
    Delete {
        path: PathBuf,
        #[source]
        source: Arc<std::io::Error>,
    },
}
impl From<nocterm_session::local_fs::LocalFsError> for AgentStorageError {
    fn from(error: nocterm_session::local_fs::LocalFsError) -> Self {
        Self::Filesystem(nocterm_core::SharedError::from_error(error))
    }
}
/// Check descriptive document ownership before admitting it to a bound consumer.
/// Matching identities do not issue execution capabilities.
pub fn require_chat_scope(
    expected: nocterm_project_model::ContextId,
    actual: nocterm_project_model::ContextId,
) -> Result<(), AgentStorageError> {
    if expected != actual {
        return Err(AgentStorageError::ScopeMismatch { expected, actual });
    }
    Ok(())
}
pub fn require_local_environment(
    expected: &crate::local_environment::LocalEnvironment,
    actual: &crate::local_environment::LocalEnvironment,
) -> Result<(), AgentStorageError> {
    if expected != actual {
        return Err(AgentStorageError::EnvironmentMismatch {
            expected: Arc::new(expected.clone()),
            actual: Arc::new(actual.clone()),
        });
    }
    Ok(())
}
pub fn require_local_scope(
    expected: &crate::local_environment::ChatScope,
    actual: &crate::local_environment::ChatScope,
) -> Result<(), AgentStorageError> {
    require_local_environment(expected.environment(), actual.environment())?;
    require_chat_scope(expected.context(), actual.context())
}
pub type StorageFuture<T> = BoxFuture<'static, Result<T, AgentStorageError>>;
/// Check or explicitly erase selected workspaces' local history in every device-local
/// account partition. Never remove General or send a request to a server.
/// The caller orders this action against saves. A partial failure can be retried.
pub trait WorkspaceHistoryErase: Send + Sync {
    /// Check all partitions, including records omitted by the catalog. No writes.
    fn is_empty(&self, scopes: Vec<ContextId>) -> StorageFuture<bool>;
    fn erase(&self, scopes: Vec<ContextId>) -> StorageFuture<()>;
}

/// Check the complete request before admitting the first removal.
pub fn workspace_history_targets(
    scopes: Vec<ContextId>,
) -> Result<BTreeSet<ProjectId>, AgentStorageError> {
    if scopes.len() > MAX_PROJECTS {
        return Err(AgentStorageError::InvalidWorkspaceTargets);
    }
    scopes
        .into_iter()
        .map(|scope| match scope {
            ContextId::Project(id) => Ok(id),
            ContextId::General => Err(AgentStorageError::InvalidWorkspaceTargets),
        })
        .collect()
}

/// Futures perform I/O only when polled by the background storage executor.
pub trait AgentStateRepository: Send + Sync {
    fn load(&self) -> StorageFuture<AgentStateFile>;
    fn save(&self, state: AgentStateFile) -> StorageFuture<()>;
}
pub trait ChatRepository: Send + Sync {
    /// Read bounded original bytes and preflight their decoded ownership cost.
    /// Callers must obtain the actual shared allocation before `decode`; an
    /// implementation without this capability must refuse rather than hydrate
    /// an uncharged value through the older load API.
    fn prepare_load_in(
        &self,
        _scope: crate::local_environment::ChatScope,
        _id: String,
    ) -> StorageFuture<Box<dyn PreparedChatLoad>> {
        Box::pin(async { Err(AgentStorageError::AllocationUnsupported) })
    }
    fn catalog_in(
        &self,
        scope: crate::local_environment::ChatScope,
    ) -> StorageFuture<Vec<ChatSummary>> {
        if scope.environment().is_this_computer() {
            self.catalog(scope.context())
        } else {
            Box::pin(async move {
                Err(AgentStorageError::EnvironmentUnsupported(Arc::new(
                    scope.environment().clone(),
                )))
            })
        }
    }
    /// Reads the catalog already available on this device. A repository that also
    /// refreshes from a remote source must leave that refresh out of this read.
    fn catalog_cached_in(
        &self,
        scope: crate::local_environment::ChatScope,
    ) -> StorageFuture<Vec<ChatSummary>> {
        self.catalog_in(scope)
    }
    fn load_in(
        &self,
        scope: crate::local_environment::ChatScope,
        id: String,
    ) -> StorageFuture<SavedChat> {
        if scope.environment().is_this_computer() {
            self.load(scope.context(), id)
        } else {
            Box::pin(async move {
                Err(AgentStorageError::EnvironmentUnsupported(Arc::new(
                    scope.environment().clone(),
                )))
            })
        }
    }
    fn delete_in(
        &self,
        scope: crate::local_environment::ChatScope,
        id: String,
    ) -> StorageFuture<()> {
        if scope.environment().is_this_computer() {
            self.delete(scope.context(), id)
        } else {
            Box::pin(async move {
                Err(AgentStorageError::EnvironmentUnsupported(Arc::new(
                    scope.environment().clone(),
                )))
            })
        }
    }
    /// Filter authoritative ownership before applying per-context discovery limits.
    fn catalog(&self, scope: nocterm_project_model::ContextId) -> StorageFuture<Vec<ChatSummary>>;
    fn load(&self, scope: nocterm_project_model::ContextId, id: String)
    -> StorageFuture<SavedChat>;
    fn save(&self, chat: Arc<SharedChat>) -> StorageFuture<()>;
    fn delete(&self, scope: nocterm_project_model::ContextId, id: String) -> StorageFuture<()>;
}
