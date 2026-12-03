//! One installed code plugin: the guest, restarted fresh after any failure.

use std::sync::{Arc, Mutex, PoisonError};

use nocterm_plugin_abi::{
    AbiError, Answer, encode_event_call_borrowed, encode_render_call_borrowed,
};
use nocterm_plugin_api::{
    Effects, Event, LocalId, Manifest, PluginInstance, ProtocolError, RuntimeError, Snapshot,
    SnapshotRef, View,
};
use wasmi::Module;

use crate::{
    budget::LiveSlot,
    guest::Guest,
    log::{GuestLog, LogBudget},
};

/// The mutable part of an instance: the guest, when one is running, and what it has logged.
struct Running {
    guest: Option<Guest>,
    log: LogBudget,
}

pub(crate) struct WasmInstance {
    running: Mutex<Running>,
    module: Module,
    manifest: Manifest,
    _slot: LiveSlot,
}

impl WasmInstance {
    /// Starts the first guest, so a module the ABI refuses is refused at instantiation.
    pub(crate) fn start(
        module: Module,
        manifest: Manifest,
        sink: Arc<dyn GuestLog>,
        slot: LiveSlot,
    ) -> Result<Self, RuntimeError> {
        let guest = Guest::start(&module)?;
        let plugin = manifest.plugin().id().clone();
        Ok(Self {
            running: Mutex::new(Running {
                guest: Some(guest),
                log: LogBudget::new(plugin, sink),
            }),
            module,
            manifest,
            _slot: slot,
        })
    }

    /// Encodes and sends a call to the guest and takes the part of the answer `pick` wants.
    ///
    /// A guest that is missing (it failed before) is started again from the cached module, so
    /// its state is fresh. A guest that fails, or whose answer `pick` refuses, is dropped.
    fn run<T>(
        &self,
        local: &LocalId,
        encode: impl FnOnce() -> Result<Vec<u8>, AbiError>,
        pick: fn(Answer) -> Option<T>,
    ) -> Result<T, RuntimeError> {
        if !self.manifest.has_contribution(local) {
            return Err(RuntimeError::UnknownContribution(local.clone()));
        }
        // Encoded before the guest is taken: a call the host cannot encode is no fault of the
        // plugin and leaves its state alone.
        let input = encode().map_err(|_| RuntimeError::InputTooLarge)?;
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if self.running.is_poisoned() {
            // A panic left the guest in an unknown state.
            running.guest = None;
            self.running.clear_poison();
        }
        let mut guest = match running.guest.take() {
            Some(guest) => guest,
            None => Guest::start(&self.module)?,
        };
        let reply = guest.call(&input)?;
        let Some(value) = pick(reply.answer) else {
            return Err(ProtocolError::WrongAnswer.into());
        };
        running.log.record(&reply.log);
        running.guest = Some(guest);
        Ok(value)
    }
}

impl PluginInstance for WasmInstance {
    fn render(&self, local: &LocalId, snapshot: &Snapshot) -> Result<View, RuntimeError> {
        self.render_borrowed(local, snapshot.into())
    }

    fn render_borrowed(
        &self,
        local: &LocalId,
        snapshot: SnapshotRef<'_>,
    ) -> Result<View, RuntimeError> {
        self.run(
            local,
            || encode_render_call_borrowed(local, snapshot),
            |answer| match answer {
                Answer::View(view) => Some(view),
                Answer::Effects(_) => None,
            },
        )
    }

    fn on_event(
        &self,
        local: &LocalId,
        event: Event,
        snapshot: &Snapshot,
    ) -> Result<Effects, RuntimeError> {
        self.on_event_borrowed(local, event, snapshot.into())
    }

    fn on_event_borrowed(
        &self,
        local: &LocalId,
        event: Event,
        snapshot: SnapshotRef<'_>,
    ) -> Result<Effects, RuntimeError> {
        self.run(
            local,
            || encode_event(local, event, snapshot),
            |answer| match answer {
                Answer::Effects(effects) => Some(effects),
                Answer::View(_) => None,
            },
        )
    }
}

fn encode_event(
    local: &LocalId,
    event: Event,
    snapshot: SnapshotRef<'_>,
) -> Result<Vec<u8>, AbiError> {
    let encoded = encode_event_call_borrowed(local, &event, snapshot);
    if matches!(encoded, Err(AbiError::TooLarge { .. }))
        && let Event::Response { key, .. } = event
    {
        // Keep the original correlation key. Cutting the body here could turn
        // a successful binary download into a different file.
        let failed = Event::Response {
            key,
            status: 0,
            body: "the answer is too large for the plugin".into(),
        };
        return encode_event_call_borrowed(local, &failed, snapshot);
    }
    encoded
}
