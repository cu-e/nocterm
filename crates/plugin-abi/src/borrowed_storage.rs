//! Guest decoding that keeps storage strings borrowed for the lifetime of the input.

use alloc::{string::String, vec::Vec};
use nocterm_plugin_api::{ContributionContext, EffectOutcome, Event, HostError, LocalId, Snapshot};
use serde::Deserialize;

use crate::{AbiError, MAX_INPUT_BYTES, WireObserved, WireSetting, WireSnapshot, codec::decode};

/// Stored strings from a decoded call. Values borrow the encoded input.
#[derive(Deserialize)]
#[serde(transparent)]
pub struct BorrowedStorage<'a>(#[serde(borrow)] Vec<(&'a str, &'a str)>);

impl BorrowedStorage<'_> {
    /// Returns the value that the owned snapshot would expose for this key.
    pub fn get(&self, key: &str) -> Option<&str> {
        // The ABI accepts arbitrary order and the owned map keeps the last value.
        self.0
            .iter()
            .rev()
            .find_map(|&(name, value)| (name == key).then_some(value))
    }
}

#[derive(Deserialize)]
struct SnapshotWire<'a> {
    observations: Vec<(String, Result<WireObserved, HostError>)>,
    settings: Vec<(String, WireSetting)>,
    #[serde(borrow)]
    storage: BorrowedStorage<'a>,
    context: ContributionContext,
    outcomes: Vec<EffectOutcome>,
}

// Serialized variants and field order match Call. Owned and borrowed decoders accept
// the same values. Only the representation of the decoded storage strings differs.
#[derive(Deserialize)]
enum CallWire<'a> {
    Render {
        local: LocalId,
        #[serde(borrow)]
        snapshot: SnapshotWire<'a>,
    },
    Event {
        local: LocalId,
        event: Event,
        #[serde(borrow)]
        snapshot: SnapshotWire<'a>,
    },
    RenderTerminalBar {
        local: LocalId,
        terminal: String,
        #[serde(borrow)]
        snapshot: SnapshotWire<'a>,
    },
    TerminalBarEvent {
        local: LocalId,
        terminal: String,
        event: Event,
        #[serde(borrow)]
        snapshot: SnapshotWire<'a>,
    },
}

/// Decodes a call with storage held separately from its otherwise complete snapshot.
pub fn decode_call_borrowing_storage(
    bytes: &[u8],
) -> Result<(LocalId, Option<Event>, Snapshot, BorrowedStorage<'_>), AbiError> {
    let call = decode(bytes, MAX_INPUT_BYTES)?;
    let (local, event, source, terminal) = match call {
        CallWire::Render { local, snapshot } => (local, None, snapshot, None),
        CallWire::Event {
            local,
            event,
            snapshot,
        } => (local, Some(event), snapshot, None),
        CallWire::RenderTerminalBar {
            local,
            terminal,
            snapshot,
        } => (local, None, snapshot, Some(terminal)),
        CallWire::TerminalBarEvent {
            local,
            terminal,
            event,
            snapshot,
        } => (local, Some(event), snapshot, Some(terminal)),
    };
    let mut snapshot = Snapshot::from(WireSnapshot {
        observations: source.observations,
        settings: source.settings,
        storage: Vec::new(),
        context: source.context,
        outcomes: source.outcomes,
    });
    snapshot.terminal = terminal;
    Ok((local, event, snapshot, source.storage))
}
