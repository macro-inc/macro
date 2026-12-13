//! Structured, low-cardinality OpenTelemetry dimensions and metrics for
//! `agent_harness` and `agent_harness_service`.
//!
//! Every attribute emitted here is bounded to a closed enum or a strictly
//! validated version token: never customer PII, prompts, credentials, file
//! paths, or raw terminal output.

use std::fmt;
use std::sync::OnceLock;
use std::time::Duration;

use agent_client_protocol::schema::v1::SessionId;
use agent_fold_core::model::Harness as FoldHarness;
use agent_runtime_protocol_core::action::AgentAction;
use agent_session_core::connection::{ListSessionsError, ModelProbeError};
use agent_session_core::error::AgentSessionError;
use opentelemetry::metrics::{Counter, Histogram, Meter};
use opentelemetry::{KeyValue, global};

use crate::error::HarnessError;
use crate::model::AgentKind;
use crate::ports::RuntimeAccepts;

#[cfg(test)]
mod test;

/// OpenTelemetry meter name for harness runtime and session metrics.
pub const METER_NAME: &str = "agent_harness";

/// Optional dial header carrying a runtime daemon's release version
/// (e.g. `2026.12.1` or `0.1.0`).
pub const RUNTIME_VERSION_HEADER: &str = "x-macro-runtime-version";

/// Canonical ACP session id prefix for locally adopted terminal sessions
/// multiplexed through `macrod`.
pub const ADOPTED_ACP_SESSION_PREFIX: &str = "adopted:";

/// Maximum length of a sanitized [`ClientVersion`] token.
const MAX_CLIENT_VERSION_LEN: usize = 32;

/// Fallback label when a client version header is absent or rejected.
const UNKNOWN_CLIENT_VERSION: &str = "unknown";

/// Transport carrying traffic between the harness service and a runtime.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TransportKind {
    /// WebSocket runtime gateway (`GET /runtime/ws`).
    #[default]
    Ws,
    /// HTTP/2 gRPC bidirectional stream (Wave 1B runtime gateway & internal RPC).
    Grpc,
    /// In-process agent (`agent_inmem`).
    InProcess,
    /// Service-managed container or cloud-agent transport.
    Container,
    /// Transport could not be determined.
    Unknown,
}

impl TransportKind {
    /// Stable low-cardinality wire/metric label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ws => "ws",
            Self::Grpc => "grpc",
            Self::InProcess => "in_process",
            Self::Container => "container",
            Self::Unknown => "unknown",
        }
    }
}

impl fmt::Display for TransportKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Low-cardinality harness kind / variant for spans and metrics.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HarnessVariant {
    /// Claude Code (`claude-code`, `claude-agent-acp`).
    ClaudeCode,
    /// OpenAI Codex (`codex`, `codex-acp`).
    Codex,
    /// Hosted Codex cloud agent (`codex-cloud`).
    CodexCloud,
    /// Cursor cloud agent (`cursor`, `cursor-acp`).
    Cursor,
    /// Macro's in-process agent (`macro-inmem`, `in-memory`).
    MacroInmem,
    /// Macro's local daemon bridge (`macrod`, `macrod-herdr`, `macrod-adopted`).
    Macrod,
    /// OpenCode (`opencode`).
    OpenCode,
    /// Nous Research's Hermes agent (`hermes`).
    Hermes,
    /// OpenClaw (`openclaw`).
    OpenClaw,
    /// Managed sandboxed coder (`sandbox`).
    Sandbox,
    /// Recognized as non-empty, but not in the bounded known set.
    Other,
    /// Not yet announced or unavailable.
    #[default]
    Unknown,
}

