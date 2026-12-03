//! Pure live-transcript admission. A stream is bounded before it mutates accepted rows.
use super::{Entry, ThreadState};
use crate::{
    history::{HistoryCodecError, MAX_RESIDENT_BYTES, retained_value_bytes},
    model::{
        content::Content,
        controls::Change,
        session::SessionUpdate,
        tools::{ToolChanges, ToolPatch, ToolRecord},
    },
};
use std::vec;

const MAX_LIVE_ENTRIES: usize = 20_000;
mod tool_rows;
pub use tool_rows::ToolRows;
pub fn resident_bytes(state: &ThreadState) -> Result<usize, HistoryCodecError> {
    Ok(retained_value_bytes(&state.entries)?
        .saturating_add(plan_bytes(state.plan.as_ref()))
        .saturating_add(retained_value_bytes(&state.title)?)
        .saturating_add(usage_bytes(state.usage.as_ref())?)
        .saturating_add(state.times.len().saturating_mul(8)))
}
fn plan_bytes(value: Option<&crate::model::plan::Plan>) -> usize {
    value.map_or(0, |plan| {
        plan.entries.iter().fold(1024usize, |bytes, entry| {
            bytes
                .saturating_add(entry.content.len().saturating_mul(2))
                .saturating_add(1024)
        })
    })
}
fn usage_bytes(
    value: Option<&crate::model::usage::ContextUsage>,
) -> Result<usize, HistoryCodecError> {
    value.map_or(Ok(0), |usage| {
        Ok(retained_value_bytes(&usage.meta)?
            .saturating_add(
                usage
                    .cost
                    .as_ref()
                    .map_or(0, |cost| cost.currency.len().saturating_mul(2)),
            )
            .saturating_add(1024))
    })
}
pub fn admit_user(
    state: &ThreadState,
    current: usize,
    content: &[Content],
) -> Result<usize, HistoryCodecError> {
    if state.entries.len() >= MAX_LIVE_ENTRIES {
        return Err(HistoryCodecError::CollectionLimit);
    }
    let next = current
        .saturating_add(retained_value_bytes(&content)?)
        .saturating_add(4096);
    if next > MAX_RESIDENT_BYTES {
        return Err(HistoryCodecError::StructuralLimit);
    }
    Ok(next)
}
/// Computes only the changed content; a text append never rescans the existing message.
pub fn admit_update(
    state: &ThreadState,
    current: usize,
    update: &SessionUpdate,
) -> Result<usize, HistoryCodecError> {
    if let SessionUpdate::ToolCallUpdate(patch) = update {
        return match state.entries.iter().find_map(|entry| match entry {
            Entry::Tool(call) if call.id == patch.id => Some(call),
            _ => None,
        }) {
            Some(record) => admit_tool_change(record, &patch.changes, current, state.entries.len()),
            None => Ok(current),
        };
    }
    let Some((removed, added, row)) = update_change(state, update)? else {
        return Ok(current);
    };
    if state.entries.len().saturating_add(usize::from(row)) > MAX_LIVE_ENTRIES {
        return Err(HistoryCodecError::CollectionLimit);
    }
    checked_bytes(
        current
            .saturating_sub(removed)
            .saturating_add(added)
            .saturating_add(usize::from(row) * 8),
    )
}

fn checked_bytes(bytes: usize) -> Result<usize, HistoryCodecError> {
    if bytes > MAX_RESIDENT_BYTES {
        return Err(HistoryCodecError::StructuralLimit);
    }
    Ok(bytes)
}

