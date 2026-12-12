//! Pure process-ancestry classification, `~/.claude/sessions/<pid>.json`
//! parsing, transcript-path safety validation, and steering-mode resolution.
//!
//! Zero `std::fs`, zero `std::env`, zero `std::process`: every OS probe in
//! `macrod_cli::mcp_server::probe` feeds raw snapshots into these functions.

use std::path::{Component, Path, PathBuf};

use agent_session_id::AgentSessionId;
use serde::Deserialize;

use super::McpError;
use crate::domain::{
    HarnessKind, NativeSessionId, SocketPath, SteeringMode, SteeringTarget, TerminalAddress,
    WorkdirPath,
};

/// Maximum number of parent-PID hops walked when identifying the host harness.
pub const MAX_ANCESTRY_HOPS: usize = 8;

/// One ancestor process sampled by the OS probe (ordered child -> parent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSample {
    pub pid: u32,
    pub name: String,
    pub cmdline: Vec<String>,
}

/// Identified host coding-agent harness and its OS PID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetectedHost {
    pub kind: HarnessKind,
    pub pid: u32,
}

/// Parsed contents of `~/.claude/sessions/<pid>.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeSessionHint {
    pub session_id: NativeSessionId,
    pub cwd: Option<WorkdirPath>,
    pub pid: Option<u32>,
}

/// Inherited terminal-multiplexer environment snapshot collected by the stdio
/// proxy before calling the daemon over IPC.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HerdrEnvValues {
    pub hc_terminal_id: Option<String>,
    pub hc_bin: Option<String>,
    pub hc_terminal_socket: Option<String>,
    pub hc_scope: Option<String>,
    pub herdr_env: Option<String>,
    pub herdr_bin_path: Option<String>,
    pub herdr_pane_id: Option<String>,
    pub herdr_agent_name: Option<String>,
    pub tmux: Option<String>,
    pub tmux_pane: Option<String>,
}

/// Classify a single process name and argument vector into a [`HarnessKind`].
///
/// Handles both native binaries (`claude`, `codex`, `opencode`, `cursor`,
/// `windsurf`, `antigravity`, `agy`, `gemini`) and Node/Bun/Electron wrapper
/// invocations (e.g. `node /path/to/@anthropic-ai/claude-code/cli.js`).
#[must_use]
pub fn classify_process_name(raw_name: &str, cmdline: &[String]) -> Option<HarnessKind> {
    let base = normalize_exe_token(raw_name);
    if base == "macrod" {
        return None;
    }
    if let Some(kind) = match_direct_token(&base) {
        return Some(kind);
    }

    // Inspect argv[0] when `comm` was truncated (Linux caps `/proc/<pid>/stat`
    // `comm` at 15 bytes, truncating e.g. `antigravity-cli` or `.claude-wrapped`).
    if let Some(arg0) = cmdline.first() {
        let token = normalize_exe_token(arg0);
        if token == "macrod" {
            return None;
        }
        if let Some(kind) = match_direct_token(&token) {
            return Some(kind);
        }
    }

    // For runtime wrappers (`node`, `bun`, `deno`, `electron`, `python*`,
    // `npx`, `uvx`), inspect script/package paths in argv[1..].
    if is_script_runtime(&base)
        || cmdline
            .first()
            .is_some_and(|a| is_script_runtime(&normalize_exe_token(a)))
    {
        for arg in cmdline.iter().skip(1) {
            if let Some(kind) = match_wrapper_arg(arg) {
                return Some(kind);
            }
        }
    }

    None
}

/// Walk nearest-to-furthest ancestor samples (bounded by [`MAX_ANCESTRY_HOPS`])
/// and return the first recognized host harness and its PID.
#[must_use]
pub fn classify_ancestry(ancestors: &[ProcessSample]) -> Option<DetectedHost> {
    ancestors.iter().take(MAX_ANCESTRY_HOPS).find_map(|sample| {
        classify_process_name(&sample.name, &sample.cmdline).map(|kind| DetectedHost {
            kind,
            pid: sample.pid,
        })
    })
}

fn normalize_exe_token(raw: &str) -> String {
    let trimmed = raw.trim();
    let basename = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    let lower = basename.to_ascii_lowercase();
    let stripped = lower
        .strip_prefix('.')
        .unwrap_or(&lower)
        .strip_suffix(".exe")
        .or_else(|| lower.strip_suffix(".cmd"))
        .or_else(|| lower.strip_suffix(".bat"))
        .or_else(|| lower.strip_suffix("-wrapped"))
        .unwrap_or(&lower);
    stripped.strip_prefix('.').unwrap_or(stripped).to_owned()
}

