//! Guest-side dispatch of one ABI call, which `export!` and `testing::Host` share.

use alloc::vec::Vec;

use nocterm_plugin_abi::{
    AbiError, Answer, Reply, decode_call, decode_call_borrowing_storage, encode_reply,
};

use crate::{Cx, Plugin, TypedCx, TypedPlugin};

/// Decodes a call, runs the plugin and encodes the reply.
pub fn dispatch<P: Plugin>(plugin: &mut P, input: &[u8]) -> Result<Vec<u8>, AbiError> {
    let (local, event, snapshot) = decode_call(input)?.into_parts();
    let mut cx = Cx::new(&local, &snapshot);
    let answer = match event {
        None => Answer::View(plugin.render(&mut cx)),
        Some(event) => Answer::Effects(plugin.on_event(&mut cx, &event)),
    };
    encode_reply(&Reply {
        answer,
        log: cx.into_log(),
    })
}

/// Dispatches a plugin using borrowed storage reads.
pub fn dispatch_typed<P: TypedPlugin>(plugin: &mut P, input: &[u8]) -> Result<Vec<u8>, AbiError> {
    let (local, event, snapshot, storage) = decode_call_borrowing_storage(input)?;
    let mut cx = TypedCx::with_storage(&local, &snapshot, storage);
    let answer = match event {
        None => Answer::View(plugin.render(&mut cx)),
        Some(event) => Answer::Effects(plugin.on_event(&mut cx, &event)),
    };
    encode_reply(&Reply {
        answer,
        log: cx.into_log(),
    })
}

/// What `export!` expands against. Not an API: it changes with the macro.
#[doc(hidden)]
pub mod __private {
    pub use alloc::vec::Vec;

    pub use nocterm_plugin_abi::{ABI_VERSION, MAX_INPUT_BYTES, pack};

    pub use super::{dispatch, dispatch_typed};
}