impl HarnessVariant {
    /// Stable low-cardinality label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude_code",
            Self::Codex => "codex",
            Self::CodexCloud => "codex_cloud",
            Self::Cursor => "cursor",
            Self::MacroInmem => "macro_inmem",
            Self::Macrod => "macrod",
            Self::OpenCode => "open_code",
            Self::Hermes => "hermes",
            Self::OpenClaw => "open_claw",
            Self::Sandbox => "sandbox",
            Self::Other => "other",
            Self::Unknown => "unknown",
        }
    }

    /// Map an `agent_fold` [`FoldHarness`] onto its bounded telemetry variant.
    #[must_use]
    pub const fn from_fold_harness(harness: FoldHarness) -> Self {
        match harness {
            FoldHarness::ClaudeCode => Self::ClaudeCode,
            FoldHarness::OpenCode => Self::OpenCode,
            FoldHarness::Codex => Self::Codex,
            FoldHarness::Cursor => Self::Cursor,
            FoldHarness::Macro => Self::MacroInmem,
            FoldHarness::Macrod => Self::Macrod,
            FoldHarness::Hermes => Self::Hermes,
            FoldHarness::OpenClaw => Self::OpenClaw,
            FoldHarness::Unknown => Self::Unknown,
        }
    }

    /// Classify a persisted session/agent harness slug into a bounded variant.
    #[must_use]
    pub fn from_slug(slug: &str) -> Self {
        let normalized = slug.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            return Self::Unknown;
        }
        match normalized.as_str() {
            "in-memory" | "in_memory" | "macro-inmem" | "macro_inmem" | "macro" => Self::MacroInmem,
            "macrod" | "macrod-herdr" | "macrod-adopted" | "macrod-mcp" => Self::Macrod,
            "codex-cloud" | "codex_cloud" => Self::CodexCloud,
            "codex" | "codex-acp" | "codex_acp" => Self::Codex,
            "claude" | "claude-code" | "claude_code" => Self::ClaudeCode,
            "cursor" | "cursor-acp" | "cursor_acp" => Self::Cursor,
            "opencode" | "open-code" | "open_code" => Self::OpenCode,
            "hermes" | "hermes-agent" => Self::Hermes,
            "openclaw" | "open-claw" | "open_claw" => Self::OpenClaw,
            "sandbox" => Self::Sandbox,
            _ => match FoldHarness::from_agent_info(&normalized) {
                FoldHarness::Unknown => Self::Other,
                known => Self::from_fold_harness(known),
            },
        }
    }

    /// Classify a session from its resolved [`AgentKind`] and persisted slug.
    #[must_use]
    pub fn from_agent_kind(kind: AgentKind, slug: &str) -> Self {
        match kind {
            AgentKind::InMemory => Self::MacroInmem,
            AgentKind::Cursor => Self::Cursor,
            AgentKind::CodexCloud => Self::CodexCloud,
            AgentKind::SandboxedCoder => match Self::from_slug(slug) {
                Self::Unknown | Self::Other => Self::Sandbox,
                specific => specific,
            },
            AgentKind::External => Self::from_slug(slug),
        }
    }
}

impl fmt::Display for HarnessVariant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether a session is a locally adopted terminal session, a primary external
/// runtime session, or a server-managed session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionBridgeKind {
    /// External runtime session owned directly by a configured primary harness.
    Primary,
    /// Local terminal session adopted into Macro via `macrod` (`adopted:<id>`).
    Adopted,
    /// Server-managed runtime (in-memory, sandbox, Cursor cloud, Codex cloud).
    Managed,
    /// Session row was not loaded on this fast path (no extra DB query).
    Unknown,
}

impl SessionBridgeKind {
    /// Derive bridge kind from the session's runtime kind and ACP session id.
    #[must_use]
    pub fn for_session(kind: AgentKind, acp_session_id: Option<&SessionId>) -> Self {
        if kind != AgentKind::External {
            return Self::Managed;
        }
        if acp_session_id.is_some_and(|id| id.0.starts_with(ADOPTED_ACP_SESSION_PREFIX)) {
            Self::Adopted
        } else {
            Self::Primary
        }
    }

    /// Stable low-cardinality label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Adopted => "adopted",
            Self::Managed => "managed",
            Self::Unknown => "unknown",
        }
    }
}