fn match_direct_token(token: &str) -> Option<HarnessKind> {
    match token {
        "claude" | "claude-code" | "claude-agent" => Some(HarnessKind::ClaudeCode),
        "codex" | "codex-cli" | "codex-acp" => Some(HarnessKind::Codex),
        "opencode" | "open-code" => Some(HarnessKind::OpenCode),
        "cursor" | "cursor-agent" | "cursor helper" => Some(HarnessKind::Cursor),
        "windsurf" | "windsurf helper" => Some(HarnessKind::Windsurf),
        "antigravity" | "antigravity-cli" | "agy" => Some(HarnessKind::Antigravity),
        "gemini" | "gemini-cli" => Some(HarnessKind::GeminiCli),
        _ if token.starts_with("antigravity") => Some(HarnessKind::Antigravity),
        _ if token.starts_with("claude-code") => Some(HarnessKind::ClaudeCode),
        _ => None,
    }
}

fn is_script_runtime(token: &str) -> bool {
    matches!(
        token,
        "node" | "nodejs" | "bun" | "deno" | "electron" | "npx" | "tsx"
    ) || token.starts_with("python")
}

fn match_wrapper_arg(arg: &str) -> Option<HarnessKind> {
    let lower = arg.to_ascii_lowercase();
    if lower.contains("macrod") {
        return None;
    }
    if lower.contains("claude-code")
        || lower.contains("/claude/")
        || lower.contains("\\claude\\")
        || normalize_exe_token(arg) == "claude"
    {
        return Some(HarnessKind::ClaudeCode);
    }
    if lower.contains("@openai/codex")
        || lower.contains("/codex/")
        || lower.contains("\\codex\\")
        || normalize_exe_token(arg) == "codex"
    {
        return Some(HarnessKind::Codex);
    }
    if lower.contains("opencode") {
        return Some(HarnessKind::OpenCode);
    }
    if lower.contains("antigravity") || normalize_exe_token(arg) == "agy" {
        return Some(HarnessKind::Antigravity);
    }
    if lower.contains("windsurf") {
        return Some(HarnessKind::Windsurf);
    }
    if lower.contains("/cursor/")
        || lower.contains("\\cursor\\")
        || lower.contains("cursor.app")
        || normalize_exe_token(arg) == "cursor"
    {
        return Some(HarnessKind::Cursor);
    }
    if lower.contains("gemini-cli")
        || lower.contains("@google/gemini")
        || normalize_exe_token(arg) == "gemini"
    {
        return Some(HarnessKind::GeminiCli);
    }
    None
}

#[derive(Debug, Deserialize)]
struct RawClaudeSessionFile {
    #[serde(rename = "sessionId")]
    session_id: String,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    pid: Option<u32>,
}

/// Parse `~/.claude/sessions/<pid>.json` JSON into validated `(NativeSessionId, cwd)`.
pub fn parse_claude_session_file(raw_json: &str) -> Result<ClaudeSessionHint, McpError> {
    if raw_json.len() > super::MAX_IPC_FRAME_BYTES {
        return Err(McpError::FrameTooLarge {
            max: super::MAX_IPC_FRAME_BYTES,
        });
    }
    if raw_json.contains('\0') {
        return Err(McpError::ContainsNul);
    }
    let parsed: RawClaudeSessionFile =
        serde_json::from_str(raw_json).map_err(|error| McpError::InvalidJson(error.to_string()))?;
    let session_id = NativeSessionId::try_new(parsed.session_id.trim())?;
    let cwd = parsed
        .cwd
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(WorkdirPath::try_new)
        .transpose()?;
    Ok(ClaudeSessionHint {
        session_id,
        cwd,
        pid: parsed.pid,
    })
}

/// Verify that a canonicalized caller-supplied `transcript_path` is safe to
/// read into Macro: absolute, NUL-free, no `..` components, `.jsonl` extension,
/// and strictly contained inside one of `allowed_roots`.
pub fn validate_transcript_path(
    canonical_path: &Path,
    allowed_roots: &[PathBuf],
) -> Result<(), McpError> {
    let raw = canonical_path.to_string_lossy();
    if raw.is_empty() {
        return Err(McpError::UnsafeTranscriptPath(
            "transcript path must not be empty",
        ));
    }
    if raw.contains('\0') {
        return Err(McpError::ContainsNul);
    }
    if !canonical_path.is_absolute() {
        return Err(McpError::UnsafeTranscriptPath(
            "transcript path must be absolute",
        ));
    }
    if canonical_path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(McpError::UnsafeTranscriptPath(
            "transcript path must not contain `..` segments",
        ));
    }
    let is_jsonl = canonical_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"));
    if !is_jsonl {
        return Err(McpError::UnsafeTranscriptPath(
            "transcript path must have a `.jsonl` extension",
        ));
    }
    let allowed = allowed_roots.iter().any(|root| {
        root.is_absolute()
            && !root
                .components()
                .any(|component| matches!(component, Component::ParentDir))
            && canonical_path.starts_with(root)
    });
    if !allowed {
        return Err(McpError::UnsafeTranscriptPath(
            "transcript path must reside inside a supported agent session directory under home",
        ));
    }
    Ok(())
}

