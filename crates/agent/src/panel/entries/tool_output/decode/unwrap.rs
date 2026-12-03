//! Bounded provider envelope removal; the entire Hermes fence must be complete.
use serde_json::Value;
use std::borrow::Cow;

const MAX_DECODE_BYTES: usize = 512 * 1024;
const MAX_WRAPPER_DEPTH: usize = 8;

#[derive(PartialEq)]
pub(super) enum Part<'a> {
    Payload(Cow<'a, Value>),
    Error(String),
}

pub(super) fn normalized<'a>(
    tool: Option<&str>,
    value: &'a Value,
    depth: usize,
) -> Option<Vec<Part<'a>>> {
    if nocterm_ai::history::json_size(value).ok()? > MAX_DECODE_BYTES {
        return None;
    }
    let mut parts = Vec::new();
    descend(tool, Cow::Borrowed(value), depth, false, &mut parts)?;
    Some(parts)
}

fn descend<'a>(
    tool: Option<&str>,
    value: Cow<'a, Value>,
    depth: usize,
    error: bool,
    parts: &mut Vec<Part<'a>>,
) -> Option<()> {
    if depth >= MAX_WRAPPER_DEPTH {
        return None;
    }
    if let Some(text) = value.as_str() {
        if let Some(result) = fenced(text) {
            return descend(
                tool,
                Cow::Owned(Value::String(result.into())),
                depth + 1,
                error,
                parts,
            );
        }
        if text.len() <= MAX_DECODE_BYTES
            && let Ok(next) = serde_json::from_str::<Value>(text)
        {
            return descend(tool, Cow::Owned(next), depth + 1, error, parts);
        }
    }
    if value.is_array() {
        return descend_array(tool, value, depth + 1, error, parts);
    }
    if let Some(object) = value.as_object()
        && !tool.is_some_and(|tool| super::payload::recognizes(tool, value.as_ref()))
    {
        let error = error
            || object
                .get("isError")
                .and_then(Value::as_bool)
                .unwrap_or(false);
        if let Some(message) = provider_error(value.as_ref()) {
            parts.push(Part::Error(message));
            return Some(());
        }
        if object.contains_key("result") {
            return descend(tool, child(value, "result")?, depth + 1, error, parts);
        }
        if let Some(content) = object.get("content").and_then(Value::as_array) {
            if content.is_empty() && error {
                parts.push(Part::Error("Tool request failed".into()));
            }
            return descend_array(tool, child(value, "content")?, depth + 1, error, parts);
        }
        if object.get("type").and_then(Value::as_str) == Some("text")
            && object.get("text").is_some_and(Value::is_string)
        {
            return descend(tool, child(value, "text")?, depth + 1, error, parts);
        }
        if object.get("isError").and_then(Value::as_bool) == Some(true) {
            parts.push(Part::Error("Tool request failed".into()));
            return Some(());
        }
    }
    parts.push(if error {
        Part::Error(super::readable(value.as_ref()))
    } else {
        Part::Payload(value)
    });
    Some(())
}

/// Preserve ownership while traversing a wrapper: retained children are
/// borrowed and children of newly parsed objects are moved out.
fn child<'a>(value: Cow<'a, Value>, key: &str) -> Option<Cow<'a, Value>> {
    match value {
        Cow::Borrowed(value) => value.get(key).map(Cow::Borrowed),
        Cow::Owned(mut value) => value.as_object_mut()?.remove(key).map(Cow::Owned),
    }
}

fn descend_array<'a>(
    tool: Option<&str>,
    value: Cow<'a, Value>,
    depth: usize,
    error: bool,
    parts: &mut Vec<Part<'a>>,
) -> Option<()> {
    match value {
        Cow::Borrowed(value) => {
            for value in value.as_array()? {
                descend(tool, Cow::Borrowed(value), depth, error, parts)?;
            }
        }
        Cow::Owned(Value::Array(values)) => {
            for value in values {
                descend(tool, Cow::Owned(value), depth, error, parts)?;
            }
        }
        _ => return None,
    }
    Some(())
}

fn provider_error(value: &Value) -> Option<String> {
    let error = value
        .get("error")?
        .as_str()
        .or_else(|| value.get("error")?.get("message")?.as_str())?;
    Some(error.into())
}

/// Only a whole-string fence with one guidance line is a provider wrapper.
fn fenced(text: &str) -> Option<&str> {
    let (source, rest) = text
        .strip_prefix("<untrusted_tool_result source=\"")?
        .split_once("\">\n")?;
    let (guidance, result) = rest.split_once("\n\n")?;
    if source.contains(['"', '\n']) || guidance.contains('\n') {
        return None;
    }
    result.strip_suffix("\n</untrusted_tool_result>")
}

/// Hermes previews truncate before the closing fence. Only a matching complete
/// raw result proves that this exact provider preview can be replaced.
pub(in crate::panel::entries::tool_output) fn truncated_preview(
    content: &Value,
    raw: &Value,
) -> bool {
    let Some(preview) = content.as_str() else {
        return false;
    };
    let Some((prefix, total)) = preview.rsplit_once("\n... (") else {
        return false;
    };
    let Some(total) = total.strip_suffix(" chars total, truncated)") else {
        return false;
    };
    if !prefix.starts_with("<untrusted_tool_result source=\"") || fenced(prefix).is_some() {
        return false;
    }
    let Ok(total) = total.parse::<usize>() else {
        return false;
    };
    if !preview.ends_with(&format!("\n... ({total} chars total, truncated)")) {
        return false;
    }
    matches_fence(prefix, total, raw, 0)
}

fn matches_fence(prefix: &str, total: usize, value: &Value, depth: usize) -> bool {
    if depth >= MAX_WRAPPER_DEPTH {
        return false;
    }
    if let Some(text) = value.as_str() {
        if fenced(text).is_some() {
            return prefix.len() < text.len()
                && text.starts_with(prefix)
                && text.chars().count() == total;
        }
        return text.len() <= MAX_DECODE_BYTES
            && serde_json::from_str::<Value>(text)
                .ok()
                .is_some_and(|value| matches_fence(prefix, total, &value, depth + 1));
    }
    if value.get("error").is_some_and(|error| !error.is_null()) {
        return false;
    }
    if let Some(result) = value.get("result") {
        return matches_fence(prefix, total, result, depth + 1);
    }
    if let Some([block]) = value
        .get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        return matches_fence(prefix, total, block, depth + 1);
    }
    if value.get("type").and_then(Value::as_str) == Some("text")
        && let Some(text) = value.get("text")
    {
        return matches_fence(prefix, total, text, depth + 1);
    }
    false
}