impl fmt::Display for SessionBridgeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Outcome of a runtime dial attempt at the gateway.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DialOutcome {
    /// The dial passed auth and rate-limiting and upgraded.
    Accepted,
    /// Refused with `429 Too Many Requests` by the per-harness dial budget.
    RateLimited,
}

impl DialOutcome {
    /// Stable low-cardinality label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::RateLimited => "rate_limited",
        }
    }
}

impl fmt::Display for DialOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a live runtime connection left the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisconnectReason {
    /// Replaced by a newer dial for the same harness.
    Displaced,
    /// Underlying transport closed or errored without displacement.
    TransportClosed,
}

impl DisconnectReason {
    /// Stable low-cardinality label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Displaced => "displaced",
            Self::TransportClosed => "transport_closed",
        }
    }
}

impl fmt::Display for DisconnectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Session lifecycle events tracked by harness counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionEventKind {
    /// External session row created.
    Opened,
    /// Session runtime transport reconnected/bound.
    Reconnected,
    /// Live external session reattached on runtime dial.
    Reattached,
    /// Action dispatched to a session's runtime.
    ActionDelivered,
}

impl SessionEventKind {
    /// Stable low-cardinality label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Opened => "opened",
            Self::Reconnected => "reconnected",
            Self::Reattached => "reattached",
            Self::ActionDelivered => "action_delivered",
        }
    }
}

impl fmt::Display for SessionEventKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Low-cardinality classification of an [`AgentAction`] (never prompt text).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionKind {
    /// Prompt turn.
    Prompt,
    /// Model switch.
    SetModel,
    /// Session config option change.
    SetConfigOption,
    /// Context compaction.
    Compact,
    /// Turn cancellation.
    Stop,
    /// Elicitation response.
    RespondElicitation,
    /// Permission response.
    RespondToPermission,
}

impl ActionKind {
    /// Classify `action` without inspecting its payload.
    #[must_use]
    pub const fn of(action: &AgentAction) -> Self {
        match action {
            AgentAction::Prompt(_) => Self::Prompt,
            AgentAction::SetModel(_) => Self::SetModel,
            AgentAction::SetConfigOption(_) => Self::SetConfigOption,
            AgentAction::Compact => Self::Compact,
            AgentAction::Stop => Self::Stop,
            AgentAction::RespondElicitation(_) => Self::RespondElicitation,
            AgentAction::RespondToPermission(_) => Self::RespondToPermission,
        }
    }

    /// Stable low-cardinality label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Prompt => "prompt",
            Self::SetModel => "set_model",
            Self::SetConfigOption => "set_config_option",
            Self::Compact => "compact",
            Self::Stop => "stop",
            Self::RespondElicitation => "respond_elicitation",
            Self::RespondToPermission => "respond_to_permission",
        }
    }
}

impl fmt::Display for ActionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Runtime or peer-adapter RPC operation timed by latency histograms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuntimeRpcOperation {
    /// Connection-level `session/list` on dial.
    ListSessions,
    /// Connection-level `_session/credential` lookup before bind.
    SessionCredential,
    /// Connection-level fresh-process model probe.
    ProbeModels,
    /// Caller-side replica-to-replica forwarded command RPC (end-to-end RTT).
    ForwardCommandClient,
    /// Target-side replica-to-replica forwarded command execution.
    ForwardCommandServer,
    /// Reconnecting a session onto its runtime transport.
    SessionReconnect,
    /// Delivering an action onto a session's runtime transport.
    ActionDeliver,
}

impl RuntimeRpcOperation {
    /// Stable low-cardinality label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ListSessions => "list_sessions",
            Self::SessionCredential => "session_credential",
            Self::ProbeModels => "probe_models",
            Self::ForwardCommandClient => "forward_command_client",
            Self::ForwardCommandServer => "forward_command_server",
            Self::SessionReconnect => "session_reconnect",
            Self::ActionDeliver => "action_deliver",
        }
    }
}

