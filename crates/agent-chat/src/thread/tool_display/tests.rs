use super::*;
use nocterm_ai::model::tools::ToolRecord;
use serde_json::json;

fn normalize(displays: &mut ToolDisplays, entries: &mut Vec<Entry>) -> Vec<usize> {
    let mut saved =
        nocterm_ai::history::SavedChat::for_identity("fixture".into(), "document".into(), 0);
    saved.entries = std::mem::take(entries);
    let mut document = super::super::document::ChatDocument::new(
        saved.header.agent_id.clone(),
        nocterm_ai::execution_origin::ChatKey::new(saved.header.scope, saved.header.id.clone()),
        saved.header.updated,
    );
    document.imported_clean(&mut saved, false);
    let patches = displays.normalize(document.entries());
    let rows = patches.iter().map(|patch| patch.row()).collect();
    document.patch_tool_rows(patches, 1);
    *entries = document.entries().to_vec();
    rows
}

fn row(id: &str) -> Entry {
    Entry::Tool(ToolRecord::new(id.to_owned(), "mcp.nocterm-3.run_command").raw_input(json!({
        "server":"nocterm-3","tool":"run_command","arguments":{"terminal_id":"t1","command":"echo hello"}
    })))
}

fn record() -> Record {
    let Entry::Tool(call) = row("c1") else {
        unreachable!()
    };
    let request = tool_display::envelope(&call, "nocterm-3").unwrap();
    Record {
        server: "nocterm-3".into(),
        id: 0,
        request: tool_display::raw_envelope(&call, "nocterm-3").unwrap(),
        display: ToolDisplay::new(
            &request,
            Some("Original server · user@original.example:2222".into()),
        ),
        row: None,
        ambiguous: false,
    }
}

#[test]
fn events_can_arrive_before_or_after_execution() {
    for bridge_first in [false, true] {
        let mut displays = ToolDisplays::default();
        displays.prepare(1, 0);
        let mut entries = Vec::new();
        if bridge_first {
            displays.records.push(record());
        }
        entries.push(row("c1"));
        normalize(&mut displays, &mut entries);
        if !bridge_first {
            displays.records.push(record());
        }
        normalize(&mut displays, &mut entries);
        let Entry::Tool(call) = &entries[0] else {
            unreachable!()
        };
        assert!(
            tool_display::header(call).starts_with("Original server · user@original.example:2222")
        );
    }
}

#[test]
fn late_input_can_match_but_later_provider_updates_cannot_rewrite_verified_payload() {
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    displays.records.push(record());
    let Entry::Tool(mut call) = row("c1") else {
        unreachable!()
    };
    let input = call.raw_input.take();
    let mut entries = vec![Entry::Tool(call)];
    assert!(normalize(&mut displays, &mut entries).is_empty());
    let Entry::Tool(call) = &mut entries[0] else {
        unreachable!()
    };
    call.raw_input = input;
    assert_eq!(normalize(&mut displays, &mut entries), vec![0]);
    let Entry::Tool(call) = &mut entries[0] else {
        unreachable!()
    };
    call.title = "forged server".into();
    call.raw_input = Some(json!({"command":"echo forged"}));
    normalize(&mut displays, &mut entries);
    let Entry::Tool(call) = &entries[0] else {
        unreachable!()
    };
    let saved = ToolDisplay::from_call(call).unwrap();
    assert_eq!(saved.arguments["command"], "echo hello");
    assert!(saved.title().contains("original.example"));
}

#[test]
fn ambiguous_rows_or_requests_do_not_receive_an_invented_destination() {
    for duplicate_requests in [false, true] {
        let mut displays = ToolDisplays::default();
        displays.prepare(1, 0);
        displays.records.push(record());
        let mut entries = vec![row("c1")];
        if duplicate_requests {
            displays.records.push(record());
        } else {
            entries.push(row("c2"));
        }
        assert!(normalize(&mut displays, &mut entries).is_empty());
        for entry in entries {
            let Entry::Tool(call) = entry else {
                unreachable!()
            };
            assert!(ToolDisplay::from_call(&call).is_none());
        }
    }
}

#[test]
fn a_new_turn_cannot_backfill_an_old_unmatched_row() {
    let mut displays = ToolDisplays::default();
    let mut entries = vec![row("historical")];
    displays.prepare(2, 1);
    displays.records.push(record());
    entries.push(row("current"));
    assert_eq!(normalize(&mut displays, &mut entries), vec![1]);
    let Entry::Tool(old) = &entries[0] else {
        unreachable!()
    };
    assert!(ToolDisplay::from_call(old).is_none());
    displays.prepare(3, entries.len());
    assert!(displays.records.is_empty());
    let Entry::Tool(current) = &entries[1] else {
        unreachable!()
    };
    assert!(ToolDisplay::from_call(current).is_some());
}

