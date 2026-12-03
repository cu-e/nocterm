use super::*;
use crate::model::session::SessionUpdate;
use crate::model::tools::ToolRecord;

fn command(server: &str) -> ToolRecord {
    ToolRecord::new("c1", format!("mcp.{server}.run_command")).raw_input(json!({
        "server":server,"tool":"run_command","arguments":{"terminal_id":"t1","command":"echo hello"}
    }))
}

#[test]
fn envelope_requires_exact_server_and_validated_arguments() {
    let mut call = command("nocterm-3");
    assert!(envelope(&call, "nocterm-3").is_some());
    assert!(envelope(&call, "nocterm-30").is_none());
    call.raw_input.as_mut().unwrap()["arguments"]["command"] = json!("echo hello\necho forged");
    assert!(envelope(&call, "nocterm-3").is_none());
    call.raw_input = Some(json!({"arguments":{"command":"echo not nocterm"}}));
    assert!(envelope(&call, "nocterm-3").is_none());
    call.raw_input = Some(json!({"terminal_id":"t1","command":"echo direct"}));
    assert!(envelope(&call, "nocterm-3").is_some());
    call.name = Some("mcp.foreign.run_command".into());
    assert!(envelope(&call, "nocterm-3").is_none());
}

#[test]
fn local_metadata_survives_history_and_provider_metadata_is_removed() {
    let mut call = command("nocterm-3");
    let request = envelope(&call, "nocterm-3").unwrap();
    let display = ToolDisplay::new(&request, Some("Production · root@actual.example:22".into()));
    display.attach(&mut call);
    let restored: ToolRecord =
        serde_json::from_value(serde_json::to_value(&call).unwrap()).unwrap();
    assert!(header(&restored).starts_with("Production · root@actual.example:22 · Run command"));
    let mut incoming = SessionUpdate::ToolCall(Box::new(restored));
    strip_provider_meta(&mut incoming);
    let SessionUpdate::ToolCall(incoming) = incoming else {
        unreachable!()
    };
    assert!(ToolDisplay::from_call(&incoming).is_none());
    assert!(header(&incoming).starts_with("Nocterm · Run command"));
    assert!(!header(&incoming).contains("actual.example"));
}

#[test]
fn fallback_never_guesses_a_host_or_relabels_external_tools() {
    let call = command("nocterm-3");
    assert!(header(&call).starts_with("Nocterm · Run command"));
    for title in [
        "Guardian Review",
        "mcp.external.run_command",
        "mcp.nocterm-forged.run_command",
    ] {
        let call = ToolRecord::new("c1", title);
        assert!(header(&call).starts_with(title));
    }
}

#[test]
fn redaction_expansion_keeps_a_verified_display_without_weakening_execution_validation() {
    let command = "password=1 ".repeat(1400);
    assert!(command.len() < crate::MAX_INPUT_BYTES);
    let request = parse("run_command", json!({"terminal_id":"t1","command":command})).unwrap();
    let mut display = ToolDisplay::new(&request, Some("Original host".into()));
    display.redact();
    assert!(display.arguments["command"].as_str().unwrap().len() > crate::MAX_INPUT_BYTES);
    assert!(parse("run_command", display.arguments.clone()).is_none());
    let mut call = ToolRecord::new("c1", "provider title");
    display.attach(&mut call);
    let saved = ToolDisplay::from_call(&call).unwrap();
    assert!(saved.redacted);
    assert!(saved.title().starts_with("Original host"));
    assert!(saved.display_request().is_some());
    assert!(!saved.arguments.to_string().contains("password=1"));
}

#[test]
fn a_foreign_tool_name_cannot_impersonate_a_nocterm_envelope() {
    let mut call = command("nocterm-3");
    call.name = Some("mcp.external.run_command".into());
    assert!(
        envelope(&call, "nocterm-3").is_none(),
        "a matching raw server field cannot override the explicit foreign tool identity",
    );
}

#[test]
fn a_foreign_title_or_mismatched_explicit_tool_cannot_impersonate_the_envelope() {
    let mut call = command("nocterm-3");
    call.title = "mcp.external.run_command".into();
    assert!(envelope(&call, "nocterm-3").is_none());
    call.name = Some("mcp.nocterm-3.send_input".into());
    assert!(envelope(&call, "nocterm-3").is_none());
    call.name = None;
    call.title = "Run command".into();
    assert!(envelope(&call, "nocterm-3").is_some());
}