impl fmt::Display for RuntimeRpcOperation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// High-level outcome of a runtime or adapter RPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuntimeRpcOutcome {
    /// Completed successfully.
    Ok,
    /// Exceeded its deadline.
    Timeout,
    /// Returned an error.
    Error,
}

impl RuntimeRpcOutcome {
    /// Derive the RPC outcome from a classified [`ErrorCategory`], ensuring
    /// timeout errors consistently emit `timeout` rather than `error`.
    #[must_use]
    pub const fn from_error_category(category: ErrorCategory) -> Self {
        match category {
            ErrorCategory::None => Self::Ok,
            ErrorCategory::Timeout => Self::Timeout,
            _ => Self::Error,
        }
    }

    /// Stable low-cardinality label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Timeout => "timeout",
            Self::Error => "error",
        }
    }
}

impl fmt::Display for RuntimeRpcOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structured, low-cardinality error category (never raw error text or payloads).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ErrorCategory {
    /// No error occurred.
    #[default]
    None,
    /// Deadline exceeded.
    Timeout,
    /// Runtime or session is disconnected.
    Disconnected,
    /// Underlying transport error.
    Transport,
    /// ACP handshake failure.
    Handshake,
    /// Target replica does not own the session or harness socket.
    NotOwner,
    /// Target replica is draining.
    Draining,
    /// Session or resource was not found.
    NotFound,
    /// Authorization or policy refusal.
    Forbidden,
    /// Billing or admission refusal.
    Admission,
    /// Container provisioning or availability failure.
    Container,
    /// Peer command forwarding failure.
    Forward,
    /// ACP protocol error.
    Acp,
    /// Runtime reported an error or invalid response.
    Runtime,
    /// Uncategorized internal error.
    Internal,
}