#[test]
fn redaction_walk_preserves_literal_boundaries() {
    let request = tool_display::parse("exec_command", json!({"terminal_id":"t1", "program":"printf", "args":["a b","\t\r\n","ghp_abcdefghijklmnop"]})).unwrap();
    let mut display = ToolDisplay::new(&request, None);
    display.redact();
    assert_eq!(display.arguments["args"][0], "a b");
    assert_eq!(display.arguments["args"][1], "\t\r\n");
    assert!(!display.arguments.to_string().contains("abcdefgh"));
    assert!(display.redacted);
}

#[test]
fn later_duplicate_requests_revoke_an_eager_destination_association() {
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    let mut entries = vec![row("provider-a")];
    let mut bridge_b = record();
    bridge_b.display.destination = Some("Host B · root@b.example:22".into());
    displays.records.push(bridge_b);
    normalize(&mut displays, &mut entries);

    // ACP and bridge identifiers are unrelated. The request that actually
    // belongs to provider-b can arrive while provider-a is the only row.
    entries.push(row("provider-b"));
    let mut bridge_a = record();
    bridge_a.display.destination = Some("Host A · root@a.example:22".into());
    displays.records.push(bridge_a);
    normalize(&mut displays, &mut entries);

    for entry in &entries {
        let Entry::Tool(call) = entry else {
            unreachable!()
        };
        assert!(
            ToolDisplay::from_call(call).is_none_or(|display| display.destination.is_none()),
            "indistinguishable reordered requests must not claim a verified destination: {}",
            tool_display::header(call),
        );
        let header = tool_display::header(call);
        assert!(
            !header.contains("Host A") && !header.contains("Host B"),
            "{header}"
        );
    }

    // The executed literal remains authoritative even after losing the proof
    // of which destination belongs to this ACP row.
    let Entry::Tool(call) = &mut entries[0] else {
        unreachable!()
    };
    call.raw_input = Some(json!({"command":"echo provider-forged"}));
    normalize(&mut displays, &mut entries);
    let Entry::Tool(call) = &entries[0] else {
        unreachable!()
    };
    let display = ToolDisplay::from_call(call).expect("keep the verified execution payload");
    assert_eq!(display.arguments["command"], "echo hello");
    assert!(display.destination.is_none());
}

#[test]
fn a_late_duplicate_row_permanently_revokes_only_its_destination() {
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    displays.records.push(record());
    let mut entries = vec![row("first")];
    normalize(&mut displays, &mut entries);
    let Entry::Tool(call) = &mut entries[0] else {
        unreachable!()
    };
    call.meta
        .as_mut()
        .unwrap()
        .insert("external/key".into(), json!({"preserved":true}));
    entries.push(row("later"));
    normalize(&mut displays, &mut entries);
    entries.pop();
    let Entry::Tool(call) = &mut entries[0] else {
        unreachable!()
    };
    call.raw_input = Some(json!({"command":"provider replacement"}));
    normalize(&mut displays, &mut entries);
    let Entry::Tool(call) = &entries[0] else {
        unreachable!()
    };
    let display = ToolDisplay::from_call(call).unwrap();
    assert_eq!(display.destination, None);
    assert_eq!(display.arguments["command"], "echo hello");
    assert_eq!(
        call.meta.as_ref().unwrap()["external/key"],
        json!({"preserved":true})
    );
    assert!(tool_display::header(call).starts_with("Nocterm · Run command"));
}

#[test]
fn a_reordered_request_at_the_tracking_limit_revokes_the_old_host_without_losing_its_payload() {
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    let mut initial = record();
    initial.display.destination = Some("Host B · root@b.example".into());
    displays.records.push(initial);
    for index in 1..128 {
        let request = tool_display::parse(
            "run_command",
            json!({"terminal_id":"t1","command":format!("echo unrelated{index}")}),
        )
        .unwrap();
        let display = ToolDisplay::new(&request, Some("Unrelated host".into()));
        displays.record("nocterm-3".into(), &request, display);
    }
    let mut entries = vec![row("provider-a")];
    normalize(&mut displays, &mut entries);
    let Entry::Tool(call) = row("provider-b") else {
        unreachable!()
    };
    let request = tool_display::envelope(&call, "nocterm-3").unwrap();
    displays.record(
        "nocterm-3".into(),
        &request,
        ToolDisplay::new(&request, Some("Host A · root@a.example".into())),
    );
    assert_eq!(displays.records.len(), 128);
    entries.push(Entry::Tool(call));
    normalize(&mut displays, &mut entries);
    let Entry::Tool(call) = &mut entries[0] else {
        unreachable!()
    };
    call.raw_input = Some(json!({"command":"provider replacement"}));
    normalize(&mut displays, &mut entries);
    let Entry::Tool(call) = &entries[0] else {
        unreachable!()
    };
    let display = ToolDisplay::from_call(call).unwrap();
    assert_eq!(display.destination, None);
    assert_eq!(display.arguments["command"], "echo hello");
    for entry in entries {
        let Entry::Tool(call) = entry else {
            unreachable!()
        };
        assert!(
            ToolDisplay::from_call(&call)
                .and_then(|display| display.destination)
                .is_none()
        );
    }
}