/// Build a replacement from a provider's complete history. Adjacent fragments
/// of a text row share one reservation after they pass the normal live budget.
pub fn replay_history(
    title: Option<String>,
    updates: Vec<SessionUpdate>,
    now: u64,
) -> Result<(ThreadState, usize), HistoryCodecError> {
    let mut state = ThreadState {
        title,
        ..ThreadState::default()
    };
    let mut bytes = resident_bytes(&state)?;
    let mut updates = updates.into_iter();
    let mut tool_rows = ToolRows::default();
    while let Some(update) = updates.next() {
        if let SessionUpdate::ToolCallUpdate(patch) = update {
            bytes = replay_tool_patch(&mut state, &mut tool_rows, bytes, *patch)?;
            continue;
        }
        bytes = admit_update(&state, bytes, &update)?;
        let rows_before = state.entries.len();
        let kind = match &update {
            SessionUpdate::AgentMessageChunk(Content::Text(_)) => Some(false),
            SessionUpdate::AgentThoughtChunk(Content::Text(_)) => Some(true),
            _ => None,
        };
        state.apply(update, now);
        if let Some(Entry::Tool(call)) = state.entries.get(rows_before) {
            tool_rows.appended(&call.id, rows_before);
        }
        if let Some(thought) = kind {
            let new_row = state.entries.len() != rows_before;
            bytes = append_text_run(&mut state, bytes, &mut updates, thought, new_row)?;
        }
    }
    Ok((state, bytes))
}

fn replay_tool_patch(
    state: &mut ThreadState,
    tool_rows: &mut ToolRows,
    bytes: usize,
    patch: ToolPatch,
) -> Result<usize, HistoryCodecError> {
    let Some(row) = tool_rows.find(&state.entries, &patch.id) else {
        return Ok(bytes);
    };
    let rows = state.entries.len();
    let Entry::Tool(call) = &mut state.entries[row] else {
        unreachable!("tool row lookup returns a matching tool");
    };
    let bytes = admit_tool_change(call, &patch.changes, bytes, rows)?;
    call.apply(patch.changes);
    Ok(bytes)
}

fn text_fragment(update: &SessionUpdate, thought: bool) -> Option<&str> {
    match (update, thought) {
        (SessionUpdate::AgentMessageChunk(Content::Text(text)), false)
        | (SessionUpdate::AgentThoughtChunk(Content::Text(text)), true) => Some(&text.text),
        _ => None,
    }
}

fn appended_text_bytes(length: usize) -> usize {
    length.saturating_mul(2)
}

fn append_text_run(
    state: &mut ThreadState,
    bytes: usize,
    updates: &mut vec::IntoIter<SessionUpdate>,
    thought: bool,
    new_row: bool,
) -> Result<usize, HistoryCodecError> {
    let (count, length) = updates
        .as_slice()
        .iter()
        .map_while(|update| text_fragment(update, thought))
        .fold((0, 0usize), |(count, length), text| {
            (count + 1, length.saturating_add(text.len()))
        });
    if count == 0 {
        return Ok(bytes);
    }
    let bytes = checked_bytes(bytes.saturating_add(appended_text_bytes(length)))?;
    let Some(Entry::Agent(row) | Entry::Thought(row)) = state.entries.last_mut() else {
        unreachable!("applying a text fragment creates or extends a text row");
    };
    if new_row {
        row.reserve_exact(length);
    } else {
        // Metadata can separate runs that still append to the same row.
        row.reserve(length);
    }
    for update in updates.take(count) {
        row.push_str(text_fragment(&update, thought).expect("counted text fragment"));
    }
    Ok(bytes)
}

