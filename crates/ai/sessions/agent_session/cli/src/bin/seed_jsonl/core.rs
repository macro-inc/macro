#[cfg(test)]
mod test;

use std::{fmt, future::Future, str::FromStr};

use agent_session_core::{
    error::AgentSessionError,
    model::{
        AgentSessionId, AgentSessionLog, CreateAgentSessionParams, Message, SandboxSize,
        SessionPurpose,
    },
};
use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use serde::{Deserialize, Serialize};
use trigger_context::TriggerOrigin;
use url::Url;

/// Default local PostgreSQL connection string used when neither
/// `--database-url` nor `DATABASE_URL` is supplied.
pub(crate) const DEFAULT_LOCAL_DATABASE_URL: &str =
    "postgres://user:password@localhost:5432/macrodb";

/// Emit progress diagnostics every this many frames (and on the final frame).
pub(crate) const PROGRESS_INTERVAL: usize = 250;

/// Validated non-empty single-line slug (e.g. model or harness identifier).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NonEmptySlug(String);

impl NonEmptySlug {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NonEmptySlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for NonEmptySlug {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed != value {
            return Err("value must be non-empty without leading or trailing whitespace");
        }
        if value.chars().any(|ch| ch == '\0' || ch.is_control()) {
            return Err("value must not contain NUL or control characters");
        }
        Ok(Self(value.to_owned()))
    }
}

/// Validated HTTP(S) repository URL recorded on the seeded session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepoUrl(Url);

impl RepoUrl {
    pub(crate) fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for RepoUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for RepoUrl {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty()
            || value != value.trim()
            || value.contains('\0')
            || value
                .split_once("://")
                .is_none_or(|(_, rest)| rest.starts_with('/'))
        {
            return Err("expected an http:// or https:// repository URL");
        }
        let parsed =
            Url::parse(value).map_err(|_| "expected an http:// or https:// repository URL")?;
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
            return Err("expected an http:// or https:// repository URL with a host");
        }
        Ok(Self(parsed))
    }
}

/// Validated absolute POSIX workspace directory recorded on the seeded session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspacePath(String);

impl WorkspacePath {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for WorkspacePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for WorkspacePath {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if !value.starts_with('/') || value.chars().any(|ch| ch == '\0' || ch.is_control()) {
            return Err("workspace must be an absolute path without control characters");
        }
        Ok(Self(value.to_owned()))
    }
}

/// Pure parameters describing the agent session to create for a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SeedRequest {
    pub(crate) owner: MacroUserIdStr<'static>,
    pub(crate) bot_id: BotId,
    pub(crate) model: NonEmptySlug,
    pub(crate) harness: NonEmptySlug,
    pub(crate) repo_url: RepoUrl,
    pub(crate) workspace: WorkspacePath,
}

/// Machine- and human-readable summary of a completed seed run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SeedSummary {
    pub(crate) session_id: AgentSessionId,
    pub(crate) entries: usize,
}

/// Progress milestone emitted while appending recorded entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Progress {
    pub(crate) written: usize,
    pub(crate) total: usize,
}

/// Domain errors raised while parsing or persisting a recording.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SeedError {
    /// A line was not a well-formed recorded frame.
    #[error("line {line} is not a recorded frame")]
    Frame {
        /// The offending line, 1-based.
        line: usize,
        /// What failed to parse.
        #[source]
        source: serde_json::Error,
    },
    /// The session row could not be written.
    #[error(transparent)]
    CreateSession(#[from] AgentSessionError),
    /// A log entry could not be written.
    #[error("failed to write log entry {entry} of {total}")]
    WriteLog {
        /// The entry that failed, 1-based.
        entry: usize,
        /// How many entries the recording held.
        total: usize,
        /// What the store reported.
        #[source]
        source: AgentSessionError,
    },
}

/// Outbound port for persisting a seeded session and its recorded log frames.
pub(crate) trait SessionSeeder {
    fn create_session(
        &self,
        params: CreateAgentSessionParams,
    ) -> impl Future<Output = Result<AgentSessionId, AgentSessionError>> + Send;

