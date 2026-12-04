use super::*;
use crate::model::tools::ToolRecord;
use crate::{
    mcp::*,
    tool_display::{self, ToolDisplay, ToolOutcome},
};
use std::collections::BTreeSet;

fn fixtures() -> Vec<Value> {
    serde_json::from_str(include_str!("../fixtures/calls.json")).unwrap()
}

/// Every tool offered, as while a terminal with file tools is attached.
const ALL: ToolOffer = ToolOffer { files: true };

fn session() -> McpSession {
    let mut session = McpSession::default();
    session.handle(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
        ToolOffer::default(),
    );
    session
}

fn invoke(session: &mut McpSession, name: &str, arguments: &Value, id: Value) -> McpStep {
    invoke_under(session, name, arguments, id, ALL)
}

fn invoke_under(
    session: &mut McpSession,
    name: &str,
    arguments: &Value,
    id: Value,
    offer: ToolOffer,
) -> McpStep {
    session.handle(
        &json!({"jsonrpc":"2.0","id":id,"method":"tools/call", "params":{
            "name":name,"arguments":arguments
        }})
        .to_string(),
        offer,
    )
}

fn correct_variant(name: &str, call: &TerminalCall) -> bool {
    matches!(
        (name, call),
        ("list_terminals", TerminalCall::ListTerminals)
            | ("open_terminal", TerminalCall::OpenTerminal(_))
            | ("read_terminal", TerminalCall::ReadTerminal(_))
            | ("send_input", TerminalCall::SendInput(_))
            | ("run_command", TerminalCall::RunCommand(_))
            | ("exec_command", TerminalCall::ExecCommand(_))
            | ("read_command", TerminalCall::ReadCommand(_))
            | ("cancel_command", TerminalCall::CancelCommand(_))
            | ("transfer_files", TerminalCall::TransferFiles(_))
            | ("read_transfer", TerminalCall::ReadTransfer(_))
            | ("cancel_transfer", TerminalCall::CancelTransfer(_))
            | ("list_files", TerminalCall::ListFiles(_))
            | ("read_file", TerminalCall::ReadFile(_))
            | ("write_file", TerminalCall::WriteFile(_))
            | ("edit_file", TerminalCall::EditFile(_))
            | ("make_directory", TerminalCall::MakeDirectory(_))
            | ("delete_path", TerminalCall::DeletePath(_))
            | ("move_path", TerminalCall::MovePath(_))
    )
}

#[test]
fn tools_list_preserves_original_order_descriptions_and_schemas() {
    let expected: Value =
        serde_json::from_str(include_str!("../fixtures/tools-list.json")).unwrap();
    let McpStep::Reply(actual) = session().handle(
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        ToolOffer::default(),
    ) else {
        panic!("expected tools/list reply");
    };
    assert_eq!(
        actual, expected,
        "without file terminals the list is as before"
    );
}

#[test]
fn only_observation_tools_are_advertised_as_read_only() {
    let McpStep::Reply(reply) =
        session().handle(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, ALL)
    else {
        panic!("expected tools/list reply");
    };
    for tool in reply["result"]["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        let observation = matches!(
            name,
            "list_terminals"
                | "read_terminal"
                | "read_command"
                | "read_transfer"
                | "list_files"
                | "read_file"
        );
        assert_eq!(
            tool["annotations"]["readOnlyHint"],
            json!(observation),
            "{name}"
        );
    }
}

