//! What a plugin sees during one call.

use alloc::{string::String, vec::Vec};

use nocterm_plugin_abi::{BorrowedStorage, MAX_LOG_LINES};
use nocterm_plugin_api::{EffectOutcome, LocalId, Snapshot};
use nocterm_plugin_model::SettingValue;

use crate::observe::{Observable, ObserveError};

/// The context of one `render` or `on_event` call: the contribution it is for, the snapshot the
/// host assembled, and the log lines the reply will carry.
#[doc(hidden)]
pub struct CallContext<'a, S> {
    local: &'a LocalId,
    snapshot: &'a Snapshot,
    storage: S,
    log: Vec<String>,
}

/// Guest context providing access to the full snapshot.
pub type Cx<'a> = CallContext<'a, ()>;

/// Guest context for plugins that read individual values from storage.
pub type TypedCx<'a> = CallContext<'a, BorrowedStorage<'a>>;

impl<'a> Cx<'a> {
    pub(crate) fn new(local: &'a LocalId, snapshot: &'a Snapshot) -> Self {
        Self::with_storage(local, snapshot, ())
    }

    /// The whole snapshot, for what the typed reads do not cover.
    pub fn snapshot(&self) -> &Snapshot {
        self.snapshot
    }

    /// A value the plugin stored with `storage.set`.
    pub fn stored(&self, key: &str) -> Option<&str> {
        self.snapshot.storage.get(key).map(String::as_str)
    }
}

impl TypedCx<'_> {
    /// A value the plugin stored with `storage.set`.
    pub fn stored(&self, key: &str) -> Option<&str> {
        self.storage.get(key)
    }
}

impl<'a, S> CallContext<'a, S> {
    pub(crate) fn with_storage(local: &'a LocalId, snapshot: &'a Snapshot, storage: S) -> Self {
        Self {
            local,
            snapshot,
            storage,
            log: Vec::new(),
        }
    }

    pub(crate) fn into_log(self) -> Vec<String> {
        self.log
    }

    /// The local name of the contribution this call is for.
    pub fn local(&self) -> &LocalId {
        self.local
    }

    /// The plugin's terminal whose bar this call draws, or whose bar the user used; `None` for
    /// every other call. A tab shows the plugin's toolbar for its own tabs.
    pub fn terminal(&self) -> Option<&str> {
        self.snapshot.terminal.as_deref()
    }

    /// Whether this call draws a toolbar that runs along a side, as a column, rather than across
    /// the top or the bottom. A toolbar can read it to stack short figures instead of long ones.
    pub fn is_column(&self) -> bool {
        self.snapshot.context.kind == crate::api::Kind::Toolbar
            && self.snapshot.context.zone != crate::api::Zone::Center
    }

    /// The observation of a capability the manifest declares.
    ///
    /// `Missing` means the manifest does not declare it; `Host` carries the refusal for an
    /// optional capability the user did not grant.
    pub fn observe<T: Observable>(&self) -> Result<&T::Value, ObserveError> {
        match self.snapshot.observation(T::ID) {
            None => Err(ObserveError::Missing),
            Some(Err(error)) => Err(ObserveError::Host(*error)),
            Some(Ok(observed)) => T::pick(observed).ok_or(ObserveError::Kind),
        }
    }

    /// The current value of one of the plugin's settings, resolved against its schema.
    pub fn setting(&self, key: &str) -> Option<&SettingValue> {
        self.snapshot.settings.get(key)
    }

    /// What happened to the effects of the previous call.
    pub fn outcomes(&self) -> &[EffectOutcome] {
        &self.snapshot.outcomes
    }

    /// Adds a log line to the reply. The host keeps the first eight of a call, sanitizes them
    /// and writes them to the application log.
    pub fn log(&mut self, text: impl Into<String>) {
        if self.log.len() < MAX_LOG_LINES {
            self.log.push(text.into());
        }
    }
}
