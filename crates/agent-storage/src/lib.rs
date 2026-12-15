//! Bounded filesystem repositories for agent history and preferences.
//! Owns: private files, transcript/catalog discovery, draft merges
//! and native chat identity/time facts.
//! Does not own: conversation rules, views, scheduling or shutdown deadlines.
//! Ports used/provided: injected session LocalFs/LocalDirectory; AI
//! AgentStateRepository, ChatRepository, local-only WorkspaceHistoryErase,
//! ChatMetadataSource and bounded PreparedChatLoad using core allocation leases.
//! Settings section: none. Globals: none.
//! Invariants: (environment, context, ID) selects one held v3 namespace. Bounded
//! authoritative headers precede full reads; obsolete sidecars are ignored. Old v1/v2 history is
//! ThisComputer only and retains its bytes and paths. The configured private root
//! has trusted ancestry; generated descendants use held operations. Portable
//! identities support only old General history.
mod catalog;
mod chats;
mod erase;
mod input;
mod metadata;
mod namespace;
mod publication;
pub use metadata::NativeChatMetadata;
mod state;
pub use chats::FileChatRepository;
pub use state::FileAgentStateRepository;
