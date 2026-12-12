//! Harness identities, steering modes/targets, model slugs, reasoning effort,
//! and transcript turn states.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use agent_client_protocol::schema::v1::StopReason;
use agent_runtime_protocol_core::turn::TurnOutcome;
use serde::{Deserialize, Serialize};

use super::ids::{DomainError, NativeSessionId, TerminalAddress};
use super::path::SocketPath;
use super::screen::StateChangeSeq;

/// Launch-policy sentinel meaning "let the native CLI pick its own default model".
pub const DEFAULT_MODEL_SLUG: &str = "default";

/// Unified coding-agent harness identity across `herdr-acp`, adopted sessions,
/// and MCP remote-control registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HarnessKind {
    ClaudeCode,
    Codex,
    OpenCode,
    Cursor,
    Windsurf,
    Antigravity,
    GeminiCli,
    Generic,
}

impl HarnessKind {
    /// All supported harness kinds in canonical order.
    pub const ALL: &'static [Self] = &[
        Self::ClaudeCode,
        Self::Codex,
        Self::OpenCode,
        Self::Cursor,
        Self::Windsurf,
        Self::Antigravity,
        Self::GeminiCli,
        Self::Generic,
    ];

    /// Stable snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude_code",
            Self::Codex => "codex",
            Self::OpenCode => "open_code",
            Self::Cursor => "cursor",
            Self::Windsurf => "windsurf",
            Self::Antigravity => "antigravity",
            Self::GeminiCli => "gemini_cli",
            Self::Generic => "generic",
        }
    }
}

impl fmt::Display for HarnessKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Subset of [`HarnessKind`] that `macrod herdr-acp` can launch as a managed
/// interactive TUI inside Herdr.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NativeTuiKind {
    /// Claude Code (`claude`).
    #[default]
    Claude,
    /// OpenAI Codex (`codex`).
    Codex,
}

impl From<NativeTuiKind> for HarnessKind {
    fn from(kind: NativeTuiKind) -> Self {
        match kind {
            NativeTuiKind::Claude => Self::ClaudeCode,
            NativeTuiKind::Codex => Self::Codex,
        }
    }
}

impl TryFrom<HarnessKind> for NativeTuiKind {
    type Error = DomainError;

    fn try_from(kind: HarnessKind) -> Result<Self, Self::Error> {
        match kind {
            HarnessKind::ClaudeCode => Ok(Self::Claude),
            HarnessKind::Codex => Ok(Self::Codex),
            _ => Err(DomainError::InvalidIdentifier),
        }
    }
}

/// Steering capability exposed for an adopted session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SteeringMode {
    /// Bidirectional PTY steering (prompts, interrupts, permission dialogs).
    Bidirectional,
    /// Live transcript observation only.
    ObserveOnly,
    /// MCP-bridged push/pull updates without PTY steering.
    McpBridge,
}

impl SteeringMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bidirectional => "bidirectional",
            Self::ObserveOnly => "observe_only",
            Self::McpBridge => "mcp_bridge",
        }
    }
}

impl fmt::Display for SteeringMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a native terminal multiplexer reports an agent doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum AgentStatus {
    Idle,
    Working,
    /// Waiting on a dialog, such as a permission prompt.
    Blocked,
    Done,
    /// No status reported, or one this macrod does not recognize.
    #[default]
    #[serde(other)]
    Unknown,
}

impl AgentStatus {
    /// Whether the agent is at its prompt, ready for input.
    #[must_use]
    pub const fn is_idle(self) -> bool {
        matches!(self, Self::Idle | Self::Done)
    }
}

/// Live status metadata reported for a steered native agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteeringInfo {
    pub status: AgentStatus,
    /// The agent's own session id, when its integration reports one.
    pub session_id: Option<String>,
    /// Native pane working directory, for reconnect validation.
    pub cwd: Option<PathBuf>,
    /// Monotonic native state generation, used to reject stale permissions.
    pub state_change_seq: StateChangeSeq,
}

impl SteeringInfo {
    /// Parse `session_id` into a validated path-traversal-proof [`NativeSessionId`].
    #[must_use]
    pub fn native_session_id(&self) -> Option<NativeSessionId> {
        self.session_id
            .as_deref()
            .and_then(|raw| NativeSessionId::try_new(raw).ok())
    }
}