#[test]
fn exact_provider_spellings_share_identity_and_validate_wrappers() {
    let input =
        json!({"terminal_id":"t1", "program":"bash", "args":["-lc","printf '%s\\n' 'hello'"]});
    let expected = request(&parse("exec_command", input.clone()).unwrap()).1;
    for title in [
        "mcp.nocterm-17.exec_command",
        "mcp__nocterm-17__exec_command",
    ] {
        for wrapped in [false, true] {
            let args = if wrapped {
                json!({"server":"nocterm-17", "tool":"exec_command", "arguments":input})
            } else {
                input.clone()
            };
            let call = ToolRecord::new("screenshot", title).raw_input(args);
            assert_eq!(request(&envelope(&call, "nocterm-17").unwrap()).1, expected);
            assert!(envelope(&call, "nocterm-1").is_none());
            assert!(header(&call).starts_with("Nocterm · Execute program"));
            assert!(ToolDisplay::from_call(&call).is_none());
        }
    }
    let mut call = ToolRecord::new("c1", "mcp__nocterm-17__exec_command").raw_input(input);
    call.name = Some("mcp.nocterm-17.exec_command".into());
    assert!(envelope(&call, "nocterm-17").is_some());
    call.name = Some("mcp__nocterm-170__exec_command".into());
    assert!(envelope(&call, "nocterm-17").is_none());
}

#[test]
fn malformed_and_foreign_doubleunderscore_calls_keep_the_provider_label() {
    for title in [
        "mcp__foreign__exec_command",
        "mcp__nocterm-x__exec_command",
        "mcp__nocterm-17__exec_command__extra",
        "mcp__nocterm-17__unknown",
        "mcp__nocterm-17_exec_command",
    ] {
        let call =
            ToolRecord::new("c1", title).raw_input(json!({"terminal_id":"t1", "program":"true"}));
        assert!(requested_call(&call).is_none(), "{title}");
        assert!(envelope(&call, "nocterm-17").is_none());
        assert!(header(&call).starts_with(title));
    }
    for input in [
        json!({"server":"nocterm-170", "tool":"exec_command", "arguments":{"terminal_id":"t1", "program":"true"}}),
        json!({"server":"nocterm-17", "tool":"send_input", "arguments":{"terminal_id":"t1", "text":"foreign"}}),
        json!({"server":"nocterm-17", "arguments":{"terminal_id":"t1", "program":"true"}}),
    ] {
        let call = ToolRecord::new("c1", "mcp__nocterm-17__exec_command").raw_input(input);
        assert!(requested_call(&call).is_none());
        assert!(header(&call).starts_with("mcp__nocterm-17__exec_command"));
    }
}

#[test]
fn hermes_spelling_shares_identity_with_the_registered_server() {
    let input = json!({"terminal_id":"t2", "program":"sh", "args":["-c","qm config 9000"]});
    let call = ToolRecord::new("h1", "mcp_nocterm_3_exec_command").raw_input(input.clone());
    let expected = request(&parse("exec_command", input).unwrap());
    assert_eq!(request(&envelope(&call, "nocterm-3").unwrap()), expected);
    assert_eq!(request(&requested_call(&call).unwrap()), expected);
    assert!(envelope(&call, "nocterm-30").is_none());
    assert!(header(&call).starts_with("Nocterm · Execute program"));
    assert_eq!(bridge_server_name(3), "nocterm-3");
}

#[test]
fn hermes_omits_the_input_of_calls_without_arguments() {
    let call = ToolRecord::new("h1", "mcp_nocterm_12_list_terminals");
    assert!(matches!(
        envelope(&call, "nocterm-12"),
        Some(TerminalCall::ListTerminals)
    ));
    assert!(header(&call).starts_with("Nocterm · List terminals"));
    // A tool that needs arguments is not complete without them.
    let call = ToolRecord::new("h1", "mcp_nocterm_12_run_command");
    assert!(envelope(&call, "nocterm-12").is_none());
    assert!(header(&call).starts_with("Nocterm · Run command"));
}

