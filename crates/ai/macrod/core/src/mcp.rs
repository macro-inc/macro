//! Pure, zero-I/O MCP stdio protocol types, JSON-RPC 2.0 dispatcher, local IPC
//! request/response schema, and process-ancestry / session-probe parsers.
//!
//! Nothing in this module performs filesystem, network, process, or async I/O.
//! Frame size caps, NUL/control-char rejection, transcript containment checks,
//! and identifier validation are enforced purely at the type boundary.

mod dispatch;
mod ipc;
mod probe;
#[cfg(test)]
mod test;

use std::path::PathBuf;

use agent_session_id::AgentSessionId;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::{DomainError, HarnessKind, NativeSessionId, SteeringMode};

pub use dispatch::{
    MCP_PROTOCOL_VERSION, McpDispatch, McpToolCall, PROMPT_MACRO_RC, SUPPORTED_PROTOCOL_VERSIONS,
    TOOL_REMOTE_CONNECT, TOOL_REMOTE_DISCONNECT, TOOL_REMOTE_STATUS, ToolCallKind,
    dispatch_jsonrpc_line, macro_rc_prompt_body, tool_result_response,
};
pub use ipc::{
    IpcConnectRequest, IpcErrorCode, IpcRequest, IpcResponse, IpcSessionLookup, decode_ipc_request,
    decode_ipc_response, encode_ipc_request, encode_ipc_response, validate_steering_target,
};
pub use probe::{
    ClaudeSessionHint, DetectedHost, HerdrEnvValues, MAX_ANCESTRY_HOPS, ProcessSample,
    build_session_url, classify_ancestry, classify_process_name, determine_steering_mode,
    parse_claude_session_file, resolve_herdr_steering_from_env, validate_transcript_path,
};

/// Maximum accepted byte length for a single local IPC or MCP stdio JSON line.
pub const MAX_IPC_FRAME_BYTES: usize = 256 * 1024;

/// Maximum UTF-8 byte length for a caller-supplied session title.
pub const MAX_TITLE_BYTES: usize = 256;

/// Maximum UTF-8 byte length for a caller-supplied session summary.
pub const MAX_SUMMARY_BYTES: usize = 16 * 1024;

/// Maximum number of advisory warnings carried in a single IPC/MCP payload.
pub const MAX_WARNINGS: usize = 16;

/// Validation error returned when parsing or validating MCP/IPC payloads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum McpError {
    #[error("frame exceeds maximum size of {max} bytes")]
    FrameTooLarge { max: usize },
    #[error("payload must not contain NUL bytes")]
    ContainsNul,
    #[error("payload must not contain embedded newlines")]
    ContainsNewline,
    #[error("invalid JSON: {0}")]
    InvalidJson(String),
    #[error("field `{field}` exceeds maximum length of {max} bytes")]
    FieldTooLong { field: &'static str, max: usize },
    #[error("invalid `{field}`: {reason}")]
    InvalidField {
        field: &'static str,
        reason: &'static str,
    },
    #[error("transcript path rejected: {0}")]
    UnsafeTranscriptPath(&'static str),
    #[error(transparent)]
    Domain(#[from] DomainError),
}

/// Result status returned by `macro_remote_connect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectStatus {
    Connected,
    AlreadyConnected,
}

impl ConnectStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::AlreadyConnected => "already_connected",
        }
    }
}

/// Transport used between `macrod mcp` and the local `macrod` daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTransport {
    LocalIpc,
}

impl McpTransport {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LocalIpc => "local_ipc",
        }
    }
}

/// Lifecycle state of the local `macrod` daemon as seen by `macrod mcp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DaemonStatus {
    Running,
    AutoStarted,
    Stopped,
    Unpaired,
    GatewayOffline,
}

impl DaemonStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::AutoStarted => "auto_started",
            Self::Stopped => "stopped",
            Self::Unpaired => "unpaired",
            Self::GatewayOffline => "gateway_offline",
        }
    }
}

/// Raw JSON arguments for `macro_remote_connect`, validated into [`ConnectToolInput`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConnectToolInput {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    transcript_path: Option<String>,
    #[serde(default)]
    bot_id: Option<String>,
    #[serde(default)]
    profile: Option<String>,
}

/// Validated input for the `macro_remote_connect` MCP tool.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectToolInput {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub cwd: Option<PathBuf>,
    pub session_id: Option<NativeSessionId>,
    pub transcript_path: Option<PathBuf>,
    pub bot_id: Option<Uuid>,
    pub profile: Option<String>,
}

