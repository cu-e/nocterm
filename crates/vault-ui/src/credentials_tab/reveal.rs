//! A single explicitly revealed secret, tied to the current vault status revision.
//! Replacing or hiding the reveal drops the pending delivery task or zeroizing secret.
use gpui_kit::Task;
use nocterm_session::{CredentialId, Secret};

#[derive(Default)]
pub(super) enum Reveal {
    #[default]
    Hidden,
    Pending {
        id: CredentialId,
        revision: u64,
        _task: Task<()>,
    },
    Shown {
        id: CredentialId,
        revision: u64,
        secret: Secret,
    },
}

impl Reveal {
    pub(super) fn id(&self) -> Option<CredentialId> {
        match self {
            Self::Hidden => None,
            Self::Pending { id, .. } | Self::Shown { id, .. } => Some(*id),
        }
    }

    pub(super) fn is_pending(&self, id: CredentialId) -> bool {
        matches!(self, Self::Pending { id: pending, .. } if *pending == id)
    }

    pub(super) fn is_stale(&self, revision: u64) -> bool {
        match self {
            Self::Hidden => false,
            Self::Pending {
                revision: captured, ..
            }
            | Self::Shown {
                revision: captured, ..
            } => *captured != revision,
        }
    }

    pub(super) fn secret(&self, id: CredentialId) -> Option<&Secret> {
        match self {
            Self::Shown {
                id: shown, secret, ..
            } if *shown == id => Some(secret),
            _ => None,
        }
    }
}
