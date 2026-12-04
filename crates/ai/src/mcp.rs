use crate::tools::*;
use serde_json::{Value, json};
#[derive(Default)]
pub struct McpSession {
    initialized: bool,
}
pub enum McpStep {
    Reply(Value),
    Call {
        id: Value,
        call: TerminalCall,
        arguments: Value,
    },
    Rejected {
        id: Value,
        tool: String,
        arguments: Value,
        error: String,
    },
    Ignore,
}
fn error(id: Value, code: i64, message: &str) -> McpStep {
    McpStep::Reply(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}))
}
pub fn tool_result(id: Value, result: Result<Value, ToolFailure>) -> Value {
    match result {
        Ok(value) => {
            json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":value.to_string()}]}})
        }
        Err(failure) => {
            json!({"jsonrpc":"2.0","id":id,"result":{"isError":true,"content":[{"type":"text","text":crate::redact::redact(failure.message())}]}})
        }
    }
}
/// The notification that tells a connected agent to list the tools again.
pub fn list_changed() -> Value {
    json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed"})
}
impl McpSession {
    /// Answers one line under `offer`: only the offered tools are listed or admitted.
    pub fn handle(&mut self, line: &str, offer: ToolOffer) -> McpStep {
        if line.len() > MAX_MCP_LINE {
            return error(Value::Null, -32600, "Request exceeds limit");
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return error(Value::Null, -32700, "Invalid JSON");
        };
        let id = value.get("id").cloned().unwrap_or(Value::Null);
        if !value.is_object()
            || value.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
            || !matches!(id, Value::Null | Value::String(_) | Value::Number(_))
        {
            return error(Value::Null, -32600, "Invalid request");
        }
        let Some(method) = value.get("method").and_then(Value::as_str) else {
            return error(id, -32600, "Missing method");
        };
        if !value.as_object().expect("object").contains_key("id") {
            return McpStep::Ignore;
        }
        match method {
            "initialize" => {
                self.initialized = true;
                McpStep::Reply(
                    json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":"2024-11-05","serverInfo":{"name":"nocterm","version":"1"},"capabilities":{"tools":{"listChanged":true}}}}),
                )
            }
            "ping" => McpStep::Reply(json!({"jsonrpc":"2.0","id":id,"result":{}})),
            _ if !self.initialized => error(id, -32002, "Initialize first"),
            "tools/list" => {
                let tools: Vec<_> = offer.tools().map(|spec| {
                    json!({"name":spec.name,"description":spec.description,"inputSchema":(spec.schema)(),"annotations":{"readOnlyHint":spec.read_only}})
                }).collect();
                McpStep::Reply(json!({"jsonrpc":"2.0","id":id,"result":{"tools":tools}}))
            }
            "tools/call" => call(id, &value["params"], offer),
            _ => error(id, -32601, "Unknown method"),
        }
    }
}

fn call(id: Value, params: &Value, offer: ToolOffer) -> McpStep {
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    let tool = params["name"].as_str().unwrap_or_default().to_owned();
    let spec = catalog::get(&tool);
    if spec.is_some_and(|spec| !offer.offers(spec.group)) {
        return McpStep::Rejected {
            id,
            tool,
            arguments: args,
            error: "File tools are offered only while a terminal with file_tools: true is attached; call list_terminals".into(),
        };
    }
    let call = spec.and_then(|spec| (spec.parse)(args.clone()));
    match call {
        Some(call) => match call.validate() {
            Ok(()) => McpStep::Call {
                id,
                call,
                arguments: args,
            },
            Err(error) => McpStep::Rejected {
                id,
                tool,
                arguments: args,
                error: error.to_string(),
            },
        },
        None => McpStep::Rejected {
            id,
            tool,
            arguments: args,
            error: "Unknown tool or invalid arguments".into(),
        },
    }
}
