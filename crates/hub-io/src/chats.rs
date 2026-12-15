//! Hub chats as ordinary agent chats.
//!
//! A hub agent's chat runs on the hub; this module shows it through the neutral agent port of
//! `nocterm-ai`, so the desktop presents it with the same chat views as a local agent.
//! [`HubAgentConnector`] implements `AgentConnector` over `ChatService`: a session is a hub
//! chat (a new one is created by its first message under the session's id, a reopened one
//! reads its `History`), a prompt is `Send` and resolves when the
//! run that answers it ends, cancel is `Stop`, an approval request is a permission request
//! answered with `ResolveApproval`, and the chat's settings are configuration options: the model
//! and approval mode (`SetChatModel`) and one flag per server of the account, on while the chat
//! has it attached (`SetChatServers`; the agent signs in only to attached servers).
//! One `Watch` per open chat follows its items and the text the agent is writing; a turn
//! someone started on another device arrives as `SessionUpdate::Turn`.
//! Image positions travel in the text, with originals in attachment order.
//! Restore and live updates fetch a bounded batch of verified originals and
//! keep unresolved images as display-only references in the same positions.
//! [`HubChatRepository`] puts the hub's chats beside the local history of a hub window and
//! sends renames, pins and deletions of hub chats to the hub.

mod connector;
mod hints;
mod history;
mod images;
mod items;
mod options;
mod repository;
mod state;
mod upload;
mod watch;

pub use connector::HubAgentConnector;
pub(crate) use hints::{ChatHintSubscription, ChatHints};
pub use repository::HubChatRepository;