impl ErrorCategory {
    /// Stable low-cardinality label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Timeout => "timeout",
            Self::Disconnected => "disconnected",
            Self::Transport => "transport",
            Self::Handshake => "handshake",
            Self::NotOwner => "not_owner",
            Self::Draining => "draining",
            Self::NotFound => "not_found",
            Self::Forbidden => "forbidden",
            Self::Admission => "admission",
            Self::Container => "container",
            Self::Forward => "forward",
            Self::Acp => "acp",
            Self::Runtime => "runtime",
            Self::Internal => "internal",
        }
    }

    /// Classify a [`HarnessError`] without exposing its message or payload.
    #[must_use]
    pub fn from_harness_error(error: &HarnessError) -> Self {
        match error {
            HarnessError::Admission(_) => Self::Admission,
            HarnessError::Container(_) | HarnessError::CursorNotConnected => Self::Container,
            HarnessError::Handshake(_) => Self::Handshake,
            HarnessError::Disconnected(_) => Self::Disconnected,
            HarnessError::Transport(_) => Self::Transport,
            HarnessError::Action(_) | HarnessError::Acp(_) => Self::Acp,
            HarnessError::Session(session_error) => Self::from_agent_session_error(session_error),
            HarnessError::Forward(_) => Self::Forward,
            HarnessError::NotOwner(_) => Self::NotOwner,
            HarnessError::RepositoryUnavailable => Self::Forbidden,
            HarnessError::CommandWorkerStopped(_)
            | HarnessError::Egress(_)
            | HarnessError::Announce(_)
            | HarnessError::PromptContext(_)
            | HarnessError::InvalidOrigin(_)
            | HarnessError::PromptComposition(_)
            | HarnessError::Repositories(_)
            | HarnessError::RuntimeDirectory(_)
            | HarnessError::InvalidHarnessSlug(_) => Self::Internal,
        }
    }

    /// Classify an [`AgentSessionError`].
    #[must_use]
    pub fn from_agent_session_error(error: &AgentSessionError) -> Self {
        match error {
            AgentSessionError::NotFound(_) => Self::NotFound,
            AgentSessionError::Forbidden
            | AgentSessionError::NoRuntimeAccess(_)
            | AgentSessionError::SharingRefused
            | AgentSessionError::TeamAgentComputer => Self::Forbidden,
            AgentSessionError::Admission(_) => Self::Admission,
            AgentSessionError::Disconnected(_) => Self::Disconnected,
            AgentSessionError::Draining(_) => Self::Draining,
            AgentSessionError::ManagedElsewhere(_) | AgentSessionError::FencedOut(_) => {
                Self::NotOwner
            }
            AgentSessionError::DeliveryTimedOut(_) | AgentSessionError::LogTimedOut(_) => {
                Self::Timeout
            }
            AgentSessionError::Handshake(_) => Self::Handshake,
            AgentSessionError::Transport(_) => Self::Transport,
            AgentSessionError::Action(_) | AgentSessionError::Acp(_) => Self::Acp,
            AgentSessionError::Archived(_)
            | AgentSessionError::SessionIdTaken(_)
            | AgentSessionError::ThreadSessionExists
            | AgentSessionError::RuntimeUnavailable(_)
            | AgentSessionError::ResumeUnsupported(_) => Self::Runtime,
            _ => Self::Internal,
        }
    }

    /// Classify a [`ListSessionsError`].
    #[must_use]
    pub const fn from_list_sessions_error(error: &ListSessionsError) -> Self {
        match error {
            ListSessionsError::Transport(_) => Self::Transport,
            ListSessionsError::Closed => Self::Disconnected,
            ListSessionsError::Runtime(_) => Self::Runtime,
            // `ListSessionsError` is `#[non_exhaustive]` in `agent_session_core`.
            _ => Self::Internal,
        }
    }

    /// Classify a [`ModelProbeError`].
    #[must_use]
    pub const fn from_model_probe_error(error: &ModelProbeError) -> Self {
        match error {
            ModelProbeError::Transport(_) => Self::Transport,
            ModelProbeError::Closed => Self::Disconnected,
            ModelProbeError::Runtime(_) => Self::Runtime,
            // `ModelProbeError` is `#[non_exhaustive]` in `agent_session_core`.
            _ => Self::Internal,
        }
    }
}

impl fmt::Display for ErrorCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A bounded, sanitized runtime client version token safe for spans and logs.
///
/// Accepts strict dot-separated numeric release tokens (`MAJOR.MINOR` or
/// `MAJOR.MINOR.PATCH` with `1..=4` ASCII digits per segment, optional leading
/// `v`/`V` stripped, optional `-(alpha|beta|rc)(.\d{1,3})?` prerelease tag,
/// `+build` metadata stripped) and `macrod/<version>` user-agent prefixes.
/// Rejects arbitrary strings, git commit hashes, SSNs, phone numbers, paths,
/// URLs, and PII. Kept on spans and structured logs only — never exported as
/// an OpenTelemetry metric label.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientVersion(String);

impl Default for ClientVersion {
    fn default() -> Self {
        Self::unknown()
    }
}

impl ClientVersion {
    /// Fallback when no valid version was presented.
    #[must_use]
    pub fn unknown() -> Self {
        Self(UNKNOWN_CLIENT_VERSION.to_owned())
    }

