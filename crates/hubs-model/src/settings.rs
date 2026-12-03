//! The `[hubs]` section: the servers this device knows. It holds no secrets.
//!
//! ```toml
//! [[hubs.servers]]
//! address = "hub.home:7443"
//! fingerprint = "ab:cd:…"   # pins a self-signed certificate
//! label = "Home"
//! color = "blue"            # optional: red, yellow, green, cyan, blue or magenta
//!
//! [[hubs.servers]]
//! address = "hub.example.com"
//! trust = "public-ca"       # any certificate a public authority vouches for
//!
//! [hubs]
//! key_lock_minutes = 0      # the account keys of a hub stay open until locked or signed out
//! ```

use std::collections::HashSet;

use nocterm_settings::SettingsSection;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

use crate::address::{HubAddress, HubId};
use crate::color::HubColor;
use crate::trust::{Fingerprint, TrustPolicy};

/// Longest label kept, in characters.
const MAX_LABEL_CHARS: usize = 64;

/// One known server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "RawRecord", into = "RawRecord")]
#[schemars(with = "RawRecord")]
pub struct HubRecord {
    pub address: HubAddress,
    pub trust: TrustPolicy,
    /// How the server is named in menus; empty shows the address.
    pub label: String,
    /// The colour that marks the server in menus; none leaves it unmarked.
    pub color: Option<HubColor>,
}

impl HubRecord {
    pub fn new(address: HubAddress, trust: TrustPolicy, label: impl Into<String>) -> Self {
        let mut label = label.into();
        sanitize_label(&mut label);
        Self {
            address,
            trust,
            label,
            color: None,
        }
    }

    /// The record marked with `color`.
    pub fn with_color(mut self, color: Option<HubColor>) -> Self {
        self.color = color;
        self
    }

    pub fn id(&self) -> HubId {
        HubId::from(self.address.clone())
    }

    /// The label, or the address when there is none.
    pub fn display_label(&self) -> String {
        if self.label.is_empty() {
            self.address.to_string()
        } else {
            self.label.clone()
        }
    }
}

fn clean_label(label: &str) -> String {
    let mut label = label.to_owned();
    sanitize_label(&mut label);
    label
}

fn sanitize_label(label: &mut String) {
    label.retain(|c| !c.is_control());
    let start = label.len() - label.trim_start().len();
    let end = label.trim_end().len();
    if start >= end {
        label.clear();
    } else {
        label.truncate(end);
        if start != 0 {
            drop(label.drain(..start));
        }
        if let Some((end, _)) = label.char_indices().nth(MAX_LABEL_CHARS) {
            label.truncate(end);
        }
    }
    if label.capacity() > MAX_LABEL_CHARS * 4 {
        label.shrink_to_fit();
    }
}

/// The shape of one `[[hubs.servers]]` table.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
struct RawRecord {
    /// The server as `host` or `host:port`; the port defaults to 7443.
    address: String,
    /// SHA-256 fingerprint of the server's certificate, in hex with or without colons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fingerprint: Option<String>,
    /// `public-ca` trusts certificates that public authorities vouch for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trust: Option<RawTrust>,
    /// How the server is named in menus.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    label: String,
    /// `red`, `yellow`, `green`, `cyan`, `blue` or `magenta`. A name this version does not know
    /// leaves the server unmarked.
    #[serde(
        default,
        deserialize_with = "lenient_color",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<HubColor>")]
    color: Option<HubColor>,
}

/// Reads a colour this version knows; anything else is no colour, so a newer file does not
/// make the server unusable.
fn lenient_color<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<HubColor>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Known(HubColor),
        Unusable(serde::de::IgnoredAny),
    }
    Ok(match Entry::deserialize(deserializer)? {
        Entry::Known(color) => Some(color),
        Entry::Unusable(_) => None,
    })
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
enum RawTrust {
    PublicCa,
}

