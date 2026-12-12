//! Typed local IPC request/response frames exchanged between `macrod mcp`
//! (the stdio child of a coding agent) and the local `macrod` daemon.
//!
//! Framing is strictly newline-delimited UTF-8 JSON bounded by
//! [`MAX_IPC_FRAME_BYTES`] (256 KiB). Payloads are validated on both encode and
//! decode so oversized frames, NUL bytes, path traversal, and invalid newtypes
//! fail before touching daemon state.

use std::path::{Component, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    ConnectToolOutput, DisconnectToolOutput, MAX_IPC_FRAME_BYTES, MAX_SUMMARY_BYTES,
    MAX_TITLE_BYTES, MAX_WARNINGS, McpError, StatusToolOutput,
};
use crate::domain::{HarnessKind, NativeSessionId, SteeringTarget, TerminalAddress, WorkdirPath};

/// Request sent from `macrod mcp` to the local `macrod` daemon over IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum IpcRequest {
    /// Lightweight liveness & gateway-connectivity probe.
    Ping,
    /// Adopt (or reconnect idempotently to) the caller's live coding session.
    Connect(Box<IpcConnectRequest>),
    /// Check whether the caller's session is currently connected to Macro.
    Status(IpcSessionLookup),
    /// Detach the caller's session from Macro remote control.
    Disconnect(IpcSessionLookup),
}

/// Validated session adoption request sent over local IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcConnectRequest {
    pub harness: HarnessKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_session_id: Option<NativeSessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<PathBuf>,
    pub cwd: WorkdirPath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_id: Option<Uuid>,
    pub steering: SteeringTarget,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Caller session identifiers used to look up an already-adopted session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcSessionLookup {
    pub harness: HarnessKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_session_id: Option<NativeSessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<TerminalAddress>,
}

/// Machine-readable error category returned by the daemon over IPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IpcErrorCode {
    /// Daemon is running, but the runtime gateway connection is currently down.
    GatewayOffline,
    /// Caller supplied an invalid or unsafe request payload.
    InvalidRequest,
    /// Macro API refused or failed the session-creation call.
    ApiError,
    /// Unexpected internal daemon failure.
    Internal,
}

/// Response returned from the local `macrod` daemon to `macrod mcp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IpcResponse {
    Pong {
        gateway_connected: bool,
        profile: String,
    },
    Connected(ConnectToolOutput),
    Status(StatusToolOutput),
    Disconnected(DisconnectToolOutput),
    Error {
        code: IpcErrorCode,
        message: String,
        retryable: bool,
    },
}

impl IpcRequest {
    /// Validate size bounds and path/string safety on all fields.
    pub fn validate(&self) -> Result<(), McpError> {
        match self {
            Self::Ping | Self::Status(_) | Self::Disconnect(_) => Ok(()),
            Self::Connect(req) => req.validate(),
        }
    }
}

impl IpcConnectRequest {
    /// Enforce field bounds, reject NUL bytes and `..` path traversal.
    pub fn validate(&self) -> Result<(), McpError> {
        if let Some(title) = &self.title {
            validate_bounded_str("title", title, MAX_TITLE_BYTES)?;
        }
        if let Some(summary) = &self.summary {
            validate_bounded_str("summary", summary, MAX_SUMMARY_BYTES)?;
        }
        if let Some(repo_url) = &self.repo_url {
            validate_bounded_str("repo_url", repo_url, 1024)?;
        }
        if let Some(path) = &self.transcript_path {
            let raw = path.to_string_lossy();
            if raw.contains('\0') {
                return Err(McpError::ContainsNul);
            }
            if !path.is_absolute() {
                return Err(McpError::UnsafeTranscriptPath(
                    "transcript path must be absolute",
                ));
            }
            if path
                .components()
                .any(|component| matches!(component, Component::ParentDir))
            {
                return Err(McpError::UnsafeTranscriptPath(
                    "transcript path must not contain `..` segments",
                ));
            }
        }
        if self.warnings.len() > MAX_WARNINGS {
            return Err(McpError::FieldTooLong {
                field: "warnings",
                max: MAX_WARNINGS,
            });
        }
        for warning in &self.warnings {
            validate_bounded_str("warnings", warning, 512)?;
        }
        validate_steering_target(&self.steering)?;
        Ok(())
    }
}

