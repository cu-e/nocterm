//! Historical provider wrappers are presentation hints, independent of execution validation.
use super::Output;
use serde_json::Value;
use std::fmt::Write as _;
mod payload;
mod unwrap;
pub(super) use unwrap::truncated_preview;

pub(super) fn equivalent(tool: Option<&str>, content: &Value, raw: &Value) -> bool {
    content == raw
        || (tool.is_some()
            && unwrap::normalized(tool, content, 0)
                .is_some_and(|content| Some(content) == unwrap::normalized(tool, raw, 0)))
}

pub(super) fn known(tool: &str, value: &Value) -> Option<Output> {
    known_with_duplicate(tool, value, None).0
}

/// Reuse the content's normalized parts for the duplicate check, rather than
/// parsing the same provider envelope again after producing its output.
pub(super) fn known_with_duplicate(
    tool: &str,
    value: &Value,
    raw: Option<&Value>,
) -> (Option<Output>, bool) {
    if let Some(output) = payload::known(tool, value) {
        return (
            Some(output),
            raw.is_some_and(|raw| equivalent(Some(tool), value, raw)),
        );
    }
    let exact = raw.is_some_and(|raw| value == raw);
    let Some(parts) = unwrap::normalized(Some(tool), value, 0) else {
        return (
            Some(Output::plain(
                "Tool output",
                "Tool result exceeds display limits".into(),
            )),
            exact,
        );
    };
    let duplicate = exact
        || raw.is_some_and(|raw| unwrap::normalized(Some(tool), raw, 0).as_ref() == Some(&parts));
    let mut output = Output {
        sections: Vec::new(),
        parameters: Vec::new(),
    };
    for part in parts {
        output.append(match part {
            unwrap::Part::Payload(value) => bridge(tool, &value),
            unwrap::Part::Error(error) => Output::plain("Error", error),
        });
    }
    ((!output.sections.is_empty()).then_some(output), duplicate)
}

pub(super) fn bridge(tool: &str, value: &Value) -> Output {
    payload::known(tool, value).unwrap_or_else(|| Output::plain("Tool output", readable(value)))
}

/// Key/value text also handles future payloads without exposing provider JSON.
pub(in crate::panel::entries) fn readable(value: &Value) -> String {
    let mut text = String::new();
    readable_into(value, 0, &mut text);
    text
}

fn readable_into(value: &Value, depth: usize, text: &mut String) {
    if depth >= 16 {
        text.push('…');
        return;
    }
    match value {
        Value::String(value) => text.push_str(value),
        Value::Object(values) => {
            for (index, (key, value)) in values.iter().enumerate() {
                if index != 0 {
                    text.push('\n');
                }
                text.push_str(key);
                text.push_str(": ");
                readable_into(value, depth + 1, text);
            }
        }
        Value::Array(values) => {
            for (index, value) in values.iter().enumerate() {
                if index != 0 {
                    text.push_str("\n\n");
                }
                readable_into(value, depth + 1, text);
            }
        }
        Value::Null => text.push_str("None"),
        Value::Bool(value) => text.push_str(if *value { "true" } else { "false" }),
        Value::Number(value) => {
            // Writing to String cannot fail.
            let _ = write!(text, "{value}");
        }
    }
}
