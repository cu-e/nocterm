use std::{
    io,
    sync::{Arc, Mutex},
};

use agent_client_protocol_schema::v1 as wire;
use serde::{Deserialize, Serialize};

use crate::mapping::OutgoingPrompt;

use super::{MAX_OUTGOING_LINE_BYTES, prompt_segments::MIN_SOURCE_BYTES};

pub(super) const PROMPT_METHOD: &str = "session/prompt";
const MAX_TICKET_LINE_BYTES: usize = 256;

/// A private request parameter, consumed by the line writer before subprocess I/O.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, agent_client_protocol::JsonRpcRequest)]
#[request(method = "session/prompt", response = wire::PromptResponse)]
#[serde(deny_unknown_fields)]
pub(crate) struct PromptTicket {
    #[serde(rename = "noctermPrompt")]
    generation: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TicketLine<'a> {
    jsonrpc: &'a str,
    id: wire::RequestId,
    method: &'a str,
    params: PromptTicket,
}

struct State {
    open: bool,
    generation: u64,
    pending: Option<OutgoingPrompt>,
}

impl State {
    fn remove(&mut self, ticket: PromptTicket) -> Option<OutgoingPrompt> {
        if self.generation == ticket.generation {
            self.pending.take()
        } else {
            None
        }
    }
}

/// The command side can stage at most one prompt per connection.
#[derive(Clone)]
pub(crate) struct PromptHandoff(Arc<Mutex<State>>);

impl PromptHandoff {
    pub(crate) fn channel() -> (Self, PromptWriter) {
        let state = Arc::new(Mutex::new(State {
            open: true,
            generation: 0,
            pending: None,
        }));
        (Self(state.clone()), PromptWriter(state))
    }

    pub(crate) fn stage(&self, prompt: OutgoingPrompt) -> Result<PromptTicket, OutgoingPrompt> {
        let mut bytes = 0usize;
        let mut large = false;
        for data in prompt.images() {
            bytes = bytes.saturating_add(data.len());
            large |= data.len() >= MIN_SOURCE_BYTES;
        }
        if !large || bytes > MAX_OUTGOING_LINE_BYTES {
            return Err(prompt);
        }
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if !state.open || state.pending.is_some() {
            return Err(prompt);
        }
        let Some(generation) = state.generation.checked_add(1) else {
            return Err(prompt);
        };
        state.generation = generation;
        state.pending = Some(prompt);
        Ok(PromptTicket { generation })
    }

    pub(crate) fn finish(&self, ticket: PromptTicket) {
        let remaining = self
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(ticket);
        drop(remaining);
    }
}

/// On transport loss, releases unsent payloads even while command handles remain.
pub(crate) struct PromptWriter(Arc<Mutex<State>>);

impl PromptWriter {
    pub(super) fn take(&self, line: &str) -> io::Result<Option<(wire::RequestId, OutgoingPrompt)>> {
        if line.len() > MAX_TICKET_LINE_BYTES || !line.contains("\"noctermPrompt\":") {
            return Ok(None);
        }
        let Ok(line) = serde_json::from_str::<TicketLine<'_>>(line) else {
            return Ok(None);
        };
        if line.method != PROMPT_METHOD || line.jsonrpc != "2.0" {
            return Ok(None);
        }
        let prompt = self
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(line.params);
        let prompt = prompt.ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "Missing outgoing ACP prompt")
        })?;
        Ok(Some((line.id, prompt)))
    }
}

impl Drop for PromptWriter {
    fn drop(&mut self) {
        let remaining = {
            let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
            state.open = false;
            state.pending.take()
        };
        drop(remaining);
    }
}
