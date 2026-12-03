use super::*;
use nocterm_session::{ExecError, ExecExit, command_jobs::CommandState};
use serde_json::json;

#[test]
fn command_wire_preserves_lossy_output_exit_counts_and_explicit_redaction_policy() {
    let snapshot = CommandSnapshot {
        state: CommandState::Exited,
        stdout: b"password=secret\xff".to_vec(),
        total_bytes: 100,
        exit: Some(ExecExit {
            status: Some(7),
            stderr: "token=hidden".into(),
        }),
        error: Some(ExecError::Failed("password=private".into())),
    };
    let literal = json!(CommandReport::new("c1", &snapshot, false));
    assert_eq!(
        literal,
        json!({
            "command_id": "c1", "state": "exited", "stdout": "password=secret�",
            "stderr": "token=hidden", "exit_status": 7, "total_bytes": 100,
            "truncated": true, "error": "could not start the program: password=[REDACTED]",
        })
    );
    let redacted = json!(CommandReport::new("c1", &snapshot, true));
    assert_eq!(redacted["stdout"], "password=[REDACTED]");
    assert_eq!(redacted["stderr"], "token=[REDACTED]");
    assert_eq!(redacted["total_bytes"], 100);
    assert_eq!(redacted["truncated"], true);
}

#[test]
fn terminal_wire_keeps_cursor_rules_and_observation_never_invents_an_exit() {
    let snapshot = || TerminalReport::new("界".into(), 5, 7, true, false);
    let expected = json!({
        "text": "界", "first_line": 5, "next_line": 7,
        "cursor_semantics": "inclusive snapshot; replace overlapping lines",
        "truncated": true, "alt_screen": false,
    });
    assert_eq!(json!(snapshot()), expected);
    for reason in ["prompt_returned", "output_idle", "timeout"] {
        let mut observation = expected.clone();
        observation["completion"] = json!(reason);
        observation["completed"] = json!(reason == "prompt_returned");
        observation["exit_status"] = json!(null);
        assert_eq!(json!(snapshot().observed(reason.into())), observation);
        observation["future_field"] = json!("kept by display fallback");
        let decoded: ObservationReport = serde_json::from_value(observation).unwrap();
        assert_eq!(decoded.terminal.next_line, 7);
        assert_eq!(decoded.completed, reason == "prompt_returned");
        assert!(decoded.exit_status.is_none());
    }
}

#[test]
fn unfinished_commands_report_unknown_exit_and_do_not_mark_exact_output_truncated() {
    assert_eq!(
        json!(CommandReport::new("c2", &CommandSnapshot::default(), false)),
        json!({
            "command_id": "c2", "state": "starting", "stdout": "", "stderr": "",
            "exit_status": null, "total_bytes": 0, "truncated": false, "error": null,
        })
    );
}

#[test]
fn borrowed_report_shapes_match_owned_wire_decoding() {
    use serde_json::Value;

    fn command(value: &Value) {
        let old = serde_json::from_value::<CommandReport>(value.clone()).ok();
        let projected = CommandReport::<&str>::decode(value).ok();
        let owned = CommandReport::<String>::decode(value).ok();
        assert_eq!(
            old.as_ref().map(|value| json!(value)),
            projected.map(|value| json!(value))
        );
        assert_eq!(
            old.map(|value| json!(value)),
            owned.map(|value| json!(value))
        );
    }

    fn terminal(value: &Value) {
        let old = serde_json::from_value::<TerminalReport>(value.clone()).ok();
        let projected = TerminalReport::<&str>::decode(value).ok();
        let owned = TerminalReport::<String>::decode(value).ok();
        assert_eq!(
            old.as_ref().map(|value| json!(value)),
            projected.map(|value| json!(value))
        );
        assert_eq!(
            old.map(|value| json!(value)),
            owned.map(|value| json!(value))
        );
    }

    fn observation(value: &Value) {
        let old = serde_json::from_value::<ObservationReport>(value.clone()).ok();
        let projected = ObservationReport::<&str>::decode(value).ok();
        let owned = ObservationReport::<String>::decode(value).ok();
        assert_eq!(
            old.as_ref().map(|value| json!(value)),
            projected.map(|value| json!(value))
        );
        assert_eq!(
            old.map(|value| json!(value)),
            owned.map(|value| json!(value))
        );
    }

    let command_value = json!({
        "command_id":"c1","state":"exited","stdout":"界\n","stderr":"",
        "exit_status":4294967295u32,"total_bytes":7,"truncated":false,"error":null
    });
    let terminal_value = json!(TerminalReport::new("界\n".into(), 0, 1, false, false));
    let observation_value = json!(
        TerminalReport::new("界\n".into(), 0, 1, false, false).observed("output_idle".into())
    );
    for (valid, check) in [
        (command_value, command as fn(&Value)),
        (terminal_value, terminal),
        (observation_value, observation),
    ] {
        check(&valid);
        check(&json!(null));
        check(&json!([]));
        for key in valid.as_object().unwrap().keys() {
            let mut missing = valid.clone();
            missing.as_object_mut().unwrap().remove(key);
            check(&missing);
            for replacement in [
                json!(null),
                json!(true),
                json!(17),
                json!(-1),
                json!(1.5),
                json!(""),
                json!([]),
                json!({}),
            ] {
                let mut malformed = valid.clone();
                malformed[key] = replacement;
                check(&malformed);
            }
        }
        let mut future = valid.clone();
        future["future"] = json!({"$serde_json::private::RawValue":"invalid"});
        check(&future);
    }
}
