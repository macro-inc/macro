//! Pure JSON-RPC 2.0 MCP stdio dispatcher, tool schema registry, and
//! `macro-rc` prompt definition.
//!
//! Deliberately zero-dependency beyond `serde` + `serde_json` so `macrod`'s
//! static musl and Windows release binaries stay lean without pulling `axum`,
//! `hyper`, or HTTP server stacks.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    ConnectToolInput, DisconnectToolInput, MAX_IPC_FRAME_BYTES, StatusToolInput,
    normalize_optional_text,
};

/// Default MCP protocol version advertised when the client does not send a
/// recognized version.
pub const MCP_PROTOCOL_VERSION: &str = "2025-03-26";

/// MCP protocol versions supported by this stdio server.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// MCP tool name for connecting the live coding session to Macro.
pub const TOOL_REMOTE_CONNECT: &str = "macro_remote_connect";

/// MCP tool name for querying current Macro remote-control status.
pub const TOOL_REMOTE_STATUS: &str = "macro_remote_status";

/// MCP tool name for disconnecting the live session from Macro.
pub const TOOL_REMOTE_DISCONNECT: &str = "macro_remote_disconnect";

/// MCP prompt name for `/macro-rc`.
pub const PROMPT_MACRO_RC: &str = "macro-rc";

const JSONRPC_PARSE_ERROR: i64 = -32700;
const JSONRPC_INVALID_REQUEST: i64 = -32600;
const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;
const JSONRPC_INVALID_PARAMS: i64 = -32602;

/// Outcome of dispatching one inbound JSON-RPC 2.0 line from stdin.
#[derive(Debug, Clone, PartialEq)]
pub enum McpDispatch {
    /// Notification or empty line requiring no response on stdout.
    Ignore,
    /// Immediate JSON-RPC response ready to serialize to stdout (e.g.
    /// `initialize`, `ping`, `tools/list`, `prompts/list`, `prompts/get`, or
    /// validation/protocol error).
    Respond(Value),
    /// Validated `tools/call` invocation for the async host to execute.
    CallTool(McpToolCall),
}

/// Validated MCP `tools/call` request handed to the async CLI shell.
#[derive(Debug, Clone, PartialEq)]
pub struct McpToolCall {
    pub id: Value,
    pub call: ToolCallKind,
}

/// Typed tool invocation parsed from `tools/call`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCallKind {
    Connect(ConnectToolInput),
    Status(StatusToolInput),
    Disconnect(DisconnectToolInput),
}

