//! One presentation index per render, projected from the chat's original seat.
use crate::thread::Attachment;
use gpui_kit::{App, EntityId};
use nocterm_agent_chat::seat::Seat;
use nocterm_workspace::TerminalStatus;
use std::collections::{HashMap, HashSet};
pub(super) struct AttachmentLabels {
    terminals: HashMap<EntityId, (String, bool)>,
    connections: HashMap<String, (String, bool)>,
    /// Folders that hold at least one saved server, and whether any session is live.
    groups: HashMap<String, bool>,
}
impl AttachmentLabels {
    pub(super) fn new(seat: &Seat, cx: &App) -> Self {
        let mut connected_profiles = HashSet::new();
        let terminals = seat
            .terminals(cx)
            .unwrap_or_default()
            .into_iter()
            .map(|entry| {
                let info = entry.capabilities.state().info(cx);
                let connected = info
                    .as_ref()
                    .is_some_and(|info| info.status == TerminalStatus::Connected);
                if connected && let Some(profile) = info.and_then(|info| info.profile) {
                    connected_profiles.insert(profile);
                }
                (entry.item, (entry.title.to_string(), connected))
            })
            .collect();
        let mut groups = HashMap::new();
        let connections = seat
            .connections(cx)
            .into_iter()
            .map(|summary| {
                let connected = connected_profiles.contains(&summary.id);
                if let Some(group) = summary.group {
                    *groups.entry(group.to_string()).or_insert(false) |= connected;
                }
                (
                    summary.id.to_string(),
                    (summary.name.to_string(), connected),
                )
            })
            .collect();
        Self {
            terminals,
            connections,
            groups,
        }
    }
    pub(super) fn label(&self, attachment: &Attachment) -> String {
        match attachment {
            Attachment::Terminal(id) => self
                .terminals
                .get(id)
                .map(|(title, _)| title.clone())
                .unwrap_or_else(|| "Unavailable terminal".into()),
            Attachment::Connection(id) => self
                .connections
                .get(id)
                .map(|(name, _)| name.clone())
                .unwrap_or_else(|| "Unavailable connection".into()),
            // A renamed or emptied folder gives the agent nothing.
            Attachment::Group(group) if self.groups.contains_key(group) => format!("Group {group}"),
            Attachment::Group(group) => format!("Group {group} · no servers"),
            Attachment::UnavailableLocal(title) => format!("{title} · unavailable after restart"),
        }
    }
    pub(super) fn connected(&self, attachment: &Attachment) -> bool {
        match attachment {
            Attachment::Terminal(id) => self
                .terminals
                .get(id)
                .is_some_and(|(_, connected)| *connected),
            Attachment::Connection(id) => self
                .connections
                .get(id)
                .is_some_and(|(_, connected)| *connected),
            Attachment::Group(group) => self.groups.get(group).copied().unwrap_or(false),
            Attachment::UnavailableLocal(_) => false,
        }
    }
}