    fn append_entry(
        &mut self,
        entry: AgentSessionLog,
    ) -> impl Future<Output = Result<(), AgentSessionError>> + Send;
}

/// One line of a recording, as `agent_session_recorder` writes it.
///
/// [`Message`] is adjacently tagged on `direction` and `content`, while the
/// recorder flattens a `ts` field alongside them, so each line is decoded into
/// its parts and rebuilt into [`Message`].
#[derive(Deserialize)]
struct RecordedLine {
    direction: Direction,
    content: serde_json::Value,
    /// Present when a user, rather than the runtime, originated the frame.
    #[serde(default)]
    user_id: Option<String>,
}

/// Which way the recorded frame travelled.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Direction {
    ToServer,
    ToRuntime,
    Notification,
}

/// Parse a JSONL recording into log entries for `session`, in file order.
///
/// Blank lines are skipped; every non-blank line must parse as a recorded frame.
pub(crate) fn parse_recording(
    jsonl: &str,
    session: AgentSessionId,
) -> Result<Vec<AgentSessionLog>, SeedError> {
    jsonl
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| parse_line(session, index + 1, line))
        .collect()
}

fn parse_line(
    session: AgentSessionId,
    line_number: usize,
    line: &str,
) -> Result<AgentSessionLog, SeedError> {
    let frame = |source| SeedError::Frame {
        line: line_number,
        source,
    };
    let recorded: RecordedLine = serde_json::from_str(line).map_err(frame)?;
    let content = match recorded.direction {
        Direction::ToServer => {
            Message::ToServer(serde_json::from_value(recorded.content).map_err(frame)?)
        }
        Direction::Notification => {
            Message::Notification(serde_json::from_value(recorded.content).map_err(frame)?)
        }
        Direction::ToRuntime => {
            Message::ToRuntime(serde_json::from_value(recorded.content).map_err(frame)?)
        }
    };
    let user_id = recorded
        .user_id
        .map(MacroUserIdStr::try_from)
        .transpose()
        .map_err(|_| SeedError::Frame {
            line: line_number,
            source: serde::de::Error::custom("user_id is not a Macro user id"),
        })?;
    Ok(AgentSessionLog {
        agent_session_id: session,
        user_id,
        content,
        logged_at: None,
    })
}

/// Build session creation parameters for a replayed local recording.
pub(crate) fn build_create_params(
    session_id: AgentSessionId,
    request: &SeedRequest,
) -> CreateAgentSessionParams {
    CreateAgentSessionParams {
        billing: Default::default(),
        origin: TriggerOrigin::Unknown,
        purpose: SessionPurpose::Standalone,
        repo_branch: None,
        id: session_id,
        owner_id: Owner::User(request.owner.clone()),
        bot_id: request.bot_id,
        thread_id: None,
        originating_message_id: None,
        model: request.model.as_str().to_owned(),
        harness: request.harness.as_str().to_owned(),
        repo_url: Some(request.repo_url.as_str().to_owned()),
        workspace: request.workspace.as_str().to_owned(),
        sandbox_size: SandboxSize::Default,
        // A recording is replayed, not run; nothing reads instructions.
        instructions: None,
        mcp_servers: Default::default(),
        egress_token_hash: None,
    }
}

/// Create the session row and append every parsed log frame in order.
pub(crate) async fn seed_entries(
    session_id: AgentSessionId,
    request: &SeedRequest,
    entries: Vec<AgentSessionLog>,
    seeder: &mut impl SessionSeeder,
    mut on_progress: impl FnMut(Progress),
) -> Result<SeedSummary, SeedError> {
    let params = build_create_params(session_id, request);
    let created_id = seeder
        .create_session(params)
        .await
        .map_err(SeedError::CreateSession)?;

    let total = entries.len();
    for (index, entry) in entries.into_iter().enumerate() {
        let written = index + 1;
        seeder
            .append_entry(entry)
            .await
            .map_err(|source| SeedError::WriteLog {
                entry: written,
                total,
                source,
            })?;
        if written % PROGRESS_INTERVAL == 0 || written == total {
            on_progress(Progress { written, total });
        }
    }

    Ok(SeedSummary {
        session_id: created_id,
        entries: total,
    })
}