/// Validate a [`SteeringTarget`]'s binary path so local IPC peers or poisoned
/// environment variables cannot persist or execute arbitrary binaries in the
/// daemon.
pub fn validate_steering_target(target: &SteeringTarget) -> Result<(), McpError> {
    match target {
        SteeringTarget::ObserveOnly => Ok(()),
        SteeringTarget::HerdrCore { bin, .. } => {
            validate_steering_binary(bin, &["hc", "hc.exe"], false)
        }
        SteeringTarget::HerdrLegacy { bin, .. } => {
            validate_steering_binary(bin, &["herdr", "herdr.exe"], true)
        }
    }
}

fn validate_steering_binary(
    bin: &std::path::Path,
    allowed_names: &[&str],
    allow_bare_name: bool,
) -> Result<(), McpError> {
    let raw = bin.to_string_lossy();
    if raw.is_empty() {
        return Err(McpError::InvalidField {
            field: "steering.bin",
            reason: "binary path must not be empty",
        });
    }
    if raw.contains('\0') {
        return Err(McpError::ContainsNul);
    }
    if bin
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(McpError::InvalidField {
            field: "steering.bin",
            reason: "binary path must not contain `..` segments",
        });
    }
    let is_bare = bin.components().count() == 1
        && matches!(bin.components().next(), Some(Component::Normal(_)));
    if !(bin.is_absolute() || (allow_bare_name && is_bare)) {
        return Err(McpError::InvalidField {
            field: "steering.bin",
            reason: "binary path must be absolute",
        });
    }
    let file_name =
        bin.file_name()
            .and_then(|name| name.to_str())
            .ok_or(McpError::InvalidField {
                field: "steering.bin",
                reason: "binary path must end with an executable filename",
            })?;
    if !allowed_names
        .iter()
        .any(|expected| file_name.eq_ignore_ascii_case(expected))
    {
        return Err(McpError::InvalidField {
            field: "steering.bin",
            reason: "binary filename is not an allowed steering executable",
        });
    }
    Ok(())
}

fn validate_bounded_str(field: &'static str, value: &str, max: usize) -> Result<(), McpError> {
    if value.contains('\0') {
        return Err(McpError::ContainsNul);
    }
    if value.len() > max {
        return Err(McpError::FieldTooLong { field, max });
    }
    Ok(())
}

/// Encode an [`IpcRequest`] as a single bounded JSON line (without trailing `\n`).
pub fn encode_ipc_request(request: &IpcRequest) -> Result<String, McpError> {
    request.validate()?;
    encode_bounded_json(request)
}

/// Decode and validate a single newline-delimited [`IpcRequest`] line.
pub fn decode_ipc_request(line: &str) -> Result<IpcRequest, McpError> {
    let trimmed = validate_frame_line(line)?;
    let request: IpcRequest =
        serde_json::from_str(trimmed).map_err(|error| McpError::InvalidJson(error.to_string()))?;
    request.validate()?;
    Ok(request)
}

/// Encode an [`IpcResponse`] as a single bounded JSON line (without trailing `\n`).
pub fn encode_ipc_response(response: &IpcResponse) -> Result<String, McpError> {
    encode_bounded_json(response)
}

/// Decode a single newline-delimited [`IpcResponse`] line.
pub fn decode_ipc_response(line: &str) -> Result<IpcResponse, McpError> {
    let trimmed = validate_frame_line(line)?;
    serde_json::from_str(trimmed).map_err(|error| McpError::InvalidJson(error.to_string()))
}

fn encode_bounded_json<T: Serialize>(value: &T) -> Result<String, McpError> {
    let encoded =
        serde_json::to_string(value).map_err(|error| McpError::InvalidJson(error.to_string()))?;
    if encoded.len() > MAX_IPC_FRAME_BYTES {
        return Err(McpError::FrameTooLarge {
            max: MAX_IPC_FRAME_BYTES,
        });
    }
    if encoded.contains('\0') {
        return Err(McpError::ContainsNul);
    }
    if encoded.contains('\n') || encoded.contains('\r') {
        return Err(McpError::ContainsNewline);
    }
    Ok(encoded)
}

fn validate_frame_line(line: &str) -> Result<&str, McpError> {
    if line.contains('\0') {
        return Err(McpError::ContainsNul);
    }
    let trimmed = line.trim_end_matches(['\r', '\n']);
    if trimmed.len() > MAX_IPC_FRAME_BYTES {
        return Err(McpError::FrameTooLarge {
            max: MAX_IPC_FRAME_BYTES,
        });
    }
    if trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(McpError::ContainsNewline);
    }
    Ok(trimmed)
}
