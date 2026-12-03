//! Encoding and decoding of calls and replies, with the size bounds of the ABI.

use alloc::vec::Vec;

use nocterm_plugin_api::{Event, LocalId, Snapshot, SnapshotRef};
use postcard::ser_flavors::Flavor;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Call, MAX_INPUT_BYTES, MAX_REPLY_BYTES, Reply, call_ref::CallRef};

/// Why bytes are not a call or a reply.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum AbiError {
    #[error("the value could not be encoded")]
    Encode(#[source] postcard::Error),
    #[error("the bytes are not a valid value of the ABI")]
    Decode(#[source] postcard::Error),
    #[error("the encoding is larger than {max} bytes")]
    TooLarge { max: usize },
    #[error("bytes remain after the value")]
    Trailing,
}

fn encode<T: Serialize>(value: &T, max: usize) -> Result<Vec<u8>, AbiError> {
    let bytes = postcard::to_allocvec(value).map_err(AbiError::Encode)?;
    if bytes.len() > max {
        return Err(AbiError::TooLarge { max });
    }
    Ok(bytes)
}

/// An HTTP body can itself exceed the call limit. Refuse it while encoding,
/// before copying it into a buffer the caller would have to discard.
struct CallBuffer(Vec<u8>);

impl CallBuffer {
    fn reserve(&mut self, additional: usize) -> postcard::Result<()> {
        let len = self.0.len();
        if additional > MAX_INPUT_BYTES - len {
            return Err(postcard::Error::SerializeBufferFull);
        }
        let required = len + additional;
        if required > self.0.capacity() {
            let capacity = (self.0.capacity() * 2).max(required).min(MAX_INPUT_BYTES);
            self.0.reserve_exact(capacity - len);
        }
        Ok(())
    }
}

impl Flavor for CallBuffer {
    type Output = Vec<u8>;

    fn try_push(&mut self, byte: u8) -> postcard::Result<()> {
        self.reserve(1)?;
        self.0.push(byte);
        Ok(())
    }

    fn try_extend(&mut self, bytes: &[u8]) -> postcard::Result<()> {
        self.reserve(bytes.len())?;
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    fn finalize(self) -> postcard::Result<Self::Output> {
        Ok(self.0)
    }
}

pub(crate) fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8], max: usize) -> Result<T, AbiError> {
    if bytes.len() > max {
        return Err(AbiError::TooLarge { max });
    }
    let (value, rest) = postcard::take_from_bytes(bytes).map_err(AbiError::Decode)?;
    if rest.is_empty() {
        Ok(value)
    } else {
        Err(AbiError::Trailing)
    }
}

/// The bytes the host writes into guest memory, at most [`MAX_INPUT_BYTES`].
pub fn encode_call(call: &Call) -> Result<Vec<u8>, AbiError> {
    encode(call, MAX_INPUT_BYTES)
}

/// Encodes a render call directly from the snapshot, including its terminal when present.
pub fn encode_render_call(local: &LocalId, snapshot: &Snapshot) -> Result<Vec<u8>, AbiError> {
    encode_render_call_borrowed(local, snapshot.into())
}

/// Encodes a render from the host's call-scoped references.
pub fn encode_render_call_borrowed(
    local: &LocalId,
    snapshot: SnapshotRef<'_>,
) -> Result<Vec<u8>, AbiError> {
    encode(&CallRef::render(local, snapshot), MAX_INPUT_BYTES)
}

/// Encodes an event call directly from the snapshot, including its terminal when present.
pub fn encode_event_call(
    local: &LocalId,
    event: &Event,
    snapshot: &Snapshot,
) -> Result<Vec<u8>, AbiError> {
    encode_event_call_borrowed(local, event, snapshot.into())
}

/// Encodes an event from the host's call-scoped references.
pub fn encode_event_call_borrowed(
    local: &LocalId,
    event: &Event,
    snapshot: SnapshotRef<'_>,
) -> Result<Vec<u8>, AbiError> {
    let call = CallRef::event(local, event, snapshot);
    if !matches!(event, Event::Response { .. }) {
        return encode(&call, MAX_INPUT_BYTES);
    }
    postcard::serialize_with_flavor(&call, CallBuffer(Vec::with_capacity(8))).map_err(|error| {
        match error {
            postcard::Error::SerializeBufferFull => AbiError::TooLarge {
                max: MAX_INPUT_BYTES,
            },
            error => AbiError::Encode(error),
        }
    })
}

/// A call as the guest reads it.
pub fn decode_call(bytes: &[u8]) -> Result<Call, AbiError> {
    decode(bytes, MAX_INPUT_BYTES)
}

/// The bytes a guest returns, at most [`MAX_REPLY_BYTES`].
pub fn encode_reply(reply: &Reply) -> Result<Vec<u8>, AbiError> {
    encode(reply, MAX_REPLY_BYTES)
}

/// A reply as the host reads it.
pub fn decode_reply(bytes: &[u8]) -> Result<Reply, AbiError> {
    decode(bytes, MAX_REPLY_BYTES)
}