#[derive(Debug, Deserialize)]
struct JsonRpcEnvelope {
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: Option<String>,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Deserialize)]
struct InitializeParams {
    #[serde(rename = "protocolVersion", default)]
    protocol_version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CallToolParams {
    name: String,
    #[serde(default)]
    arguments: Value,
}

#[derive(Debug, Deserialize)]
struct GetPromptParams {
    name: String,
    #[serde(default)]
    arguments: Value,
}

/// Dispatch one newline-delimited JSON-RPC 2.0 MCP message from stdin.
///
/// Always answers `initialize`, `ping`, `tools/list`, `prompts/list`, and
/// `prompts/get` locally with zero I/O so harnesses never see startup failures
/// even if the `macrod` daemon is stopped or unpaired.
#[must_use]
pub fn dispatch_jsonrpc_line(line: &str, server_version: &str) -> McpDispatch {
    if line.contains('\0') {
        return McpDispatch::Respond(jsonrpc_error(
            Value::Null,
            JSONRPC_INVALID_REQUEST,
            "JSON-RPC frame must not contain NUL bytes",
        ));
    }
    let line_without_eol = line.trim_end_matches(['\r', '\n']);
    if line_without_eol.len() > MAX_IPC_FRAME_BYTES {
        return McpDispatch::Respond(jsonrpc_error(
            Value::Null,
            JSONRPC_INVALID_REQUEST,
            &format!("JSON-RPC frame exceeds maximum size of {MAX_IPC_FRAME_BYTES} bytes"),
        ));
    }
    let trimmed = line_without_eol.trim();
    if trimmed.is_empty() {
        return McpDispatch::Ignore;
    }

    let envelope: JsonRpcEnvelope = match serde_json::from_str(trimmed) {
        Ok(parsed) => parsed,
        Err(error) => {
            return McpDispatch::Respond(jsonrpc_error(
                Value::Null,
                JSONRPC_PARSE_ERROR,
                &format!("invalid JSON: {error}"),
            ));
        }
    };

    if envelope.jsonrpc.as_deref() != Some("2.0") {
        let id = envelope.id.unwrap_or(Value::Null);
        return McpDispatch::Respond(jsonrpc_error(
            id,
            JSONRPC_INVALID_REQUEST,
            "jsonrpc must be \"2.0\"",
        ));
    }

    let Some(method) = envelope.method else {
        // Ignore JSON-RPC responses sent back to us (no `method` field).
        return McpDispatch::Ignore;
    };

    // Notifications carry no `id` and MUST NOT receive a response.
    let Some(id) = envelope.id else {
        return McpDispatch::Ignore;
    };
    if id.is_null() {
        return McpDispatch::Respond(jsonrpc_error(
            Value::Null,
            JSONRPC_INVALID_REQUEST,
            "request id must not be null",
        ));
    }

    match method.as_str() {
        "initialize" => handle_initialize(id, envelope.params, server_version),
        "ping" => McpDispatch::Respond(jsonrpc_result(id, json!({}))),
        "tools/list" => McpDispatch::Respond(jsonrpc_result(id, tools_list_result())),
        "prompts/list" => McpDispatch::Respond(jsonrpc_result(id, prompts_list_result())),
        "prompts/get" => handle_prompts_get(id, envelope.params),
        "tools/call" => handle_tools_call(id, envelope.params),
        _ => McpDispatch::Respond(jsonrpc_error(
            id,
            JSONRPC_METHOD_NOT_FOUND,
            &format!("unknown MCP method `{method}`"),
        )),
    }
}

fn handle_initialize(id: Value, params: Value, server_version: &str) -> McpDispatch {
    let requested = serde_json::from_value::<InitializeParams>(params)
        .ok()
        .and_then(|parsed| parsed.protocol_version);
    let negotiated = requested
        .as_deref()
        .filter(|version| SUPPORTED_PROTOCOL_VERSIONS.contains(version))
        .unwrap_or(MCP_PROTOCOL_VERSION);

    McpDispatch::Respond(jsonrpc_result(
        id,
        json!({
            "protocolVersion": negotiated,
            "capabilities": {
                "tools": {},
                "prompts": {}
            },
            "serverInfo": {
                "name": "macrod",
                "version": server_version
            },
            "instructions": "Use macro_remote_connect when the user asks to hook up, connect, or link this live coding session to Macro or macrod, or invokes /macro-rc."
        }),
    ))
}

fn tools_list_result() -> Value {
    json!({
        "tools": [
            {
                "name": TOOL_REMOTE_CONNECT,
                "description": "Connect this live coding agent session to Macro so the user can view, monitor, and steer it from Macro web, desktop, or mobile. Call this when the user asks to hook up, connect, or link this session to Macro or macrod, or runs /macro-rc. Returns a clickable Macro session URL.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "title": {
                            "type": "string",
                            "description": "Optional short title summarizing what this session is currently working on."
                        },
                        "summary": {
                            "type": "string",
                            "description": "Optional 1-2 sentence recap of the conversation so far (used when this harness does not write a native JSONL transcript)."
                        },
                        "cwd": {
                            "type": "string",
                            "description": "Optional absolute working directory override if the MCP server was spawned outside the project directory."
                        },
                        "session_id": {
                            "type": "string",
                            "description": "Optional native harness session identifier if already known."
                        },
                        "transcript_path": {
                            "type": "string",
                            "description": "Optional absolute path to this session's native JSONL transcript file."
                        },
                        "bot_id": {
                            "type": "string",
                            "description": "Optional Macro agent bot UUID to attach the session to (defaults to the machine's default personal bot)."
                        },
                        "profile": {
                            "type": "string",
                            "description": "Optional macrod profile name when multiple profiles are configured."
                        }
                    }
                }
            },
            {
                "name": TOOL_REMOTE_STATUS,
                "description": "Check whether this live session is currently connected to Macro and return its clickable link, steering mode, and local macrod daemon status.",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "profile": {
                            "type": "string",
                            "description": "Optional macrod profile name when multiple profiles are configured."
                        }
                    }
                }
            },
            {
                "name": TOOL_REMOTE_DISCONNECT,
                "description": "Disconnect this live session from Macro remote control (stops live streaming and remote steering while preserving history already in Macro).",
                "inputSchema": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "profile": {
                            "type": "string",
                            "description": "Optional macrod profile name when multiple profiles are configured."
                        }
                    }
                }
            }
        ]
    })
}

fn prompts_list_result() -> Value {
    json!({
        "prompts": [
            {
                "name": PROMPT_MACRO_RC,
                "description": "Connect this live session to Macro remote control and return a clickable link.",
                "arguments": [
                    {
                        "name": "title",
                        "description": "Optional short session title.",
                        "required": false
                    }
                ]
            }
        ]
    })
}