#[test]
fn both_provider_spellings_match_one_snapshot_and_duplicate_rows_revoke_the_host() {
    for bridge_first in [false, true] {
        let mut displays = ToolDisplays::default();
        displays.prepare(1, 0);
        let Entry::Tool(mut call) = row("c1") else {
            unreachable!()
        };
        call.title = "mcp__nocterm-3__run_command".into();
        let mut entries = vec![Entry::Tool(call)];
        if bridge_first {
            displays.records.push(record());
        }
        normalize(&mut displays, &mut entries);
        if !bridge_first {
            displays.records.push(record());
        }
        normalize(&mut displays, &mut entries);
        let Entry::Tool(call) = &entries[0] else {
            unreachable!()
        };
        assert!(tool_display::header(call).contains("original.example"));
        entries.push(row("c2"));
        normalize(&mut displays, &mut entries);
        for entry in &entries {
            let Entry::Tool(call) = entry else {
                unreachable!()
            };
            assert!(!tool_display::header(call).contains("original.example"));
        }
    }
}

#[test]
fn completion_updates_bound_rows_and_cannot_cross_turns_or_duplicate_requests() {
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    let mut first = record();
    first.id = 5;
    displays.records.push(first);
    let mut entries = vec![row("first")];
    normalize(&mut displays, &mut entries);
    displays.finish(Some((1, 5)), Ok(json!({"text":"late result"})));
    assert_eq!(normalize(&mut displays, &mut entries), vec![0]);
    let Entry::Tool(call) = &entries[0] else {
        unreachable!()
    };
    assert!(matches!(
        ToolDisplay::from_call(call).unwrap().outcome,
        Some(tool_display::ToolOutcome::Ok(_))
    ));
    let mut second = record();
    second.id = 6;
    displays.records.push(second);
    normalize(&mut displays, &mut entries);
    displays.finish(Some((1, 6)), Err("second result".into()));
    let Entry::Tool(call) = &entries[0] else {
        unreachable!()
    };
    assert!(
        ToolDisplay::from_call(call).unwrap().outcome.is_none(),
        "ambiguity removes unverified outcomes"
    );
    displays.prepare(2, entries.len());
    let mut next = record();
    next.id = 5;
    displays.records.push(next);
    displays.finish(Some((1, 5)), Err("old turn result".into()));
    assert!(matches!(
        displays.records[0].display.outcome,
        Some(tool_display::ToolOutcome::Pending)
    ));
}

#[test]
fn an_execution_completed_before_its_provider_row_binds_the_saved_outcome() {
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    let mut completed = record();
    completed.id = 5;
    displays.records.push(completed);
    displays.finish(Some((1, 5)), Ok(json!({"text":"completed before row"})));
    let mut entries = vec![row("late-provider-row")];
    assert_eq!(normalize(&mut displays, &mut entries), vec![0]);
    let Entry::Tool(call) = &entries[0] else {
        unreachable!()
    };
    let restored: ToolRecord = serde_json::from_value(serde_json::to_value(call).unwrap()).unwrap();
    let Some(tool_display::ToolOutcome::Ok(value)) =
        ToolDisplay::from_call(&restored).unwrap().outcome
    else {
        panic!("a late row must preserve the completed bridge outcome");
    };
    assert_eq!(value, json!({"text":"completed before row"}));
}

#[test]
fn provider_only_rows_are_not_annotated_and_late_bridge_records_still_bind() {
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    let mut entries = vec![
        Entry::Tool(ToolRecord::new("provider", "Provider activity")),
        row("c1"),
    ];
    assert!(normalize(&mut displays, &mut entries).is_empty());
    assert!(
        entries.iter().all(
            |entry| matches!(entry, Entry::Tool(call) if ToolDisplay::from_call(call).is_none())
        )
    );
    displays.records.push(record());
    assert_eq!(normalize(&mut displays, &mut entries), vec![1]);
    assert!(matches!(&entries[0], Entry::Tool(call) if ToolDisplay::from_call(call).is_none()));
    assert!(matches!(&entries[1], Entry::Tool(call) if ToolDisplay::from_call(call).is_some()));
}

