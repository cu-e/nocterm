use super::*;
use crate::model::tools::{ToolPatch, ToolStatus};

fn call(id: &str) -> SessionUpdate {
    SessionUpdate::ToolCall(Box::new(ToolRecord::new(id, "orig")))
}

fn patch(id: &str, title: &str) -> SessionUpdate {
    SessionUpdate::ToolCallUpdate(Box::new(ToolPatch::new(
        id,
        ToolChanges::default()
            .title(title)
            .status(ToolStatus::Succeeded),
    )))
}

#[test]
fn replay_patches_match_incremental_reduction_across_duplicate_and_missing_ids() {
    let mut updates = vec![patch("same", "before"), call("same")];
    for i in 0..128 {
        let id = format!("other-{i}");
        updates.extend([call(&id), patch(&id, "done")]);
    }
    updates.extend([
        call("same"),
        patch("same", "first changed"),
        patch("missing", "ignored"),
        SessionUpdate::AgentMessageChunk(Content::text("answer")),
        SessionUpdate::AgentMessageChunk(Content::text(" continuation")),
        call("new"),
        patch("new", "last changed"),
    ]);
    let mut incremental = ThreadState::default();
    let mut bytes = resident_bytes(&incremental).unwrap();
    for update in updates.iter().cloned() {
        bytes = admit_update(&incremental, bytes, &update).unwrap();
        incremental.apply(update, 17);
    }
    let (replayed, replayed_bytes) = replay_history(None, updates, 17).unwrap();
    assert_eq!(replayed_bytes, bytes);
    assert_eq!(replayed.times, incremental.times);
    assert_eq!(
        serde_json::to_value(&replayed.entries).unwrap(),
        serde_json::to_value(&incremental.entries).unwrap()
    );
    assert!(matches!(&replayed.entries[0], Entry::Tool(call) if call.title == "first changed"));
    assert!(matches!(&replayed.entries[129], Entry::Tool(call) if call.title == "orig"));
}

#[test]
fn replay_rejects_growth_beyond_the_row_ceiling_after_tool_patches() {
    let mut updates = (0..MAX_LIVE_ENTRIES)
        .map(|i| call(&format!("tool-{i}")))
        .collect::<Vec<_>>();
    updates.push(patch("tool-19999", "done"));
    updates.push(call("over"));
    assert!(matches!(
        replay_history(None, updates, 1),
        Err(HistoryCodecError::CollectionLimit)
    ));
}

#[test]
#[ignore = "manual complete tool-history replay workload"]
fn measure_history_replay() {
    use std::{io::Write as _, time::Instant};
    let rows = std::env::var("NOCTERM_PROFILE_REPLAY_ROWS")
        .unwrap_or_else(|_| "16000".into())
        .parse::<usize>()
        .unwrap();
    let mode =
        std::env::var("NOCTERM_PROFILE_REPLAY_MODE").unwrap_or_else(|_| "interleaved".into());
    let mut updates = Vec::new();
    for i in 0..rows {
        let id = format!("tool-{i:05}");
        updates.push(call(&id));
        if mode == "interleaved" {
            updates.push(patch(&id, "done"));
        }
    }
    if mode == "deferred" {
        for i in (0..rows).rev() {
            updates.push(patch(&format!("tool-{i:05}"), "done"));
        }
    }
    let start = Instant::now();
    let (state, bytes) = replay_history(None, updates, 17).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(state.entries.len(), rows);
    assert!(state.entries.iter().all(|entry| matches!(entry, Entry::Tool(call) if call.title == if mode == "append" { "orig" } else { "done" })));
    assert!(resident_bytes(&state).unwrap() <= bytes);
    writeln!(
        std::io::stdout().lock(),
        "rows={rows} mode={mode} elapsed_ns={} admitted_bytes={bytes}",
        elapsed.as_nanos()
    )
    .unwrap();
}
