//! Postcard-compatible views of the owned call shapes in `wire`.

use alloc::{collections::BTreeMap, string::String};
use nocterm_plugin_api::{
    Event, HostError, LocalId, Observed, SnapshotRef,
    capability::{
        clock::ClockNow, monitor::Usage, notifications::OwnNotices, transfers::Counts,
        workspace::WorkspaceState,
    },
};
use nocterm_plugin_model::{SettingValue, SettingValues};
use serde::{Serialize, Serializer, ser::SerializeStruct};

// The variant indices and field order match Call. The owned types still decode the bytes.
#[derive(Serialize)]
pub(crate) enum CallRef<'a> {
    Render {
        local: &'a LocalId,
        snapshot: WireSnapshotRef<'a>,
    },
    Event {
        local: &'a LocalId,
        event: &'a Event,
        snapshot: WireSnapshotRef<'a>,
    },
    RenderTerminalBar {
        local: &'a LocalId,
        terminal: &'a str,
        snapshot: WireSnapshotRef<'a>,
    },
    TerminalBarEvent {
        local: &'a LocalId,
        terminal: &'a str,
        event: &'a Event,
        snapshot: WireSnapshotRef<'a>,
    },
}

impl<'a> CallRef<'a> {
    pub(crate) fn render(local: &'a LocalId, source: SnapshotRef<'a>) -> Self {
        let snapshot = WireSnapshotRef(source);
        match source.terminal {
            Some(terminal) => Self::RenderTerminalBar {
                local,
                terminal,
                snapshot,
            },
            None => Self::Render { local, snapshot },
        }
    }

    pub(crate) fn event(local: &'a LocalId, event: &'a Event, source: SnapshotRef<'a>) -> Self {
        let snapshot = WireSnapshotRef(source);
        match source.terminal {
            Some(terminal) => Self::TerminalBarEvent {
                local,
                terminal,
                event,
                snapshot,
            },
            None => Self::Event {
                local,
                event,
                snapshot,
            },
        }
    }
}

pub(crate) struct WireSnapshotRef<'a>(SnapshotRef<'a>);

impl Serialize for WireSnapshotRef<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let snapshot = self.0;
        let mut wire = serializer.serialize_struct("WireSnapshot", 5)?;
        wire.serialize_field("observations", &ObservationList(snapshot.observations))?;
        wire.serialize_field("settings", &SettingList(snapshot.settings))?;
        wire.serialize_field("storage", &StorageList(snapshot.storage))?;
        wire.serialize_field("context", &snapshot.context)?;
        wire.serialize_field("outcomes", snapshot.outcomes)?;
        wire.end()
    }
}

struct ObservationList<'a>(&'a BTreeMap<String, Result<Observed, HostError>>);
struct SettingList<'a>(&'a SettingValues);
struct StorageList<'a>(&'a BTreeMap<String, String>);

// BTreeMap-backed iterators have a known size and yield the same ordered pairs as WireSnapshot.
impl Serialize for ObservationList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            self.0
                .iter()
                .map(|(id, entry)| (id, entry.as_ref().map(ObservedRef::from))),
        )
    }
}

impl Serialize for SettingList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(
            self.0
                .iter()
                .map(|(id, value)| (id, SettingRef::from(value))),
        )
    }
}

impl Serialize for StorageList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter())
    }
}

#[derive(Serialize)]
enum ObservedRef<'a> {
    Clock(&'a ClockNow),
    Workspace(&'a WorkspaceState),
    Usage(&'a Usage),
    Counts(&'a Counts),
    Notices(&'a OwnNotices),
}

impl<'a> From<&'a Observed> for ObservedRef<'a> {
    fn from(observed: &'a Observed) -> Self {
        match observed {
            Observed::Clock(data) => Self::Clock(data),
            Observed::Workspace(data) => Self::Workspace(data),
            Observed::Usage(data) => Self::Usage(data),
            Observed::Counts(data) => Self::Counts(data),
            Observed::Notices(data) => Self::Notices(data),
        }
    }
}

#[derive(Serialize)]
enum SettingRef<'a> {
    Bool(bool),
    Choice(&'a str),
    Choices(&'a [String]),
    Number(i32),
    Text(&'a str),
}

impl<'a> From<&'a SettingValue> for SettingRef<'a> {
    fn from(value: &'a SettingValue) -> Self {
        match value {
            SettingValue::Bool(on) => Self::Bool(*on),
            SettingValue::Choice(choice) => Self::Choice(choice),
            SettingValue::Choices(choices) => Self::Choices(choices),
            SettingValue::Number(number) => Self::Number(*number),
            SettingValue::Text(text) => Self::Text(text),
        }
    }
}