#[test]
fn malformed_and_foreign_hermes_names_keep_the_provider_label() {
    for title in [
        "mcp_nocterm_x_run_command",
        "mcp_nocterm_3run_command",
        "mcp_nocterm_3_unknown",
        "mcp_github_run_command",
        "mcp_nocterm_3_exec_command_extra",
    ] {
        let call =
            ToolRecord::new("h1", title).raw_input(json!({"terminal_id":"t1", "command":"true"}));
        assert!(requested_call(&call).is_none(), "{title}");
        assert!(envelope(&call, "nocterm-3").is_none(), "{title}");
        assert!(header(&call).starts_with(title), "{title}");
    }
    let mut call = ToolRecord::new("h1", "mcp_nocterm_3_run_command")
        .raw_input(json!({"terminal_id":"t1", "command":"true"}));
    call.name = Some("mcp__nocterm-4__run_command".into());
    assert!(envelope(&call, "nocterm-3").is_none());
    assert!(envelope(&call, "nocterm-4").is_none());
}

#[test]
fn a_request_the_bridge_rejected_is_still_shown_but_never_matched() {
    // From a Codex chat: a build with a timeout past the bridge's limit.
    let arguments = json!({"terminal_id":"t1", "program":"/bin/sh",
        "args":["-c","cargo build --release"], "timeout_ms":1_800_000, "yield_ms":1000});
    for input in [
        json!({"server":"nocterm-11", "tool":"exec_command", "arguments":arguments}),
        json!({"terminal_id":"t1", "program":""}),
    ] {
        let call = ToolRecord::new("c1", "mcp.nocterm-11.exec_command").raw_input(input);
        assert!(requested_call(&call).unwrap().validate().is_err());
        assert!(header(&call).starts_with("Nocterm · Execute program"));
        assert!(
            envelope(&call, "nocterm-11").is_none(),
            "only requests the bridge would run are matched to its records"
        );
    }
}

#[test]
fn v1_metadata_and_unparseable_v2_requests_remain_readable() {
    let mut call = ToolRecord::new("old", "provider");
    call.meta = Some(
        [(
            META_KEY.into(),
            json!({"version":1,"tool":"list_terminals","arguments":{},"destination":null}),
        )]
        .into_iter()
        .collect::<serde_json::Map<_, _>>()
        .into(),
    );
    assert!(ToolDisplay::from_call(&call).unwrap().outcome.is_none());
    let display = ToolDisplay::requested("unknown_tool".into(), json!({"bad":true}));
    display.attach(&mut call);
    assert!(
        ToolDisplay::from_call(&call)
            .unwrap()
            .display_request()
            .is_none()
    );
}

#[test]
fn outcome_budget_counts_serialized_escaping_for_success_and_error() {
    let mut display = ToolDisplay::requested("list_terminals".into(), json!({}));
    display.finish(Ok(json!({"context":"ok"})));
    assert!(matches!(display.outcome, Some(ToolOutcome::Ok(_))));
    display.finish(Ok(json!("\n".repeat(140_000))));
    assert!(display.outcome.is_none());
    display.finish(Err("password=secret".into()));
    let Some(ToolOutcome::Err(error)) = &display.outcome else {
        panic!("error outcome");
    };
    assert!(!error.contains("secret"));
    display.finish(Err("\n".repeat(140_000).into()));
    assert!(display.outcome.is_none());
}

#[test]
fn outcome_budget_accepts_the_exact_boundary_and_rejects_one_more_byte() {
    let limit = 256 * 1024;
    for success in [false, true] {
        let empty = if success {
            ToolOutcome::Ok(json!(""))
        } else {
            ToolOutcome::Err(String::new())
        };
        let overhead = serde_json::to_vec(&empty).unwrap().len();
        let mut display = ToolDisplay::requested("list_terminals".into(), json!({}));
        for extra in [0, 1] {
            let text = "x".repeat(limit - overhead + extra);
            let result = if success {
                Ok(json!(text))
            } else {
                Err(text.into())
            };
            display.finish(result);
            assert_eq!(display.outcome.is_some(), extra == 0);
            if let Some(outcome) = &display.outcome {
                assert_eq!(serde_json::to_vec(outcome).unwrap().len(), limit);
            }
        }
    }
}