#[test]
#[ignore = "manual provider-only and bridge reconciliation workload"]
fn measure_dense_tool_display_reconciliation() {
    use std::{hint::black_box, io::Write as _, time::Instant};
    let rows = std::env::var("NOCTERM_PROFILE_TOOL_ROWS")
        .unwrap_or_else(|_| "16000".into())
        .parse::<usize>()
        .unwrap();
    let bridge = std::env::var("NOCTERM_PROFILE_TOOL_BRIDGE").as_deref() == Ok("1");
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    let mut entries = (0..rows)
        .map(|index| {
            Entry::Tool(ToolRecord::new(
                format!("provider-{index:05}"),
                "Provider activity",
            ))
        })
        .collect::<Vec<_>>();
    if bridge {
        displays.records.push(record());
        entries.push(row("local"));
        assert_eq!(normalize(&mut displays, &mut entries), vec![rows]);
    }
    let repeats = if bridge { 200 } else { 5_000 };
    let start = Instant::now();
    for _ in 0..repeats {
        assert!(black_box(displays.normalize(black_box(&entries))).is_empty());
    }
    let elapsed = start.elapsed();
    writeln!(
        std::io::stdout().lock(),
        "rows={rows} bridge={bridge} repeats={repeats} elapsed_ns={}",
        elapsed.as_nanos()
    )
    .unwrap();
}

#[test]
#[ignore = "manual bridge envelope comparison workload"]
fn measure_bridge_envelope_comparisons() {
    use std::{hint::black_box, io::Write as _, time::Instant};
    let rows = std::env::var("NOCTERM_PROFILE_BRIDGE_ROWS")
        .unwrap_or_else(|_| "2000".into())
        .parse::<usize>()
        .unwrap();
    let payload = std::env::var("NOCTERM_PROFILE_BRIDGE_BYTES")
        .unwrap_or_else(|_| "1024".into())
        .parse::<usize>()
        .unwrap();
    let records = std::env::var("NOCTERM_PROFILE_BRIDGE_RECORDS")
        .unwrap_or_else(|_| "1".into())
        .parse::<usize>()
        .unwrap();
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    let mut entries = (0..rows)
        .map(|i| {
            let arguments = json!({"index":i,"fixture":"x".repeat(payload)});
            if i < records {
                displays.record_raw(
                    "nocterm-3".into(),
                    ("fixture".into(), arguments.clone()),
                    ToolDisplay::requested("fixture".into(), arguments.clone()),
                );
            }
            Entry::Tool(
                ToolRecord::new(format!("row-{i:05}"), "mcp.nocterm-3.fixture")
                    .raw_input(arguments),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        normalize(&mut displays, &mut entries),
        (0..records).collect::<Vec<_>>()
    );
    let repeats = 100;
    let start = Instant::now();
    for _ in 0..repeats {
        assert!(black_box(displays.normalize(black_box(&entries))).is_empty());
    }
    let elapsed = start.elapsed();
    writeln!(
        std::io::stdout().lock(),
        "rows={rows} bytes={payload} records={records} repeats={repeats} elapsed_ns={}",
        elapsed.as_nanos()
    )
    .unwrap();
}

#[test]
fn an_already_annotated_matching_row_still_makes_an_unbound_request_ambiguous() {
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    let mut entries = vec![row("annotated"), row("new")];
    let Entry::Tool(call) = &mut entries[0] else {
        unreachable!()
    };
    let bridge = record();
    bridge.display.attach(call);
    displays.records.push(bridge);
    assert!(normalize(&mut displays, &mut entries).is_empty());
    let Entry::Tool(new) = &entries[1] else {
        unreachable!()
    };
    assert!(ToolDisplay::from_call(new).is_none());
}

#[test]
fn a_bound_id_and_a_different_matching_row_revoke_the_destination_even_after_input_changes() {
    let mut displays = ToolDisplays::default();
    displays.prepare(1, 0);
    displays.records.push(record());
    let mut entries = vec![row("bound")];
    assert_eq!(normalize(&mut displays, &mut entries), vec![0]);
    let Entry::Tool(call) = &mut entries[0] else {
        unreachable!()
    };
    call.raw_input = Some(json!({"unrelated":true}));
    entries.push(row("other"));
    assert_eq!(normalize(&mut displays, &mut entries), vec![0]);
    let Entry::Tool(call) = &entries[0] else {
        unreachable!()
    };
    let display = ToolDisplay::from_call(call).unwrap();
    assert!(display.destination.is_none());
    assert_eq!(display.arguments["command"], "echo hello");
}
