//! Client-owned presentation of requested Nocterm operations. This is saved with
//! the transcript so a later profile rename or reconnect cannot rewrite history.
use std::borrow::{Borrow, Cow};

use serde::{Deserialize, Serialize, de::IgnoredAny};
use serde_json::{Value, json};

use crate::{
    TerminalCall, ToolFailure,
    model::{
        session::SessionUpdate,
        tools::{ToolRecord, ToolStatus},
    },
};

pub const META_KEY: &str = "nocterm/tool-display";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ToolOutcome<Text = String, Payload = Value> {
    Pending,
    Ok(Payload),
    Err(Text),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolDisplay<Text = String, Payload = Value> {
    pub version: u8,
    pub tool: Text,
    pub arguments: Payload,
    pub destination: Option<Text>,
    #[serde(default)]
    pub redacted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<ToolOutcome<Text, Payload>>,
}

/// Read-only projection of saved metadata; ordinary V2 payloads stay in the record.
pub type ToolDisplayView<'a> = ToolDisplay<Cow<'a, str>, Cow<'a, Value>>;

impl ToolDisplay {
    pub fn new(call: &TerminalCall, destination: Option<String>) -> Self {
        let (tool, arguments) = request(call);
        Self {
            version: 2,
            tool: tool.into(),
            arguments,
            destination,
            redacted: false,
            outcome: Some(ToolOutcome::Pending),
        }
    }

    pub fn requested(tool: String, arguments: Value) -> Self {
        Self {
            version: 2,
            tool,
            arguments,
            destination: None,
            redacted: false,
            outcome: Some(ToolOutcome::Pending),
        }
    }

    pub fn finish(&mut self, result: Result<Value, ToolFailure>) {
        let outcome = match result {
            Ok(value) => ToolOutcome::Ok(value),
            Err(error) => ToolOutcome::Err(crate::redact::redact(error.message())),
        };
        self.outcome = crate::history::json_size(&outcome)
            .ok()
            .filter(|bytes| *bytes <= 256 * 1024)
            .map(|_| outcome);
    }

    pub fn from_call(call: &ToolRecord) -> Option<Self> {
        let value = call.meta.as_ref()?.get(META_KEY)?.clone();
        let display: Self = serde_json::from_value(value).ok()?;
        (display.version == 2 || (display.version == 1 && display.display_request().is_some()))
            .then_some(display)
    }

    /// Borrow saved presentation data without copying the opposite payload.
    /// Legacy and unusual JSON representations retain the owned decoding semantics.
    pub fn view(call: &ToolRecord) -> Option<ToolDisplayView<'_>> {
        let value = call.meta.as_ref()?.get(META_KEY)?;
        borrowed_view(value).or_else(|| Self::from_call(call).map(owned_view))
    }

    /// Whether the saved annotation is valid without projecting its payload.
    pub fn has_valid_metadata(call: &ToolRecord) -> bool {
        header_fields(call).is_some()
    }

    pub fn redact(&mut self) {
        let original = self.arguments.clone();
        redact_values(&mut self.arguments);
        match &mut self.outcome {
            Some(ToolOutcome::Ok(value)) => redact_values(value),
            Some(ToolOutcome::Err(error)) => *error = crate::redact::redact(error),
            _ => {}
        }
        self.redacted |= self.arguments != original;
    }

    pub fn attach(&self, call: &mut ToolRecord) {
        if let Ok(value) = serde_json::to_value(self) {
            call.meta
                .get_or_insert_with(Default::default)
                .insert(META_KEY.into(), value);
        }
    }

    pub fn title(&self) -> String {
        format!(
            "{} · {}",
            self.destination.as_deref().unwrap_or("Nocterm"),
            operation(&self.tool)
        )
    }
}

impl<Text: AsRef<str>, Payload: Borrow<Value>> ToolDisplay<Text, Payload> {
    /// Display data has already been validated before execution. Redaction can
    /// expand its text beyond execution limits, so only deserialize its shape.
    /// Never pass this request back to an executor.
    pub fn display_request(&self) -> Option<TerminalCall> {
        deserialize(self.tool.as_ref(), self.arguments.borrow().clone())
    }
}

fn borrowed_view(value: &Value) -> Option<ToolDisplayView<'_>> {
    let shape = ToolDisplay::<&str, IgnoredAny>::deserialize(value).ok()?;
    if shape.version != 2 || !value.is_object() || contains_serde_marker(value) {
        return None;
    }
    let outcome = match shape.outcome {
        Some(ToolOutcome::Pending) => Some(ToolOutcome::Pending),
        Some(ToolOutcome::Ok(_)) => Some(ToolOutcome::Ok(Cow::Borrowed(
            value.get("outcome")?.get("Ok")?,
        ))),
        Some(ToolOutcome::Err(error)) => Some(ToolOutcome::Err(Cow::Borrowed(error))),
        None => None,
    };
    Some(ToolDisplay {
        version: shape.version,
        tool: Cow::Borrowed(shape.tool),
        arguments: Cow::Borrowed(value.get("arguments")?),
        destination: shape.destination.map(Cow::Borrowed),
        redacted: shape.redacted,
        outcome,
    })
}