#[test]
fn raw_matching_preserves_rejected_unknown_tools_and_original_arguments() {
    for title in [
        "mcp.nocterm-3.typo",
        "mcp__nocterm-3__typo",
        "mcp_nocterm_3_typo",
    ] {
        let call = ToolRecord::new("bad", title).raw_input(json!({"wrong":true}));
        assert_eq!(
            raw_envelope(&call, "nocterm-3"),
            Some(("typo".into(), json!({"wrong":true})))
        );
        assert!(raw_envelope(&call, "nocterm-4").is_none());
        assert!(envelope(&call, "nocterm-3").is_none());
    }
}

#[test]
fn old_hermes_server_names_are_display_only() {
    for tool in ["exec_command", "list_terminals"] {
        let input = if tool == "exec_command" {
            json!({"terminal_id":"t1","program":"sh"})
        } else {
            json!({})
        };
        let call = ToolRecord::new("old", format!("mcp_nocterm_{tool}")).raw_input(input);
        assert!(requested_call(&call).is_some());
        assert!(header(&call).starts_with("Nocterm"));
        assert!(envelope(&call, "nocterm-3").is_none());
        assert!(raw_envelope(&call, "nocterm-3").is_none());
    }
    let mut call = ToolRecord::new("old", "mcp_nocterm_exec_command")
        .raw_input(json!({"terminal_id":"t1","program":"sh"}));
    call.name = Some("mcp.nocterm-3.exec_command".into());
    assert!(requested_call(&call).is_none());
    assert!(envelope(&call, "nocterm-3").is_none());
}

#[test]
fn borrowed_requests_match_the_exact_registration_and_original_json() {
    let arguments = json!({"fixture":["a",{"nested":17}]});
    let request = ("fixture".into(), arguments.clone());
    for title in [
        "mcp.nocterm-03.fixture",
        "mcp__nocterm-03__fixture",
        "mcp_nocterm_03_fixture",
    ] {
        for input in [
            arguments.clone(),
            json!({"server":"nocterm-03","tool":"fixture","arguments":arguments}),
        ] {
            let call = ToolRecord::new("row", title).raw_input(input);
            let borrowed = RawEnvelope::from_call(&call).unwrap();
            assert!(borrowed.matches("nocterm-03", &request));
            assert!(!borrowed.matches("nocterm-3", &request));
            assert!(!borrowed.matches("nocterm-03", &("other".into(), arguments.clone())));
            assert_eq!(raw_envelope(&call, "nocterm-03"), Some(request.clone()));
        }
    }
    let call = ToolRecord::new("row", "activity")
        .raw_input(json!({"server":"nocterm-03","tool":"fixture","arguments":null}));
    let borrowed = RawEnvelope::from_call(&call).unwrap();
    assert!(borrowed.matches("nocterm-03", &("fixture".into(), json!(null))));
    assert!(!borrowed.matches("nocterm-03", &("fixture".into(), json!({}))));
}

#[test]
fn borrowed_requests_distinguish_empty_arguments_from_conflicting_envelopes() {
    let request = ("fixture".into(), json!({}));
    for input in [None, Some(json!(null)), Some(json!({}))] {
        let call = ToolRecord::new("row", "mcp.nocterm-3.fixture").raw_input(input);
        assert!(
            RawEnvelope::from_call(&call)
                .unwrap()
                .matches("nocterm-3", &request)
        );
    }
    for input in [
        json!({"server":"nocterm-4","tool":"fixture","arguments":{}}),
        json!({"server":"nocterm-3","tool":"other","arguments":{}}),
        json!({"server":"nocterm-3","tool":"fixture"}),
        json!({"server":"nocterm","tool":"fixture","arguments":{}}),
    ] {
        let call = ToolRecord::new("row", "mcp.nocterm-3.fixture").raw_input(input);
        assert!(RawEnvelope::from_call(&call).is_none());
        assert!(raw_envelope(&call, "nocterm-3").is_none());
    }
}