/// Compute the honest [`SteeringMode`] for an adopted session.
#[must_use]
pub const fn determine_steering_mode(
    steering: &SteeringTarget,
    has_native_transcript: bool,
) -> SteeringMode {
    if steering.is_bidirectional() {
        SteeringMode::Bidirectional
    } else if has_native_transcript {
        SteeringMode::ObserveOnly
    } else {
        SteeringMode::McpBridge
    }
}

/// Build the clickable Macro session URL `{web_url}/agent/{session_id}`.
#[must_use]
pub fn build_session_url(web_url: &str, session_id: AgentSessionId) -> String {
    let base = web_url.trim_end_matches('/');
    format!("{base}/agent/{session_id}")
}

fn non_empty_env(opt: &Option<String>) -> Option<&str> {
    opt.as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Resolve the local steering target (and any honest advisory warning) from
/// inherited terminal-multiplexer environment variables.
#[must_use]
pub fn resolve_herdr_steering_from_env(env: &HerdrEnvValues) -> (SteeringTarget, Option<String>) {
    if let Some(raw_terminal_id) = non_empty_env(&env.hc_terminal_id) {
        let Some(raw_bin) = non_empty_env(&env.hc_bin) else {
            return (
                SteeringTarget::ObserveOnly,
                Some(
                    "HC_TERMINAL_ID is set without HC_BIN; falling back to observe-only mode."
                        .to_owned(),
                ),
            );
        };
        let Ok(terminal_id) = TerminalAddress::try_new(raw_terminal_id) else {
            return (
                SteeringTarget::ObserveOnly,
                Some(
                    "HC_TERMINAL_ID has an invalid terminal address; falling back to observe-only mode."
                        .to_owned(),
                ),
            );
        };
        let socket = match non_empty_env(&env.hc_terminal_socket) {
            Some(raw_socket) => match SocketPath::try_new(raw_socket) {
                Ok(parsed) => Some(parsed),
                Err(_) => {
                    return (
                        SteeringTarget::ObserveOnly,
                        Some(
                            "HC_TERMINAL_SOCKET is not a valid socket path; falling back to observe-only mode."
                                .to_owned(),
                        ),
                    );
                }
            },
            None => None,
        };
        let target = SteeringTarget::HerdrCore {
            bin: PathBuf::from(raw_bin),
            terminal_id,
            socket,
        };
        if super::validate_steering_target(&target).is_err() {
            return (
                SteeringTarget::ObserveOnly,
                Some(
                    "HC_BIN is not a valid `hc` binary path; falling back to observe-only mode."
                        .to_owned(),
                ),
            );
        }
        return (target, None);
    }

    if non_empty_env(&env.herdr_env) == Some("1")
        && let Some(raw_pane_id) = non_empty_env(&env.herdr_pane_id)
    {
        if let (Ok(pane_id), Some(agent_name)) = (
            TerminalAddress::try_new(raw_pane_id),
            non_empty_env(&env.herdr_agent_name)
                .and_then(|name| TerminalAddress::try_new(name).ok()),
        ) {
            let bin = non_empty_env(&env.herdr_bin_path)
                .map_or_else(|| PathBuf::from("herdr"), PathBuf::from);
            let target = SteeringTarget::HerdrLegacy {
                bin,
                pane_id,
                agent_name: Some(agent_name),
            };
            if super::validate_steering_target(&target).is_err() {
                return (
                    SteeringTarget::ObserveOnly,
                    Some(
                        "HERDR_BIN_PATH is not a valid `herdr` binary path; falling back to observe-only mode."
                            .to_owned(),
                    ),
                );
            }
            return (target, None);
        }
        return (
            SteeringTarget::ObserveOnly,
            Some(
                "Legacy Herdr pane detected without a registered agent name; connected in observe-only mode."
                    .to_owned(),
            ),
        );
    }

    if non_empty_env(&env.tmux_pane).is_some() || non_empty_env(&env.tmux).is_some() {
        return (
            SteeringTarget::ObserveOnly,
            Some(
                "Detected tmux session; connected in observe-only mode (bidirectional tmux steering is planned)."
                    .to_owned(),
            ),
        );
    }

    (SteeringTarget::ObserveOnly, None)
}
