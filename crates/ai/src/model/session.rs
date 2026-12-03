use super::{
    commands::AvailableCommand,
    content::Content,
    controls::{Change, ConfigOption, ConfigSetting, Modes},
    extensions::Extensions,
    ids::{ConfigId, ModeId, SessionId},
    plan::Plan,
    tools::{ToolPatch, ToolRecord},
    usage::{ContextUsage, TokenTotals},
};
use std::path::PathBuf;

/// A request to start a new session.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionOpen {
    pub working_directory: PathBuf,
    pub endpoints: Vec<ExternalToolEndpoint>,
}

/// A request to reopen, or fork, a session the agent held before.
#[derive(Clone, Debug, PartialEq)]
pub struct RestoreSession {
    pub session: SessionId,
    pub working_directory: PathBuf,
    pub endpoints: Vec<ExternalToolEndpoint>,
    /// Open a new session that starts with this one's history instead.
    pub fork: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionOpened {
    pub session: SessionId,
    pub modes: Option<Modes>,
    pub configuration: Option<Vec<ConfigOption>>,
    /// The agent's own record of a reopened session, oldest first, from an agent that keeps
    /// its sessions ([`AgentCapabilitiesSummary::keeps_history`]). The chat shows it in place
    /// of its saved transcript; `None` keeps the saved transcript.
    pub history: Option<Vec<SessionUpdate>>,
}
impl SessionOpened {
    pub fn new(session: impl Into<SessionId>) -> Self {
        Self {
            session: session.into(),
            modes: None,
            configuration: None,
            history: None,
        }
    }
}

impl SessionOpened {
    pub fn modes(mut self, modes: Modes) -> Self {
        self.modes = Some(modes);
        self
    }
    pub fn configuration(mut self, options: Vec<ConfigOption>) -> Self {
        self.configuration = Some(options);
        self
    }
    pub fn history(mut self, updates: Vec<SessionUpdate>) -> Self {
        self.history = Some(updates);
        self
    }
}

/// How the agent starts a local tool server for the session.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalToolEndpoint {
    pub name: String,
    pub launch: crate::BridgeLaunch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PromptRequest {
    pub session: SessionId,
    pub content: Vec<Content>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PromptOutcome {
    pub stop_reason: StopReason,
    pub usage: Option<TokenTotals>,
}
impl PromptOutcome {
    pub fn new(stop_reason: StopReason) -> Self {
        Self {
            stop_reason,
            usage: None,
        }
    }
}

/// Variant names are shown to the user through `Debug`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    MaxTokens,
    MaxTurnRequests,
    Refusal,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SetMode {
    pub session: SessionId,
    pub mode: ModeId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SetConfigOption {
    pub session: SessionId,
    pub config: ConfigId,
    pub setting: ConfigSetting,
}

/// One update for a session, as the agent reported it.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionNotice {
    pub session: SessionId,
    pub update: SessionUpdate,
}

impl SessionNotice {
    pub fn new(session: impl Into<SessionId>, update: SessionUpdate) -> Self {
        Self {
            session: session.into(),
            update,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SessionUpdate {
    UserMessageChunk(Content),
    AgentMessageChunk(Content),
    AgentThoughtChunk(Content),
    ToolCall(Box<ToolRecord>),
    ToolCallUpdate(Box<ToolPatch>),
    Plan(Plan),
    AvailableCommandsUpdate(Vec<AvailableCommand>),
    CurrentModeUpdate(ModeId),
    ConfigOptionUpdate(Vec<ConfigOption>),
    SessionInfoUpdate(SessionInfo),
    UsageUpdate(ContextUsage),
    /// A turn no prompt of this client started, such as one sent from another device.
    Turn(TurnActivity),
}

/// What an agent that runs elsewhere does on its own: it began a turn for a prompt sent from
/// another device, or ended it. A chat shows the prompt and that the agent works, and offers
/// Stop, until the turn ends.
#[derive(Clone, Debug, PartialEq)]
pub enum TurnActivity {
    Started { prompt: Vec<Content> },
    Ended,
}

/// A provider's explicit observation of whether the session is running work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionActivity {
    Active,
    Idle,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionInfo {
    pub title: Change<String>,
    pub activity: Option<SessionActivity>,
    pub meta: Option<Extensions>,
}

/// An error the agent reported. Data the agent attached is not kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteError {
    pub code: i32,
    pub message: String,
}
impl RemoteError {
    pub const METHOD_NOT_FOUND: i32 = -32601;
    pub const AUTH_REQUIRED: i32 = -32000;
}
impl std::fmt::Display for RemoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.message.is_empty() {
            write!(f, "{}", self.code)
        } else {
            f.write_str(&self.message)
        }
    }
}

/// What the agent offers beyond the commands every agent answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentCapabilitiesSummary {
    pub image_prompts: bool,
    /// The agent keeps its sessions itself (a hub agent): a chat reopens its session even
    /// when it saved nothing of it, and shows the history the agent returns.
    pub keeps_history: bool,
    /// The agent runs elsewhere with tools of its own (a hub agent on its servers): a prompt
    /// carries only what the person wrote, not the context and rules of this device's
    /// terminals.
    pub own_tools: bool,
}