fn update_change(
    state: &ThreadState,
    update: &SessionUpdate,
) -> Result<Option<(usize, usize, bool)>, HistoryCodecError> {
    let change = match update {
        SessionUpdate::AgentMessageChunk(content) | SessionUpdate::AgentThoughtChunk(content) => {
            let thought = matches!(update, SessionUpdate::AgentThoughtChunk(_));
            match (content, state.entries.last(), thought) {
                (Content::Text(text), Some(Entry::Agent(_)), false)
                | (Content::Text(text), Some(Entry::Thought(_)), true) => {
                    (0, appended_text_bytes(text.text.len()), false)
                }
                _ => (0, retained_value_bytes(content)?.saturating_add(4096), true),
            }
        }
        SessionUpdate::UserMessageChunk(content) => (
            0,
            retained_value_bytes(content)?.saturating_add(4096),
            !matches!(state.entries.last(), Some(Entry::User(_))),
        ),
        SessionUpdate::ToolCall(call) => {
            (0, retained_value_bytes(call)?.saturating_add(4096), true)
        }
        _ => return control_change(state, update),
    };
    Ok(Some(change))
}
/// Admits replacement of a tool row already located by the transcript owner.
/// The owner must still apply the same patch only after the budget succeeds.
pub fn admit_tool_change(
    original: &ToolRecord,
    changes: &ToolChanges,
    current: usize,
    rows: usize,
) -> Result<usize, HistoryCodecError> {
    let candidate = original.projected(changes);
    let removed = retained_value_bytes(original)?;
    let added = retained_value_bytes(&candidate)?;
    if rows > MAX_LIVE_ENTRIES {
        return Err(HistoryCodecError::CollectionLimit);
    }
    checked_bytes(current.saturating_sub(removed).saturating_add(added))
}
fn control_change(
    state: &ThreadState,
    update: &SessionUpdate,
) -> Result<Option<(usize, usize, bool)>, HistoryCodecError> {
    let change = match update {
        SessionUpdate::Plan(plan) => (
            plan_bytes(state.plan.as_ref()),
            plan_bytes(Some(plan)),
            false,
        ),
        SessionUpdate::SessionInfoUpdate(info) => match &info.title {
            Change::Set(title) => (
                retained_value_bytes(&state.title)?,
                retained_value_bytes(&Some(title))?,
                false,
            ),
            Change::Clear | Change::Keep => return Ok(None),
        },
        SessionUpdate::UsageUpdate(usage) => (
            usage_bytes(state.usage.as_ref())?,
            usage_bytes(Some(usage))?,
            false,
        ),
        _ => return Ok(None),
    };
    Ok(Some(change))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_preserves_mixed_text_rows_titles_timestamps_and_the_admitted_size() {
        use crate::model::session::SessionInfo;
        let title = Some("Original".into());
        let updates = vec![
            SessionUpdate::AgentMessageChunk(Content::text("")),
            SessionUpdate::AgentMessageChunk(Content::text("λ")),
            SessionUpdate::SessionInfoUpdate(SessionInfo {
                title: Change::Set("Provider title".into()),
                activity: None,
                meta: None,
            }),
            SessionUpdate::AgentMessageChunk(Content::text("中")),
            SessionUpdate::AgentMessageChunk(Content::text("🐈")),
            SessionUpdate::AgentThoughtChunk(Content::text("think")),
            SessionUpdate::AgentThoughtChunk(Content::text("ing")),
            SessionUpdate::UserMessageChunk(Content::text("next")),
            SessionUpdate::AgentMessageChunk(Content::text("answer")),
        ];
        let mut incremental = ThreadState {
            title: title.clone(),
            ..ThreadState::default()
        };
        let mut admitted = resident_bytes(&incremental).unwrap();
        for update in updates.iter().cloned() {
            admitted = admit_update(&incremental, admitted, &update).unwrap();
            incremental.apply(update, 17);
        }
        let (restored, bytes) = replay_history(title, updates, 17).unwrap();
        assert_eq!(restored.title, incremental.title);
        assert_eq!(restored.times, incremental.times);
        assert_eq!(
            serde_json::to_value(restored.entries).unwrap(),
            serde_json::to_value(incremental.entries).unwrap()
        );
        assert_eq!(bytes, admitted);
    }

    #[test]
    fn replay_refuses_a_text_run_that_would_exceed_the_live_budget() {
        let first = SessionUpdate::AgentMessageChunk(Content::text(
            "x".repeat(MAX_RESIDENT_BYTES / 2 - 16 * 1024),
        ));
        let empty = ThreadState::default();
        let bytes = resident_bytes(&empty).unwrap();
        assert!(admit_update(&empty, bytes, &first).is_ok());
        let tail = SessionUpdate::AgentMessageChunk(Content::text("x".repeat(32 * 1024)));
        assert!(matches!(
            replay_history(None, vec![first, tail], 17),
            Err(HistoryCodecError::StructuralLimit)
        ));
    }

    #[test]
    fn repeated_small_chunks_refuse_before_changing_the_accepted_transcript() {
        let mut state = ThreadState::default();
        let mut bytes = resident_bytes(&state).unwrap();
        let update = SessionUpdate::AgentMessageChunk(Content::text("x".repeat(1024 * 1024)));
        let mut accepted = 0;
        while let Ok(next) = admit_update(&state, bytes, &update) {
            state.apply(update.clone(), 1);
            bytes = next;
            assert!(resident_bytes(&state).unwrap() <= bytes);
            accepted += 1;
        }
        assert!(accepted > 1 && accepted < MAX_RESIDENT_BYTES / (1024 * 1024));
        assert!(matches!(
            admit_update(&state, bytes, &update),
            Err(HistoryCodecError::StructuralLimit)
        ));
        assert!(
            matches!(&state.entries[0], Entry::Agent(text) if text.len() == accepted * 1024 * 1024)
        );
    }
    #[test]
    fn replacing_a_tool_payload_releases_its_previous_charge() {
        use crate::model::tools::{ToolChanges, ToolPatch, ToolRecord};
        let mut state = ThreadState::default();
        state.apply(
            SessionUpdate::ToolCall(Box::new(ToolRecord::new("tool", "x".repeat(4096)))),
            1,
        );
        let bytes = resident_bytes(&state).unwrap();
        let update = SessionUpdate::ToolCallUpdate(Box::new(ToolPatch::new(
            "tool",
            ToolChanges::default().title("done"),
        )));
        assert!(admit_update(&state, bytes, &update).unwrap() < bytes);
    }
    #[test]
    fn mixed_updates_keep_the_complete_live_state_inside_the_admitted_budget() {
        use crate::model::{
            plan::{Plan, PlanEntry, PlanPriority, PlanStatus},
            session::SessionInfo,
            tools::{ToolChanges, ToolPatch, ToolRecord},
            usage::ContextUsage,
        };
        let mut state = ThreadState::default();
        let mut bytes = resident_bytes(&state).unwrap();
        let updates = vec![
            SessionUpdate::AgentMessageChunk(Content::text("answer")),
            SessionUpdate::AgentThoughtChunk(Content::text("thinking")),
            SessionUpdate::ToolCall(Box::new(ToolRecord::new("tool", "command"))),
            SessionUpdate::ToolCallUpdate(Box::new(ToolPatch::new(
                "tool",
                ToolChanges::default().raw_output(serde_json::json!({"output": "x".repeat(4096)})),
            ))),
            SessionUpdate::Plan(Plan {
                entries: vec![PlanEntry {
                    content: "plan".repeat(1024),
                    priority: PlanPriority::High,
                    status: PlanStatus::Pending,
                }],
            }),
            SessionUpdate::UsageUpdate(ContextUsage::new(10, 100).meta(
                crate::model::extensions::Extensions::from(serde_json::Map::from_iter([(
                    "detail".into(),
                    serde_json::json!("x".repeat(2048)),
                )])),
            )),
            SessionUpdate::SessionInfoUpdate(SessionInfo {
                title: Change::Set("title".repeat(1024)),
                ..Default::default()
            }),
        ];
        for update in updates {
            bytes = admit_update(&state, bytes, &update).unwrap();
            state.apply(update, 1);
            assert!(resident_bytes(&state).unwrap() <= bytes);
        }
        let content = vec![Content::text("user prompt")];
        bytes = admit_user(&state, bytes, &content).unwrap();
        state.push_user(content, 1);
        assert!(resident_bytes(&state).unwrap() <= bytes);
    }
}

#[cfg(test)]
mod tool_admission_tests;

#[cfg(test)]
mod replay_tool_tests;