/// Concise prompt text for the `macro-rc` MCP prompt.
#[must_use]
pub fn macro_rc_prompt_body(title: Option<&str>) -> String {
    let mut body = String::from(
        "Call the `macro_remote_connect` tool from the `macrod` MCP server to hook this live session up to Macro.\n\
         - Pass a concise `title` summarizing what we are currently working on.\n\
         - If the tool reports `mcp_bridge` mode (no native transcript), also include a brief `summary` of our conversation so far.\n\
         - Reply immediately with the clickable Macro session URL returned by the tool and a one-line note on whether remote steering is live (`bidirectional`) or `observe_only`.",
    );
    if let Some(title) = title.map(str::trim).filter(|text| !text.is_empty()) {
        body.push_str("\nRequested title: ");
        body.push_str(title);
    }
    body
}

fn handle_prompts_get(id: Value, params: Value) -> McpDispatch {
    let parsed: GetPromptParams = match serde_json::from_value(params) {
        Ok(parsed) => parsed,
        Err(error) => {
            return McpDispatch::Respond(jsonrpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                &format!("invalid prompts/get params: {error}"),
            ));
        }
    };
    if parsed.name != PROMPT_MACRO_RC {
        return McpDispatch::Respond(jsonrpc_error(
            id,
            JSONRPC_INVALID_PARAMS,
            &format!("unknown prompt `{}`", parsed.name),
        ));
    }
    let raw_title = parsed
        .arguments
        .get("title")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let title = match normalize_optional_text("title", raw_title, super::MAX_TITLE_BYTES) {
        Ok(title) => title,
        Err(error) => {
            return McpDispatch::Respond(jsonrpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                &error.to_string(),
            ));
        }
    };
    let text = macro_rc_prompt_body(title.as_deref());
    McpDispatch::Respond(jsonrpc_result(
        id,
        json!({
            "description": "Connect this live session to Macro remote control and return a clickable link.",
            "messages": [
                {
                    "role": "user",
                    "content": {
                        "type": "text",
                        "text": text
                    }
                }
            ]
        }),
    ))
}

fn handle_tools_call(id: Value, params: Value) -> McpDispatch {
    let parsed: CallToolParams = match serde_json::from_value(params) {
        Ok(parsed) => parsed,
        Err(error) => {
            return McpDispatch::Respond(jsonrpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                &format!("invalid tools/call params: {error}"),
            ));
        }
    };
    let call = match parsed.name.as_str() {
        TOOL_REMOTE_CONNECT => match ConnectToolInput::from_json_value(parsed.arguments) {
            Ok(input) => ToolCallKind::Connect(input),
            Err(error) => {
                return McpDispatch::Respond(jsonrpc_error(
                    id,
                    JSONRPC_INVALID_PARAMS,
                    &error.to_string(),
                ));
            }
        },
        TOOL_REMOTE_STATUS => match StatusToolInput::from_json_value(parsed.arguments) {
            Ok(input) => ToolCallKind::Status(input),
            Err(error) => {
                return McpDispatch::Respond(jsonrpc_error(
                    id,
                    JSONRPC_INVALID_PARAMS,
                    &error.to_string(),
                ));
            }
        },
        TOOL_REMOTE_DISCONNECT => match DisconnectToolInput::from_json_value(parsed.arguments) {
            Ok(input) => ToolCallKind::Disconnect(input),
            Err(error) => {
                return McpDispatch::Respond(jsonrpc_error(
                    id,
                    JSONRPC_INVALID_PARAMS,
                    &error.to_string(),
                ));
            }
        },
        other => {
            return McpDispatch::Respond(jsonrpc_error(
                id,
                JSONRPC_INVALID_PARAMS,
                &format!("unknown tool `{other}`"),
            ));
        }
    };
    McpDispatch::CallTool(McpToolCall { id, call })
}

/// Format an MCP `tools/call` JSON-RPC response containing human-readable text
/// and optional structured JSON content.
#[must_use]
pub fn tool_result_response(
    id: Value,
    text: &str,
    structured_content: Option<Value>,
    is_error: bool,
) -> Value {
    let mut result = json!({
        "content": [
            {
                "type": "text",
                "text": text
            }
        ],
        "isError": is_error
    });
    if let Some(structured) = structured_content
        && let Some(map) = result.as_object_mut()
    {
        map.insert("structuredContent".to_owned(), structured);
    }
    jsonrpc_result(id, result)
}

fn jsonrpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn jsonrpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message
        }
    })
}