    /// Parse and validate a raw version header value (`x-macro-runtime-version`).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let token = raw.split_whitespace().next()?;
        let version = match token.split_once('/') {
            Some((product, rest)) if product.eq_ignore_ascii_case("macrod") => rest,
            Some(_) => return None,
            None => token,
        };
        Self::validate_version_token(version)
    }

    /// Parse a `User-Agent` header value, accepting only a leading `macrod/<ver>`
    /// product token so browser/proxy UAs never leak into telemetry attributes.
    #[must_use]
    pub fn parse_user_agent(raw: &str) -> Option<Self> {
        let first = raw.split_whitespace().next()?;
        let (product, rest) = first.split_once('/')?;
        if !product.eq_ignore_ascii_case("macrod") {
            return None;
        }
        Self::validate_version_token(rest)
    }

    /// Resolve a sanitized version from an optional explicit version header and
    /// an optional `User-Agent` header, falling back to [`Self::unknown`].
    #[must_use]
    pub fn from_headers(version_header: Option<&str>, user_agent: Option<&str>) -> Self {
        version_header
            .and_then(Self::parse)
            .or_else(|| user_agent.and_then(Self::parse_user_agent))
            .unwrap_or_else(Self::unknown)
    }

    fn validate_version_token(raw: &str) -> Option<Self> {
        // Strip semver build metadata (`+sha`) before validating.
        let base = raw.split('+').next()?.trim();
        let normalized = base
            .strip_prefix('v')
            .or_else(|| base.strip_prefix('V'))
            .unwrap_or(base);
        if normalized.is_empty() || normalized.len() > MAX_CLIENT_VERSION_LEN {
            return None;
        }

        let (core, prerelease) = match normalized.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (normalized, None),
        };

        let segments: Vec<&str> = core.split('.').collect();
        if !(2..=3).contains(&segments.len()) {
            return None;
        }
        for segment in &segments {
            if !(1..=4).contains(&segment.len())
                || !segment.bytes().all(|byte| byte.is_ascii_digit())
            {
                return None;
            }
        }

        let Some(pre) = prerelease else {
            return Some(Self(core.to_owned()));
        };

        // Allow only bounded release-channel prerelease tags (`alpha`, `beta`,
        // `rc`, optionally followed by `.N` with 1..=3 digits).
        let (channel, ordinal) = match pre.split_once('.') {
            Some((channel, ordinal)) => (channel, Some(ordinal)),
            None => (pre, None),
        };
        let channel = if channel.eq_ignore_ascii_case("alpha") {
            "alpha"
        } else if channel.eq_ignore_ascii_case("beta") {
            "beta"
        } else if channel.eq_ignore_ascii_case("rc") {
            "rc"
        } else {
            return None;
        };
        if let Some(ordinal) = ordinal {
            if !(1..=3).contains(&ordinal.len())
                || !ordinal.bytes().all(|byte| byte.is_ascii_digit())
            {
                return None;
            }
            Some(Self(format!("{core}-{channel}.{ordinal}")))
        } else {
            Some(Self(format!("{core}-{channel}")))
        }
    }

    /// The bounded version token (`"unknown"` when absent or rejected).
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ClientVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Dial-time metadata attached to a live runtime connection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeDialMetadata {
    /// Transport carrying this runtime connection (`ws` today, `grpc` in Wave 1B).
    pub transport: TransportKind,
    /// Bounded, sanitized client release version from the dial handshake.
    pub client_version: ClientVersion,
    /// Optional server-to-runtime messages this runtime accepts.
    pub accepts: RuntimeAccepts,
}

