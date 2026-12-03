//! What a vault record holds, as sealed into one object of the vault collection.
//!
//! The plaintext is `{"v":1,"label":…,"binding":…,"secret":…}`. A record this client cannot
//! read (a newer format version, or a binding of a kind it does not know) is hidden and left
//! untouched by the caller.

use nocterm_keys::CollectionKey;
use nocterm_session::Secret;
use nocterm_vault::{CredentialBinding, VaultError};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, Error, Visitor},
};
use zeroize::{Zeroize as _, Zeroizing};

/// The kind of the objects that hold credentials.
pub(super) const KIND: &str = "credential";
/// The only format this client writes and reads.
const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Wire<L, S> {
    #[serde(deserialize_with = "read_version")]
    v: u32,
    label: L,
    binding: serde_json::Value,
    secret: S,
}

fn read_version<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let version = u32::deserialize(deserializer)?;
    if version == FORMAT {
        Ok(version)
    } else {
        Err(D::Error::custom("unsupported vault record version"))
    }
}

struct OpenedSecret(Secret);

impl<'de> Deserialize<'de> for OpenedSecret {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|value| Self(Secret::new(value)))
    }
}

/// Checks the JSON string without keeping a copy of its text.
struct CheckedString;

impl<'de> Deserialize<'de> for CheckedString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(Self)
    }
}

impl Visitor<'_> for CheckedString {
    type Value = Self;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a string")
    }

    fn visit_str<E: Error>(self, _: &str) -> Result<Self::Value, E> {
        Ok(self)
    }
}

/// A credential read from a record.
pub(super) struct Record {
    pub(super) binding: CredentialBinding,
    pub(super) secret: Secret,
}

/// The sealed text of a credential. The buffer is wiped when dropped.
pub(super) fn encode(
    label: &str,
    binding: &CredentialBinding,
    secret: &Secret,
) -> Result<Zeroizing<Vec<u8>>, serde_json::Error> {
    let mut wire = Wire {
        v: FORMAT,
        label: label.to_owned(),
        binding: serde_json::to_value(binding)?,
        secret: secret.expose().to_owned(),
    };
    let bytes = serde_json::to_vec(&wire);
    wire.secret.zeroize();
    bytes.map(Zeroizing::new)
}

/// Authenticates a credential before decoding either the full record or its metadata.
pub(super) fn open_sealed<T>(
    key: &CollectionKey,
    collection_id: &str,
    object_id: &str,
    ciphertext: &[u8],
    decode: impl FnOnce(&[u8]) -> Option<T>,
) -> Result<Option<T>, VaultError> {
    let plain = key
        .open_object(collection_id, object_id, KIND, ciphertext)
        .map_err(|_| VaultError::Authentication)?;
    Ok(decode(&plain))
}

pub(super) fn decode(plaintext: &[u8]) -> Option<Record> {
    let (CheckedString, binding, OpenedSecret(secret)) = fields(plaintext)?;
    Some(Record { binding, secret })
}

pub(super) fn metadata(plaintext: &[u8]) -> Option<(String, CredentialBinding)> {
    let (label, binding, CheckedString) = fields(plaintext)?;
    Some((label, binding))
}

fn fields<L: DeserializeOwned, S: DeserializeOwned>(
    plaintext: &[u8],
) -> Option<(L, CredentialBinding, S)> {
    // The vault format is a JSON object. Serde also accepts positional structs.
    if plaintext.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return None;
    }
    let wire: Wire<L, S> = serde_json::from_slice(plaintext).ok()?;
    let binding = serde_json::from_value(wire.binding).ok()?;
    Some((wire.label, binding, wire.secret))
}

#[cfg(test)]
mod tests;
