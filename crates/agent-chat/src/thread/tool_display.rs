//! Reconciles the ACP activity stream with the requests our bridge executed.
//! Neither provider titles nor today's attachment list establishes a destination.
#[cfg(test)]
use nocterm_ai::TerminalCall;
use nocterm_ai::model::ids::ToolId;
use nocterm_ai::model::tools::ToolRecord;
use nocterm_ai::{
    ToolFailure,
    thread::Entry,
    tool_display::{self, RawEnvelope, ToolDisplay},
};

const MAX_RECORDS: usize = 128;

#[derive(Default)]
pub(super) struct ToolDisplays {
    turn: Option<u64>,
    start: usize,
    records: Vec<Record>,
    next_id: u64,
}

struct Record {
    server: String,
    id: u64,
    request: (String, serde_json::Value),
    display: ToolDisplay,
    row: Option<ToolId>,
    ambiguous: bool,
}

impl Record {
    fn matches(&self, call: &ToolRecord, envelope: Option<&RawEnvelope<'_>>) -> bool {
        self.row.as_ref() == Some(&call.id) || self.request_matches(envelope)
    }

    fn request_matches(&self, envelope: Option<&RawEnvelope<'_>>) -> bool {
        envelope.is_some_and(|envelope| envelope.matches(&self.server, &self.request))
    }

    fn revoke_destination(&mut self) {
        self.ambiguous = true;
        self.display.destination = None;
        self.display.outcome = None;
    }
}

impl ToolDisplays {
    pub(super) fn finish(
        &mut self,
        token: Option<(u64, u64)>,
        result: Result<serde_json::Value, ToolFailure>,
    ) {
        let Some((turn, id)) = token else {
            return;
        };
        if self.turn != Some(turn) {
            return;
        }
        if let Some(record) = self
            .records
            .iter_mut()
            .find(|record| record.id == id && !record.ambiguous)
        {
            record.display.finish(result);
        }
    }
    pub(super) fn finalize(&mut self, turn: u64) {
        if self.turn != Some(turn) {
            return;
        }
        for record in &mut self.records {
            if matches!(
                record.display.outcome,
                Some(tool_display::ToolOutcome::Pending)
            ) {
                record.display.finish(Err("Request cancelled.".into()));
            }
        }
    }

    pub(super) fn prepare(&mut self, turn: u64, entries: usize) {
        if self.turn != Some(turn) {
            self.turn = Some(turn);
            self.start = entries;
            self.records.clear();
        }
    }

    pub(super) fn normalize(
        &mut self,
        entries: &[Entry],
    ) -> Vec<super::document::ToolMetadataPatch> {
        if self.records.is_empty() {
            return Vec::new();
        }
        self.revoke_ambiguous_destinations(entries);
        let has_unbound = self
            .records
            .iter()
            .any(|record| !record.ambiguous && record.row.is_none());
        let mut changed = Vec::new();
        for (index, entry) in entries.iter().enumerate().skip(self.start) {
            let Entry::Tool(call) = entry else {
                continue;
            };
            let bound = self
                .records
                .iter()
                .position(|record| record.row.as_ref() == Some(&call.id));
            let candidate = bound.or_else(|| {
                if !has_unbound {
                    return None;
                }
                let envelope = RawEnvelope::from_call(call)?;
                let candidate = unique(self.records.iter().enumerate().filter_map(
                    |(index, record)| {
                        (!record.ambiguous
                            && record.row.is_none()
                            && record.request_matches(Some(&envelope)))
                        .then_some(index)
                    },
                ))?;
                // The preceding ambiguity pass already proved there is at
                // most one matching row for every unbound, non-ambiguous record.
                (!ToolDisplay::has_valid_metadata(call)).then_some(candidate)
            });
            let Some(candidate) = candidate else {
                continue;
            };
            let record = &mut self.records[candidate];
            if record.row.is_none() {
                record.row = Some(call.id.clone());
            }
            if let Ok(value) = serde_json::to_value(&record.display)
                && call
                    .meta
                    .as_ref()
                    .and_then(|meta| meta.get(tool_display::META_KEY))
                    != Some(&value)
            {
                changed.push(super::document::ToolMetadataPatch::new(index, value));
            }
        }
        changed
    }

    fn revoke_ambiguous_destinations(&mut self, entries: &[Entry]) {
        for index in 0..self.records.len() {
            let record = &self.records[index];
            let ambiguous = record.ambiguous
                || self
                    .records
                    .iter()
                    .filter(|other| {
                        other.server == record.server && other.request == record.request
                    })
                    .take(2)
                    .count()
                    > 1;
            if ambiguous {
                self.records[index].revoke_destination();
            }
        }
        if self.records.iter().any(|record| !record.ambiguous) {
            self.revoke_duplicate_rows(&entries[self.start..]);
        }
    }

    fn revoke_duplicate_rows(&mut self, entries: &[Entry]) {
        // Each record only needs to distinguish zero, one, or multiple rows.
        // Parse a row's envelope once, irrespective of the number of bridge records.
        let mut seen = [false; MAX_RECORDS];
        for entry in entries {
            let Entry::Tool(call) = entry else {
                continue;
            };
            let envelope = RawEnvelope::from_call(call);
            for (record, seen) in self.records.iter_mut().zip(&mut seen) {
                if !record.ambiguous && record.matches(call, envelope.as_ref()) {
                    if *seen {
                        record.revoke_destination();
                    } else {
                        *seen = true;
                    }
                }
            }
        }
    }

    pub(super) fn record_raw(
        &mut self,
        server: String,
        request: (String, serde_json::Value),
        display: ToolDisplay,
    ) -> Option<u64> {
        if self.records.len() >= MAX_RECORDS {
            for record in &mut self.records {
                if record.server == server && record.request == request {
                    record.revoke_destination();
                }
            }
            return None;
        }
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        self.records.push(Record {
            id,
            server,
            request,
            display,
            row: None,
            ambiguous: false,
        });
        Some(id)
    }

    #[cfg(test)]
    fn record(&mut self, server: String, request: &TerminalCall, display: ToolDisplay) {
        let (tool, arguments) = tool_display::request(request);
        self.record_raw(server, (tool.into(), arguments), display);
    }
}

fn unique<T>(mut matches: impl Iterator<Item = T>) -> Option<T> {
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests;