/// Convert a duration to milliseconds as `i64` for OpenTelemetry span attributes
/// (`tracing-opentelemetry` stringifies unsigned integers).
#[must_use]
pub fn duration_ms_i64(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

/// Low-cardinality OpenTelemetry counters and histograms for harness runtime
/// connections, session lifecycle events, and runtime/adapter RPCs.
pub struct HarnessMetrics {
    runtime_connections: Counter<u64>,
    runtime_disconnects: Counter<u64>,
    runtime_connection_duration: Histogram<f64>,
    session_events: Counter<u64>,
    runtime_rpc_calls: Counter<u64>,
    runtime_rpc_duration: Histogram<f64>,
}

impl HarnessMetrics {
    /// Process-wide instruments on the global OpenTelemetry meter provider.
    #[must_use]
    pub fn global() -> &'static Self {
        static METRICS: OnceLock<HarnessMetrics> = OnceLock::new();
        METRICS.get_or_init(|| Self::new(&global::meter(METER_NAME)))
    }

    /// Build instruments against an explicit [`Meter`] (used by unit tests).
    #[must_use]
    pub fn new(meter: &Meter) -> Self {
        Self {
            runtime_connections: meter
                .u64_counter("agent.harness.runtime.connections")
                .with_description("Runtime gateway dial attempts by transport and outcome")
                .build(),
            runtime_disconnects: meter
                .u64_counter("agent.harness.runtime.disconnects")
                .with_description("Runtime connections closed by transport, reason, and harness variant")
                .build(),
            runtime_connection_duration: meter
                .f64_histogram("agent.harness.runtime.connection.duration")
                .with_unit("s")
                .with_description("Lifetime of a live runtime connection in seconds")
                .build(),
            session_events: meter
                .u64_counter("agent.harness.session.events")
                .with_description("Session lifecycle and dispatch events by harness, transport, and bridge kind")
                .build(),
            runtime_rpc_calls: meter
                .u64_counter("agent.harness.runtime.rpc.calls")
                .with_description("Runtime and adapter RPC calls by operation, transport, outcome, and error category")
                .build(),
            runtime_rpc_duration: meter
                .f64_histogram("agent.harness.runtime.rpc.duration")
                .with_unit("s")
                .with_description("Runtime and adapter RPC latency in seconds")
                .build(),
        }
    }

    /// Record a runtime gateway dial attempt (accepted or rate-limited).
    ///
    /// Keeps metric attributes strictly closed-enum (`transport`, `outcome`)
    /// so client-supplied headers can never drive unbounded metric series.
    pub fn record_runtime_connect(&self, transport: TransportKind, outcome: DialOutcome) {
        self.runtime_connections.add(
            1,
            &[
                KeyValue::new("transport", transport.as_str()),
                KeyValue::new("outcome", outcome.as_str()),
            ],
        );
    }

    /// Record a runtime connection ending and its lifetime.
    pub fn record_runtime_disconnect(
        &self,
        transport: TransportKind,
        reason: DisconnectReason,
        harness_variant: HarnessVariant,
        duration: Duration,
    ) {
        self.runtime_disconnects.add(
            1,
            &[
                KeyValue::new("transport", transport.as_str()),
                KeyValue::new("reason", reason.as_str()),
                KeyValue::new("harness_variant", harness_variant.as_str()),
            ],
        );
        self.runtime_connection_duration.record(
            duration.as_secs_f64(),
            &[
                KeyValue::new("transport", transport.as_str()),
                KeyValue::new("reason", reason.as_str()),
            ],
        );
    }

    /// Record a session lifecycle or action delivery event.
    pub fn record_session_event(
        &self,
        event: SessionEventKind,
        harness_variant: HarnessVariant,
        transport: TransportKind,
        bridge_kind: SessionBridgeKind,
        outcome: RuntimeRpcOutcome,
        error_category: ErrorCategory,
    ) {
        self.session_events.add(
            1,
            &[
                KeyValue::new("event", event.as_str()),
                KeyValue::new("harness_variant", harness_variant.as_str()),
                KeyValue::new("transport", transport.as_str()),
                KeyValue::new("bridge_kind", bridge_kind.as_str()),
                KeyValue::new("outcome", outcome.as_str()),
                KeyValue::new("error_category", error_category.as_str()),
            ],
        );
    }

    /// Record a runtime or peer-adapter RPC call and its latency.
    pub fn record_runtime_rpc(
        &self,
        operation: RuntimeRpcOperation,
        transport: TransportKind,
        outcome: RuntimeRpcOutcome,
        error_category: ErrorCategory,
        duration: Duration,
    ) {
        let attributes = [
            KeyValue::new("operation", operation.as_str()),
            KeyValue::new("transport", transport.as_str()),
            KeyValue::new("outcome", outcome.as_str()),
            KeyValue::new("error_category", error_category.as_str()),
        ];
        self.runtime_rpc_calls.add(1, &attributes);
        self.runtime_rpc_duration
            .record(duration.as_secs_f64(), &attributes);
    }
}