fn owned_view<'a>(display: ToolDisplay) -> ToolDisplayView<'a> {
    ToolDisplay {
        version: display.version,
        tool: Cow::Owned(display.tool),
        arguments: Cow::Owned(display.arguments),
        destination: display.destination.map(Cow::Owned),
        redacted: display.redacted,
        outcome: display.outcome.map(|outcome| match outcome {
            ToolOutcome::Pending => ToolOutcome::Pending,
            ToolOutcome::Ok(value) => ToolOutcome::Ok(Cow::Owned(value)),
            ToolOutcome::Err(error) => ToolOutcome::Err(Cow::Owned(error)),
        }),
    }
}

pub fn operation(tool: &str) -> &'static str {
    crate::tools::catalog::get(tool).map_or("Tool", |spec| spec.label)
}

mod identity;
pub use identity::{
    RawEnvelope, bridge_server_name, envelope, fallback_tool, raw_envelope, requested_arguments,
    requested_call,
};

/// Decode the same strict wire schema while borrowing only header text and
/// skipping arbitrary JSON payloads. Legacy version one still requires the
/// same typed argument shape validation as the owned projection.
fn header_fields(call: &ToolRecord) -> Option<(&str, Option<&str>)> {
    let value = call.meta.as_ref()?.get(META_KEY)?;
    let display = ToolDisplay::<&str, IgnoredAny>::deserialize(value).ok()?;
    let valid = match display.version {
        2 if !contains_serde_marker(value) => true,
        1 | 2 => ToolDisplay::from_call(call).is_some(),
        _ => false,
    };
    valid.then_some((display.tool, display.destination))
}

// serde_json can interpret its private marker maps specially when a Value
// is deserialized into another Value. Keep the owned validation for these
// rare shapes instead of treating an ignored payload as automatically valid.
fn contains_serde_marker(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            map.keys().next().is_some_and(|key| {
                matches!(
                    key.as_str(),
                    "$serde_json::private::RawValue" | "$serde_json::private::Number"
                )
            }) || map.values().any(contains_serde_marker)
        }
        Value::Array(values) => values.iter().any(contains_serde_marker),
        _ => false,
    }
}

pub fn header(call: &ToolRecord) -> String {
    let status = status_name(call.status);
    if let Some((tool, destination)) = header_fields(call) {
        let label = operation(tool);
        let destination = destination.unwrap_or("Nocterm");
        format!("{destination} · {label} · {status}")
    } else if let Some(tool) = fallback_tool(call) {
        format!("Nocterm · {} · {status}", operation(tool))
    } else {
        format!("{} · {status}", call.title)
    }
}

/// The status as it has always been shown in a row header.
fn status_name(status: ToolStatus) -> &'static str {
    match status {
        ToolStatus::Pending => "Pending",
        ToolStatus::Running => "InProgress",
        ToolStatus::Succeeded => "Completed",
        ToolStatus::Failed => "Failed",
    }
}

pub fn request(call: &TerminalCall) -> (&'static str, Value) {
    let arguments = match call {
        TerminalCall::ListTerminals => json!({}),
        TerminalCall::ReadTerminal(v) => json!(v),
        TerminalCall::SendInput(v) => json!(v),
        TerminalCall::RunCommand(v) => json!(v),
        TerminalCall::OpenTerminal(v) => json!(v),
        TerminalCall::ExecCommand(v) => json!(v),
        TerminalCall::ReadCommand(v) => json!(v),
        TerminalCall::CancelCommand(v) => json!(v),
        TerminalCall::TransferFiles(v) => json!(v),
        TerminalCall::ReadTransfer(v) => json!(v),
        TerminalCall::CancelTransfer(v) => json!(v),
        TerminalCall::ListFiles(v) => json!(v),
        TerminalCall::ReadFile(v) => json!(v),
        TerminalCall::WriteFile(v) => json!(v),
        TerminalCall::EditFile(v) => json!(v),
        TerminalCall::MakeDirectory(v) => json!(v),
        TerminalCall::DeletePath(v) => json!(v),
        TerminalCall::MovePath(v) => json!(v),
    };
    (call.name(), arguments)
}

/// A request the bridge would execute: well formed and within its limits.
pub fn parse(tool: &str, args: Value) -> Option<TerminalCall> {
    let call = deserialize(tool, args)?;
    call.validate().ok()?;
    Some(call)
}

/// A well-formed request, whether or not the bridge accepted it. Only for
/// showing what an agent asked for: a rejected request is still worth reading.
fn deserialize(tool: &str, args: Value) -> Option<TerminalCall> {
    (crate::tools::catalog::get(tool)?.parse)(args)
}

fn redact_values(value: &mut Value) {
    match value {
        Value::String(text) => *text = crate::redact::redact(text),
        Value::Array(values) => values.iter_mut().for_each(redact_values),
        Value::Object(values) => values.values_mut().for_each(redact_values),
        _ => {}
    }
}

pub fn strip_provider_meta(update: &mut SessionUpdate) {
    let meta = match update {
        SessionUpdate::ToolCall(call) => &mut call.meta,
        SessionUpdate::ToolCallUpdate(update) => &mut update.meta,
        _ => return,
    };
    if let Some(meta) = meta {
        meta.remove(META_KEY);
    }
}

#[cfg(test)]
mod tests;
