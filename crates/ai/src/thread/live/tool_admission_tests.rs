use crate::{
    history::{HistoryCodecError, MAX_RESIDENT_BYTES, retained_value_bytes},
    model::{
        extensions::Extensions,
        session::SessionUpdate,
        tools::{Location, ToolChanges, ToolContent, ToolKind, ToolPatch, ToolRecord, ToolStatus},
    },
    thread::{Entry, ThreadState, live},
};
use serde_json::{Value, json};

fn tool(payload: usize) -> ToolRecord {
    let mut record = ToolRecord::new("call", "literal output")
        .name("tool")
        .kind(ToolKind::Execute)
        .status(ToolStatus::Running)
        .content(vec![ToolContent::from("λ".repeat(payload / 2))])
        .raw_input(Some(json!({"input": "i".repeat(payload)})))
        .raw_output(Some(json!({"output": "o".repeat(payload)})))
        .meta(Some(Extensions::from(serde_json::Map::from_iter([(
            "ε\\key".into(),
            json!([true, null, "m".repeat(payload)]),
        )]))));
    record.locations = vec![Location {
        path: "example.txt".into(),
        line: Some(12),
        meta: None,
    }];
    record
}

fn state(record: ToolRecord) -> ThreadState {
    let mut state = ThreadState::default();
    state.apply(SessionUpdate::ToolCall(Box::new(record)), 42);
    state
}

#[test]
fn tool_admission_matches_owned_reduction_for_sparse_and_clearing_patches() {
    let base = tool(128);
    for original in [ToolRecord::new("call", ""), base] {
        let state = state(original.clone());
        let previous = live::resident_bytes(&state).unwrap();
        let old = retained_value_bytes(&original).unwrap();
        for mask in 0..256 {
            let patch = ToolChanges {
                kind: (mask & 1 != 0).then_some(ToolKind::Other),
                status: (mask & 2 != 0).then_some(ToolStatus::Pending),
                title: (mask & 4 != 0).then(String::new),
                name: (mask & 8 != 0).then(String::new),
                content: (mask & 16 != 0).then(Vec::new),
                locations: (mask & 32 != 0).then(Vec::new),
                raw_input: (mask & 64 != 0).then_some(Value::Null),
                raw_output: (mask & 128 != 0).then_some(Value::Null),
            };
            let mut expected = original.clone();
            expected.apply(patch.clone());
            assert_eq!(
                serde_json::to_vec(&original.projected(&patch)).unwrap(),
                serde_json::to_vec(&expected).unwrap()
            );
            let update = SessionUpdate::ToolCallUpdate(Box::new(ToolPatch::new("call", patch)));
            let admitted = live::admit_update(&state, previous, &update).unwrap();
            assert_eq!(
                admitted,
                previous - old + retained_value_bytes(&expected).unwrap()
            );
            let mut reduced = state.clone();
            reduced.apply(update, 99);
            assert!(matches!(&reduced.entries[0], Entry::Tool(actual) if actual == &expected));
            assert_eq!(reduced.times, [42]);
            assert_eq!(live::resident_bytes(&reduced).unwrap(), admitted);
        }
    }
}

#[test]
fn tool_admission_keeps_the_accepted_row_when_growth_is_rejected() {
    let record = tool(1024);
    let state = state(record.clone());
    let patch = ToolChanges::default().raw_output(json!({"output":"new".repeat(2048)}));
    let update = SessionUpdate::ToolCallUpdate(Box::new(ToolPatch::new("call", patch)));
    // Represents a document whose other rows already occupy the remaining budget.
    assert!(matches!(
        live::admit_update(&state, MAX_RESIDENT_BYTES, &update),
        Err(HistoryCodecError::StructuralLimit)
    ));
    assert!(matches!(&state.entries[0], Entry::Tool(actual) if actual == &record));
    let missing = SessionUpdate::ToolCallUpdate(Box::new(ToolPatch::new(
        "missing",
        ToolChanges::default().status(ToolStatus::Succeeded),
    )));
    assert_eq!(
        live::admit_update(&state, MAX_RESIDENT_BYTES, &missing).unwrap(),
        MAX_RESIDENT_BYTES
    );
}

#[test]
#[ignore = "manual live tool admission CPU and allocation workload"]
fn measure_live_tool_admission() {
    use std::{hint::black_box, io::Write as _, time::Instant};
    let payload = std::env::var("NOCTERM_PROFILE_TOOL_BYTES")
        .unwrap_or_else(|_| "1048576".into())
        .parse::<usize>()
        .unwrap();
    let mode = std::env::var("NOCTERM_PROFILE_TOOL_MODE").unwrap_or_else(|_| "status".into());
    let repeats = if payload < 1024 { 100_000 } else { 2_000 };
    let state = state(tool(payload));
    let previous = live::resident_bytes(&state).unwrap();
    let patch = match mode.as_str() {
        "status" => ToolChanges::default().status(ToolStatus::Succeeded),
        "output" => ToolChanges::default().raw_output(json!({
            "output": "new".repeat(payload / 3)
        })),
        "reject" => ToolChanges::default().raw_output(json!({
            "output": "new".repeat(payload)
        })),
        "clear" => ToolChanges::default().content(Vec::new()),
        _ => panic!("unknown benchmark mode"),
    };
    let update = SessionUpdate::ToolCallUpdate(Box::new(ToolPatch::new("call", patch)));
    let current = if mode == "reject" {
        MAX_RESIDENT_BYTES
    } else {
        previous
    };
    let expected = live::admit_update(&state, current, &update);
    assert_eq!(expected.is_err(), mode == "reject");
    let start = Instant::now();
    let mut digest = 0_usize;
    for _ in 0..repeats {
        let result = live::admit_update(black_box(&state), black_box(current), black_box(&update));
        digest = digest.wrapping_add(result.unwrap_or(usize::MAX));
    }
    let elapsed = start.elapsed();
    assert_eq!(digest, expected.unwrap_or(usize::MAX).wrapping_mul(repeats));
    writeln!(
        std::io::stdout().lock(),
        "mode={mode} bytes={payload} repeats={repeats} elapsed_ns={} digest={digest}",
        elapsed.as_nanos()
    )
    .unwrap();
}