/// Pure serializable description of where prompts, interrupts, and permission
/// replies for an adopted session go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SteeringTarget {
    /// An existing `herdr-core` terminal addressed by `terminal_id`.
    HerdrCore {
        /// Path to the `hc` binary.
        bin: PathBuf,
        /// Existing terminal address or name, e.g. `t7`.
        terminal_id: TerminalAddress,
        /// Optional `HC_TERMINAL_SOCKET` so `macrod` can drive Herdr even when
        /// `macrod` itself was not started inside Herdr.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        socket: Option<SocketPath>,
    },
    /// An existing Herdr 0.9 pane or registered agent.
    HerdrLegacy {
        /// Path to the `herdr` binary.
        bin: PathBuf,
        /// Pane identifier, e.g. `w1:p2`.
        pane_id: TerminalAddress,
        /// Registered agent name if known; required for legacy `agent` commands.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent_name: Option<TerminalAddress>,
    },
    /// Live transcript observation only; remote prompts return a helpful notice.
    ObserveOnly,
}

impl SteeringTarget {
    /// Whether this target supports Macro -> local agent prompt injection on
    /// the current platform.
    #[must_use]
    pub const fn is_bidirectional(&self) -> bool {
        #[cfg(unix)]
        {
            !matches!(self, Self::ObserveOnly)
        }
        #[cfg(not(unix))]
        {
            false
        }
    }

    /// Stable steering mode classification.
    #[must_use]
    pub const fn mode(&self) -> SteeringMode {
        if self.is_bidirectional() {
            SteeringMode::Bidirectional
        } else {
            SteeringMode::ObserveOnly
        }
    }

    /// The terminal or pane address, when steered through a multiplexer.
    #[must_use]
    pub const fn terminal_address(&self) -> Option<&TerminalAddress> {
        match self {
            Self::HerdrCore { terminal_id, .. } => Some(terminal_id),
            Self::HerdrLegacy { pane_id, .. } => Some(pane_id),
            Self::ObserveOnly => None,
        }
    }
}

/// Where a session's transcript leaves the native turn. Turn ends come only
/// from the transcript; a multiplexer status of `working` is not enough, since
/// Claude Code keeps reporting it after its turn while a background shell runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TranscriptTurn {
    /// A turn has started and its end is not recorded yet, or nothing has
    /// been read.
    #[default]
    Open,
    /// The latest turn's end is the last thing the transcript recorded.
    Ended,
}

/// How a transcript's turn end reads in Macro: only a cancellation is not a
/// finished turn.
#[must_use]
pub fn finished_as(stop: StopReason) -> TurnOutcome {
    match stop {
        StopReason::Cancelled => TurnOutcome::Cancelled,
        // `StopReason` is `#[non_exhaustive]`: any other end is a finished turn.
        _ => TurnOutcome::Finished,
    }
}

/// Validated model identifier: non-empty, no leading `/`, no whitespace, no
/// control characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ModelSlug(String);

impl ModelSlug {
    /// Validate a raw model identifier.
    pub fn try_new(raw: impl Into<String>) -> Result<Self, DomainError> {
        let value = raw.into();
        if value.is_empty()
            || value.starts_with('/')
            || value.chars().any(char::is_whitespace)
            || value.chars().any(char::is_control)
        {
            return Err(DomainError::InvalidModelSlug);
        }
        Ok(Self(value))
    }

    /// The launch-policy sentinel `"default"`.
    #[must_use]
    pub fn default_policy() -> Self {
        Self(DEFAULT_MODEL_SLUG.to_owned())
    }

    #[must_use]
    pub fn is_default_policy(&self) -> bool {
        self.0 == DEFAULT_MODEL_SLUG
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ModelSlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ModelSlug {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_new(s)
    }
}

impl TryFrom<String> for ModelSlug {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

impl From<ModelSlug> for String {
    fn from(value: ModelSlug) -> Self {
        value.0
    }
}

/// Typed reasoning effort level used by native model/effort pickers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningEffort {
    None,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
    Ultra,
}

impl ReasoningEffort {
    /// All supported reasoning levels in canonical display order.
    pub const ALL: &'static [Self] = &[
        Self::None,
        Self::Minimal,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::XHigh,
        Self::Max,
        Self::Ultra,
    ];

    /// Wire / CLI identifier (`"none"`, `"xhigh"`, ...).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
            Self::Ultra => "ultra",
        }
    }

    /// Human-readable label shown in native pickers and ACP config options.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Minimal => "Minimal",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::XHigh => "Extra high",
            Self::Max => "Max",
            Self::Ultra => "Ultra",
        }
    }

    /// Parse a canonical wire effort slug.
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw {
            "none" => Ok(Self::None),
            "minimal" => Ok(Self::Minimal),
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            "xhigh" => Ok(Self::XHigh),
            "max" => Ok(Self::Max),
            "ultra" => Ok(Self::Ultra),
            other => Err(DomainError::InvalidReasoningEffort(other.to_owned())),
        }
    }
}

impl fmt::Display for ReasoningEffort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ReasoningEffort {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}