#[test]
fn file_tools_are_listed_and_admitted_only_while_offered() {
    let listed = |offer| {
        let McpStep::Reply(reply) =
            session().handle(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, offer)
        else {
            panic!("expected tools/list reply");
        };
        reply["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let without = listed(ToolOffer::default());
    let with = listed(ToolOffer::new(true));
    assert!(!without.iter().any(|name| name == "read_file"));
    assert_eq!(&with[..without.len()], without.as_slice());
    assert_eq!(
        &with[without.len()..],
        [
            "list_files",
            "read_file",
            "write_file",
            "edit_file",
            "make_directory",
            "delete_path",
            "move_path"
        ]
    );
    let arguments = json!({"terminal_id":"t3","path":"/server.properties"});
    let McpStep::Rejected { error, .. } = invoke_under(
        &mut session(),
        "read_file",
        &arguments,
        json!(5),
        ToolOffer::default(),
    ) else {
        panic!("a tool that is not offered is refused");
    };
    assert!(error.contains("file_tools"), "{error}");
    assert!(matches!(
        invoke_under(&mut session(), "read_file", &arguments, json!(6), ALL),
        McpStep::Call {
            call: TerminalCall::ReadFile(_),
            ..
        }
    ));
    let McpStep::Reply(initialized) = McpSession::default().handle(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
        ToolOffer::default(),
    ) else {
        panic!("expected initialize reply");
    };
    assert_eq!(
        initialized["result"]["capabilities"]["tools"]["listChanged"],
        json!(true),
        "the agent is told the list may change"
    );
}

#[test]
fn every_variant_round_trips_through_a_unique_catalogue_entry() {
    let fixtures = fixtures();
    let names: BTreeSet<_> = TOOLS.iter().map(|spec| spec.name).collect();
    assert_eq!(TOOLS.len(), 18);
    assert_eq!(TOOLS.len(), names.len());
    assert_eq!(fixtures.len(), names.len());
    assert_eq!(
        fixtures
            .iter()
            .map(|v| v["name"].as_str().unwrap())
            .collect::<BTreeSet<_>>(),
        names
    );
    for fixture in fixtures {
        let name = fixture["name"].as_str().unwrap();
        let spec = get(name).unwrap();
        let call = (spec.parse)(fixture["arguments"].clone()).unwrap();
        assert!(correct_variant(name, &call));
        assert_eq!(call.name(), name);
        assert_eq!(spec.label, fixture["label"]);
        assert_eq!(tool_display::operation(name), spec.label);
        assert!(call.validate().is_ok());
        assert_eq!(
            tool_display::request(&call),
            (spec.name, fixture["normalized"].clone())
        );
        let restored = (spec.parse)(tool_display::request(&call).1).unwrap();
        assert!(correct_variant(name, &restored));
        assert_eq!(tool_display::request(&restored).1, fixture["normalized"]);
    }
    assert!(get("unknown").is_none());
    assert_eq!(tool_display::operation("unknown"), "Tool");
}

#[test]
fn mcp_preserves_original_arguments_ids_and_optional_defaults_for_all_tools() {
    let mut session = session();
    for fixture in fixtures() {
        let name = fixture["name"].as_str().unwrap();
        for expected_id in [json!(41), json!("request"), Value::Null] {
            let McpStep::Call {
                id,
                call,
                arguments,
            } = invoke(
                &mut session,
                name,
                &fixture["arguments"],
                expected_id.clone(),
            )
            else {
                panic!("expected call for {name}");
            };
            assert_eq!(id, expected_id);
            assert_eq!(arguments, fixture["arguments"]);
            assert!(correct_variant(name, &call));
            assert_eq!(tool_display::request(&call).1, fixture["normalized"]);
        }
    }
    assert!(
        matches!(session.handle(r#"{"jsonrpc":"2.0","id":42,"method":"tools/call","params":{"name":"list_terminals"}}"#, ToolOffer::default()),
        McpStep::Call { call: TerminalCall::ListTerminals, arguments, .. } if arguments == json!({}))
    );
}

#[test]
fn catalogue_and_mcp_reject_unknown_tools_bad_shapes_and_extra_fields() {
    let mut session = session();
    for (name, arguments) in [
        ("unknown", json!({})),
        ("list_terminals", json!({"future":true})),
        ("list_terminals", Value::Null),
        ("list_terminals", json!([])),
        ("read_terminal", json!({"terminal_id":"t1","future":true})),
        ("read_terminal", json!({"terminal_id":4})),
        (
            "send_input",
            json!({"terminal_id":"t1","text":"ls","press_enter":"yes"}),
        ),
        (
            "exec_command",
            json!({"terminal_id":"t1","program":"pwd","args":[1]}),
        ),
        ("open_terminal", json!({"server_id":null})),
        ("read_command", json!({"terminal_id":"t1"})),
        (
            "transfer_files",
            json!({"source_terminal_id":"t1","sources":"/a","destination_terminal_id":"t2","destination":"/b"}),
        ),
        (
            "transfer_files",
            json!({"source_terminal_id":"t1","sources":["/a"],"destination_terminal_id":"t2","destination":"/b","extra":true}),
        ),
        ("read_transfer", json!({"transfer_id":7})),
        ("cancel_transfer", json!({})),
    ] {
        assert!(
            get(name)
                .and_then(|spec| (spec.parse)(arguments.clone()))
                .is_none()
        );
        assert!(tool_display::parse(name, arguments.clone()).is_none());
        let McpStep::Rejected {
            id,
            tool,
            arguments: raw,
            error,
        } = invoke(&mut session, name, &arguments, json!("bad"))
        else {
            panic!("expected rejection");
        };
        assert_eq!(id, json!("bad"));
        assert_eq!(tool, name);
        assert_eq!(raw, arguments);
        assert_eq!(error, "Unknown tool or invalid arguments");
    }
}

#[test]
fn shape_parsing_remains_separate_from_execution_validation_and_identity_matching() {
    let arguments = json!({"terminal_id":"t1","lines":2001});
    let parsed = (get("read_terminal").unwrap().parse)(arguments.clone()).unwrap();
    assert!(parsed.validate().is_err());
    assert!(tool_display::parse("read_terminal", arguments.clone()).is_none());
    let row = ToolRecord::new("row", "mcp.nocterm-7.read_terminal").raw_input(arguments.clone());
    assert!(tool_display::requested_call(&row).is_some());
    assert!(tool_display::envelope(&row, "nocterm-7").is_none());
    let McpStep::Rejected {
        id,
        tool,
        arguments: raw,
        error,
    } = invoke(&mut session(), "read_terminal", &arguments, json!(43))
    else {
        panic!("expected validation rejection");
    };
    assert_eq!(id, json!(43));
    assert_eq!(tool, "read_terminal");
    assert_eq!(raw, arguments);
    assert_eq!(error, "Read limit must be 1–2000 lines");
}

#[test]
fn both_metadata_versions_use_the_same_shape_parser_without_losing_outcomes() {
    for fixture in fixtures() {
        for version in [1, 2] {
            let mut display = ToolDisplay::requested(
                fixture["name"].as_str().unwrap().into(),
                fixture["arguments"].clone(),
            );
            display.version = version;
            display.outcome = (version == 2).then(|| ToolOutcome::Ok(json!({"text":"ok"})));
            let mut row = ToolRecord::new("row", "unrecognized provider");
            display.attach(&mut row);
            let restored = ToolDisplay::from_call(&row).unwrap();
            assert_eq!(restored.version, version);
            assert!(correct_variant(
                &display.tool,
                &restored.display_request().unwrap()
            ));
            assert_eq!(
                serde_json::to_value(restored.outcome).unwrap(),
                serde_json::to_value(display.outcome).unwrap()
            );
        }
    }
}

#[test]
fn canonical_tool_arguments_round_trip_through_every_existing_catalog_schema() {
    let fixtures: Value = serde_json::from_str(include_str!("../fixtures/calls.json")).unwrap();
    for fixture in fixtures.as_array().unwrap() {
        let name = fixture["name"].as_str().unwrap();
        let spec = get(name).unwrap();
        let call = (spec.parse)(fixture["arguments"].clone()).unwrap();
        let arguments = call.arguments().unwrap();
        let restored = (spec.parse)(arguments.clone()).unwrap();
        assert_eq!(restored.arguments().unwrap(), arguments);
        assert_eq!(restored.name(), name);
    }
}
