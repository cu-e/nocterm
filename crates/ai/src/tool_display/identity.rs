//! Exact provider spellings for the registered Nocterm bridge.
use serde_json::{Value, json};
use std::borrow::Cow;

use crate::{TerminalCall, model::tools::ToolRecord};

use super::{deserialize, operation, parse};

const SERVER_PREFIX: &str = "nocterm-";

/// The name of a chat's terminal tools server. Each chat's is unique: agents
/// such as Hermes keep one server per name for the whole process, so a shared
/// name would send every chat's calls to the first chat's bridge.
pub fn bridge_server_name(registration: u64) -> String {
    format!("{SERVER_PREFIX}{registration}")
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity<'a> {
    /// The registration digits, which every spelling preserves verbatim.
    registration: &'a str,
    tool: &'a str,
}

fn registration(server: &str) -> Option<&str> {
    let registration = server.strip_prefix(SERVER_PREFIX)?;
    (!registration.is_empty() && registration.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some(registration)
}

/// Codex `mcp.<server>.<tool>`, Claude `mcp__<server>__<tool>` and Hermes
/// `mcp_<server>_<tool>`, where Hermes replaces the server's `-` with `_`.
fn identity(name: &str) -> Option<Identity<'_>> {
    let (registration, tool) = if let Some(name) = name.strip_prefix("mcp.") {
        let (server, tool) = name.rsplit_once('.')?;
        (self::registration(server)?, tool)
    } else if let Some(name) = name.strip_prefix("mcp__") {
        let (server, tool) = name.split_once("__")?;
        (self::registration(server)?, tool)
    } else {
        let name = name.strip_prefix("mcp_nocterm_")?;
        let digits = name.bytes().take_while(u8::is_ascii_digit).count();
        (
            name.get(..digits).filter(|digits| !digits.is_empty())?,
            name[digits..].strip_prefix('_')?,
        )
    };
    (!tool.is_empty()
        && tool
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
    .then_some(Identity { registration, tool })
}

fn explicit_identity(call: &ToolRecord) -> Option<Option<Identity<'_>>> {
    let title = call.title.as_str();
    let title_is_identity = title.starts_with("mcp.") || title.starts_with("mcp_");
    let title = if title_is_identity {
        Some(identity(title)?)
    } else {
        None
    };
    let name = match call.name.as_deref() {
        Some(name) => Some(identity(name)?),
        None => None,
    };
    match (name, title) {
        (Some(name), Some(title)) if name != title => None,
        (Some(name), _) => Some(Some(name)),
        (_, title) => Some(title),
    }
}

/// Only exact names or a consistent explicit MCP envelope establish the request
/// format. Neither establishes an execution destination.
pub fn envelope(call: &ToolRecord, server: &str) -> Option<TerminalCall> {
    let (tool, arguments) = raw_envelope(call, server)?;
    parse(&tool, arguments)
}

/// Exact provider identity and original arguments, including rejected requests.
pub fn raw_envelope(call: &ToolRecord, server: &str) -> Option<(String, serde_json::Value)> {
    let envelope = RawEnvelope::from_call(call)?;
    (registration(server) == Some(envelope.registration))
        .then(|| (envelope.tool.into(), envelope.arguments.into_owned()))
}

/// A borrowed provider request, with consistent explicit name and envelope.
/// It establishes request identity only, never an execution destination.
pub struct RawEnvelope<'a> {
    registration: &'a str,
    tool: &'a str,
    arguments: Cow<'a, Value>,
}

impl<'a> RawEnvelope<'a> {
    pub fn from_call(call: &'a ToolRecord) -> Option<Self> {
        Self::from_identity(call, explicit_identity(call)?)
    }

    fn from_identity(call: &'a ToolRecord, named: Option<Identity<'a>>) -> Option<Self> {
        let Some(input) = call.raw_input.as_ref().filter(|input| !input.is_null()) else {
            let named = named?;
            return Some(Self {
                registration: named.registration,
                tool: named.tool,
                arguments: Cow::Owned(json!({})),
            });
        };
        if ["server", "tool", "arguments"]
            .iter()
            .any(|key| input.get(key).is_some())
        {
            let registration = registration(input.get("server")?.as_str()?)?;
            let tool = input.get("tool")?.as_str()?;
            if named.is_some_and(|named| named.registration != registration || named.tool != tool) {
                return None;
            }
            return Some(Self {
                registration,
                tool,
                arguments: Cow::Borrowed(input.get("arguments")?),
            });
        }
        let named = named?;
        Some(Self {
            registration: named.registration,
            tool: named.tool,
            arguments: Cow::Borrowed(input),
        })
    }

    /// Compare the exact original request without copying its JSON or name.
    pub fn matches(&self, server: &str, request: &(String, Value)) -> bool {
        server.strip_prefix(SERVER_PREFIX) == Some(self.registration)
            && self.tool == request.0
            && self.arguments.as_ref() == &request.1
    }
}

/// Presentation identity remains useful even when its arguments are malformed.
pub fn fallback_tool(call: &ToolRecord) -> Option<&str> {
    borrowed_arguments(call).map(|(tool, _)| tool)
}

/// Original request arguments for display, without executor shape validation.
/// Explicit provider names and any server envelope must still agree.
pub fn requested_arguments(call: &ToolRecord) -> Option<(&str, Value)> {
    let (tool, arguments) = borrowed_arguments(call)?;
    Some((tool, arguments.into_owned()))
}

fn borrowed_arguments(call: &ToolRecord) -> Option<(&str, Cow<'_, Value>)> {
    match explicit_identity(call) {
        Some(named) => {
            let envelope = RawEnvelope::from_identity(call, named)?;
            (operation(envelope.tool) != "Tool").then_some((envelope.tool, envelope.arguments))
        }
        None => legacy_arguments(call),
    }
}

/// What a Nocterm tool row asked for, including requests the bridge rejected.
pub fn requested_call(call: &ToolRecord) -> Option<TerminalCall> {
    let (tool, arguments) = requested_arguments(call)?;
    deserialize(tool, arguments)
}

/// Older Hermes builds used one bridge server named simply `nocterm`.
/// This spelling is display-only: it never establishes a registered server.
fn legacy_tool(call: &ToolRecord) -> Option<&str> {
    fn tool(name: &str) -> Option<&str> {
        let tool = name.strip_prefix("mcp_nocterm_")?;
        (operation(tool) != "Tool").then_some(tool)
    }
    let title = if call.title.starts_with("mcp.") || call.title.starts_with("mcp_") {
        Some(tool(&call.title)?)
    } else {
        None
    };
    let name = match call.name.as_deref() {
        Some(name) => Some(tool(name)?),
        None => None,
    };
    match (name, title) {
        (Some(name), Some(title)) if name != title => None,
        (Some(name), _) => Some(name),
        (_, title) => title,
    }
}

fn legacy_arguments(call: &ToolRecord) -> Option<(&str, Cow<'_, Value>)> {
    let tool = legacy_tool(call)?;
    let Some(input) = call.raw_input.as_ref().filter(|input| !input.is_null()) else {
        return Some((tool, Cow::Owned(json!({}))));
    };
    if ["server", "tool", "arguments"]
        .iter()
        .any(|key| input.get(key).is_some())
    {
        if input.get("server")?.as_str()? != "nocterm" || input.get("tool")?.as_str()? != tool {
            return None;
        }
        return Some((tool, Cow::Borrowed(input.get("arguments")?)));
    }
    Some((tool, Cow::Borrowed(input)))
}