/// Why a table is not a usable server.
#[derive(Debug, thiserror::Error)]
enum RecordError {
    #[error("invalid address")]
    Address(#[from] crate::error::HubAddressError),
    #[error("invalid fingerprint")]
    Fingerprint(#[from] crate::error::FingerprintError),
    #[error("neither a fingerprint nor `trust = \"public-ca\"`")]
    NoTrust,
}

impl TryFrom<RawRecord> for HubRecord {
    type Error = RecordError;

    fn try_from(raw: RawRecord) -> Result<Self, Self::Error> {
        // A fingerprint is the stricter statement, so it wins over `trust`.
        let trust = match (raw.fingerprint, raw.trust) {
            (Some(fingerprint), _) => TrustPolicy::Pinned(Fingerprint::parse(&fingerprint)?),
            (None, Some(RawTrust::PublicCa)) => TrustPolicy::PublicCa,
            (None, None) => return Err(RecordError::NoTrust),
        };
        Ok(Self::new(HubAddress::parse(&raw.address)?, trust, raw.label).with_color(raw.color))
    }
}

impl From<HubRecord> for RawRecord {
    fn from(record: HubRecord) -> Self {
        let (fingerprint, trust) = match record.trust {
            TrustPolicy::Pinned(fingerprint) => (Some(fingerprint.to_string()), None),
            TrustPolicy::PublicCa => (None, Some(RawTrust::PublicCa)),
        };
        Self {
            address: record.address.to_string(),
            fingerprint,
            trust,
            label: record.label,
            color: record.color,
        }
    }
}

/// The servers this device has signed in to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct HubsSettings {
    /// Known servers in the order they were added. A table that is not a usable server is
    /// ignored without affecting the others.
    #[serde(deserialize_with = "lenient_servers")]
    pub servers: Vec<HubRecord>,
    /// Close the account keys of a hub after this many minutes without vault use (at most
    /// 1440); 0 keeps them open until the person locks them or signs out. Independent of the
    /// local vault's auto-lock: chats and agents never need the keys.
    pub key_lock_minutes: u32,
}

/// The longest wait before the account keys of a hub close.
pub const MAX_KEY_LOCK_MINUTES: u32 = 1440;

/// Reads every table that is a usable server and skips the rest.
fn lenient_servers<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<HubRecord>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Server(HubRecord),
        Unusable(serde::de::IgnoredAny),
    }
    let entries = Vec::<Entry>::deserialize(deserializer)?;
    Ok(entries
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Server(record) => Some(record),
            Entry::Unusable(_) => None,
        })
        .collect())
}

impl HubsSettings {
    /// How long the account keys stay open without vault use; `None` keeps them open.
    pub fn key_lock(&self) -> Option<std::time::Duration> {
        (self.key_lock_minutes > 0)
            .then(|| std::time::Duration::from_secs(u64::from(self.key_lock_minutes) * 60))
    }

    pub fn find(&self, hub: &HubId) -> Option<&HubRecord> {
        self.servers.iter().find(|record| record.id() == *hub)
    }

    /// Adds a server, or replaces the one with the same address in place.
    pub fn upsert(&mut self, record: HubRecord) {
        match self
            .servers
            .iter_mut()
            .find(|existing| existing.address == record.address)
        {
            Some(existing) => *existing = record,
            None => self.servers.push(record),
        }
    }

    /// Renames a server; empty shows its address. `true` when it was known.
    pub fn set_label(&mut self, hub: &HubId, label: &str) -> bool {
        self.edit(hub, |record| record.label = clean_label(label))
    }

    /// Marks a server with a colour, or clears the mark. `true` when it was known.
    pub fn set_color(&mut self, hub: &HubId, color: Option<HubColor>) -> bool {
        self.edit(hub, |record| record.color = color)
    }

    fn edit(&mut self, hub: &HubId, change: impl FnOnce(&mut HubRecord)) -> bool {
        match self.servers.iter_mut().find(|record| record.id() == *hub) {
            Some(record) => {
                change(record);
                true
            }
            None => false,
        }
    }

    /// Forgets a server; `true` when it was known.
    pub fn remove(&mut self, hub: &HubId) -> bool {
        let before = self.servers.len();
        self.servers.retain(|record| record.id() != *hub);
        self.servers.len() != before
    }
}

impl SettingsSection for HubsSettings {
    const KEY: &'static str = "hubs";

    /// Keeps the first server of each address, shortens labels and bounds the key lock.
    fn sanitize(&mut self) {
        self.key_lock_minutes = self.key_lock_minutes.min(MAX_KEY_LOCK_MINUTES);
        let unique = {
            let mut seen = HashSet::with_capacity(self.servers.len());
            self.servers
                .iter()
                .all(|record| seen.insert(&record.address))
        };
        if !unique {
            let mut seen = HashSet::new();
            self.servers.retain(|record| seen.insert(record.id()));
        }
        for record in &mut self.servers {
            sanitize_label(&mut record.label);
        }
    }
}

#[cfg(test)]
mod tests;