#[test]
#[ignore = "manual collapsed tool header projection workload"]
fn measure_tool_header_projection() {
    use std::{hint::black_box, io::Write as _, time::Instant};
    let bytes = std::env::var("NOCTERM_PROFILE_HEADER_BYTES")
        .unwrap_or_else(|_| "65536".into())
        .parse::<usize>()
        .unwrap();
    let mode = std::env::var("NOCTERM_PROFILE_HEADER_MODE").unwrap_or_else(|_| "saved".into());
    let input = json!({"terminal_id":"t1","command":"x".repeat(bytes)});
    let title = if mode == "legacy" {
        "mcp_nocterm_run_command"
    } else {
        "mcp.nocterm-3.run_command"
    };
    let mut call = ToolRecord::new("fixture", title)
        .status(ToolStatus::Succeeded)
        .raw_input(input.clone());
    let expected = if mode == "saved" {
        let mut display = ToolDisplay::requested("run_command".into(), input);
        display.destination = Some("Fixture terminal".into());
        display.finish(Ok(json!({"output":"x".repeat(bytes)})));
        display.attach(&mut call);
        "Fixture terminal · Run command · Completed"
    } else {
        "Nocterm · Run command · Completed"
    };
    let repeats = 10_000;
    let start = Instant::now();
    for _ in 0..repeats {
        assert_eq!(black_box(header(black_box(&call))), expected);
    }
    let elapsed = start.elapsed();
    writeln!(
        std::io::stdout().lock(),
        "mode={mode} bytes={bytes} repeats={repeats} elapsed_ns={}",
        elapsed.as_nanos()
    )
    .unwrap();
}

fn assert_projections_match_owned_metadata(value: Value) {
    let mut call = ToolRecord::new("row", "Provider row");
    call.meta = Some(
        [(META_KEY.into(), value.clone())]
            .into_iter()
            .collect::<serde_json::Map<_, _>>()
            .into(),
    );
    let owned = ToolDisplay::from_call(&call);
    assert_eq!(
        ToolDisplay::has_valid_metadata(&call),
        owned.is_some(),
        "{value}"
    );
    let projected = ToolDisplay::view(&call);
    assert_eq!(
        projected
            .as_ref()
            .map(|display| serde_json::to_value(display).unwrap()),
        owned
            .as_ref()
            .map(|display| serde_json::to_value(display).unwrap()),
        "{value}"
    );
    assert_eq!(
        projected
            .and_then(|display| display.display_request())
            .as_ref()
            .map(request),
        owned
            .as_ref()
            .and_then(ToolDisplay::display_request)
            .as_ref()
            .map(request),
        "{value}"
    );
    let expected = owned
        .map(|display| display.title())
        .unwrap_or_else(|| call.title.clone());
    assert_eq!(header(&call), format!("{expected} · Pending"), "{value}");
}

#[test]
fn projections_preserve_owned_metadata_validation() {
    for version in [0, 1, 2, 3] {
        for arguments in [
            json!({}),
            json!({"unexpected":true}),
            json!("text"),
            json!(null),
        ] {
            for outcome in [
                json!(null),
                json!("Pending"),
                json!({"Ok":{"nested":[1,2]}}),
                json!({"Err":"error"}),
                json!({"Err":17}),
                json!({"foreign":1}),
            ] {
                let value = json!({"version":version,"tool":"list_terminals","arguments":arguments,"destination":"Fixture","outcome":outcome});
                assert_projections_match_owned_metadata(value);
            }
        }
    }
}

#[test]
fn projections_reject_or_accept_the_same_unusual_wire_shapes() {
    let valid = json!({"version":2,"tool":"unknown","arguments":{},"destination":null});
    for field in ["version", "tool", "arguments", "destination"] {
        let mut value = valid.clone();
        value.as_object_mut().unwrap().remove(field);
        assert_projections_match_owned_metadata(value);
    }
    for (key, field) in [
        ("extra", json!(true)),
        ("version", json!("2")),
        ("tool", json!(17)),
        ("destination", json!(["bad"])),
        ("redacted", json!(1)),
        ("outcome", json!({"Ok":1,"Err":"bad"})),
        (
            "arguments",
            json!({"$serde_json::private::RawValue":"invalid"}),
        ),
        (
            "arguments",
            json!([{"$serde_json::private::Number":"invalid"}]),
        ),
        (
            "outcome",
            json!({"Ok":{"$serde_json::private::RawValue":17}}),
        ),
    ] {
        let mut value = valid.clone();
        value[key] = field;
        assert_projections_match_owned_metadata(value);
    }
    for value in [
        json!([2, "list_terminals", {}, null, false, "Pending"]),
        json!([2, "list_terminals", {}, null]),
        json!([2,"list_terminals",{},null,false,{"Ok":{"data":"x"}}]),
        json!([1, "list_terminals", {}, null, false, null]),
        json!([]),
        json!(null),
    ] {
        assert_projections_match_owned_metadata(value);
    }
}