impl ConnectToolInput {
    /// Parse and strictly validate JSON arguments for `macro_remote_connect`.
    pub fn from_json_value(value: serde_json::Value) -> Result<Self, McpError> {
        let raw: RawConnectToolInput = if value.is_null() {
            RawConnectToolInput::default()
        } else {
            serde_json::from_value(value)
                .map_err(|error| McpError::InvalidJson(error.to_string()))?
        };
        let title = normalize_optional_text("title", raw.title, MAX_TITLE_BYTES)?;
        let summary = normalize_optional_text("summary", raw.summary, MAX_SUMMARY_BYTES)?;
        let cwd = normalize_optional_path("cwd", raw.cwd)?;
        let session_id = match raw.session_id.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => Some(NativeSessionId::try_new(text)?),
            _ => None,
        };
        let transcript_path = normalize_optional_path("transcript_path", raw.transcript_path)?;
        let bot_id = match raw.bot_id.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => {
                Some(Uuid::parse_str(text).map_err(|_| McpError::InvalidField {
                    field: "bot_id",
                    reason: "must be a valid UUID",
                })?)
            }
            _ => None,
        };
        let profile = normalize_optional_profile(raw.profile)?;
        Ok(Self {
            title,
            summary,
            cwd,
            session_id,
            transcript_path,
            bot_id,
            profile,
        })
    }
}

/// Raw JSON arguments for `macro_remote_status` and `macro_remote_disconnect`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProfileOnlyInput {
    #[serde(default)]
    profile: Option<String>,
}

/// Validated input for `macro_remote_status`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusToolInput {
    pub profile: Option<String>,
}

impl StatusToolInput {
    /// Parse and validate JSON arguments for `macro_remote_status`.
    pub fn from_json_value(value: serde_json::Value) -> Result<Self, McpError> {
        let raw: RawProfileOnlyInput = if value.is_null() {
            RawProfileOnlyInput::default()
        } else {
            serde_json::from_value(value)
                .map_err(|error| McpError::InvalidJson(error.to_string()))?
        };
        Ok(Self {
            profile: normalize_optional_profile(raw.profile)?,
        })
    }
}

/// Validated input for `macro_remote_disconnect`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisconnectToolInput {
    pub profile: Option<String>,
}

impl DisconnectToolInput {
    /// Parse and validate JSON arguments for `macro_remote_disconnect`.
    pub fn from_json_value(value: serde_json::Value) -> Result<Self, McpError> {
        let raw: RawProfileOnlyInput = if value.is_null() {
            RawProfileOnlyInput::default()
        } else {
            serde_json::from_value(value)
                .map_err(|error| McpError::InvalidJson(error.to_string()))?
        };
        Ok(Self {
            profile: normalize_optional_profile(raw.profile)?,
        })
    }
}

/// Structured output returned by `macro_remote_connect`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectToolOutput {
    pub session_id: AgentSessionId,
    pub url: String,
    pub status: ConnectStatus,
    pub mode: SteeringMode,
    pub harness: HarnessKind,
    pub transport: McpTransport,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Structured output returned by `macro_remote_status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusToolOutput {
    pub connected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<AgentSessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<SteeringMode>,
    pub daemon_status: DaemonStatus,
}

/// Structured output returned by `macro_remote_disconnect`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisconnectToolOutput {
    pub disconnected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<AgentSessionId>,
}

pub(crate) fn normalize_optional_text(
    field: &'static str,
    raw: Option<String>,
    max_bytes: usize,
) -> Result<Option<String>, McpError> {
    let Some(text) = raw else {
        return Ok(None);
    };
    if text.contains('\0') {
        return Err(McpError::ContainsNul);
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > max_bytes {
        return Err(McpError::FieldTooLong {
            field,
            max: max_bytes,
        });
    }
    Ok(Some(trimmed.to_owned()))
}

fn normalize_optional_path(
    field: &'static str,
    raw: Option<String>,
) -> Result<Option<PathBuf>, McpError> {
    let Some(text) = raw else {
        return Ok(None);
    };
    if text.contains('\0') {
        return Err(McpError::ContainsNul);
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 4096 {
        return Err(McpError::FieldTooLong { field, max: 4096 });
    }
    Ok(Some(PathBuf::from(trimmed)))
}

pub(crate) fn normalize_optional_profile(raw: Option<String>) -> Result<Option<String>, McpError> {
    let Some(text) = raw else {
        return Ok(None);
    };
    if text.contains('\0') {
        return Err(McpError::ContainsNul);
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 64
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
    {
        return Err(McpError::Domain(DomainError::InvalidProfileName));
    }
    Ok(Some(trimmed.to_owned()))
}
