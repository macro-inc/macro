//! Subagent runs: work a session's agent delegates to a hidden child session.
//!
//! A delegating ("top") agent has no workspace tools of its own beyond
//! delegation. Each piece of tool work it hands off runs as a hidden child
//! session of the same owner, opened through the routine session path every
//! unattended prompt uses, so its whole transcript lands in the session log,
//! its usage is recorded against its own session id, and the app can open it
//! by id. The child's row names its parent (`agent_session.parent_session_id`),
//! which is how the parent's runs are listed, searched and read back.
//!
//! A run acts as its parent's agent (`bot_id`), read from the parent's row
//! when the run opens ([`ParentSession::run_identity`]) and kept on the run's
//! own row, so the agent's permission policy and persona apply to the work it
//! delegates. Calls a run holds for the owner's approval surface on the
//! parent's run list ([`SubagentRunSnapshot::pending_approvals`]) and are
//! answered on the run itself.
//!
//! Passive runs wait briefly (`PASSIVE_INLINE_BEAT`) so fast lookups return
//! inline; if they outlive that beat they auto-promote to active background
//! runs so the parent conversation is never blocked. Active runs return
//! immediately and report back reactively via `NotificationEvent::SubagentFinished`.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use agent_fold_core::lifecycle::LifecycleFold;
use agent_fold_core::model::{
    Author, Control, ControlOutcome, FoldedMessage, MessagePart, PendingInteraction, SegmentKind,
    StopReason, ToolDetail, ToolName, TurnSignal, TurnState,
};
use agent_fold_core::session_config::{SessionConfigKind, SessionConfigOption};
use agent_runtime_protocol_core::action::AgentActionId;
use agent_runtime_protocol_core::notification::{NotificationEvent, SubagentFinished};
use chrono::{DateTime, Utc};
use dashmap::DashMap;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, OwnedMutexGuard, oneshot};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;

use crate::model::{AgentSessionId, SessionSource, SessionVisibility, StoredAgentSessionLog};
use crate::notifications::{
    NotificationService, NotificationWakeTrigger, PendingNotification, ProduceNotification,
    SiblingWakeHold,
};
use crate::ports::SessionTurnObserver;
use crate::routines::{
    PrepareRoutineSession, PromptRoutineSession, RoutineSessionAction, RoutineSessionError,
    RoutineSessions, ValidateRoutineSession,
};

#[cfg(test)]
mod test;

/// How long a passive delegation waits inline before auto-promoting to a
/// background active run so the parent turn stays responsive.
pub const PASSIVE_INLINE_BEAT: Duration = Duration::from_secs(2);

/// How long a finished subagent waits for still-running siblings of the same
/// parent so close completions coalesce into one combined wakeup turn.
pub const WAKEUP_COALESCE_WINDOW: Duration = Duration::from_secs(3);

/// How long a background watcher waits on a child run before timing out.
pub const RUN_DEADLINE: Duration = Duration::from_secs(15 * 60);

/// How many runs [`SubagentRuns::search`] returns.
const SEARCH_LIMIT: usize = 8;

/// How much of a run's text [`SubagentRuns::read`] returns.
const READ_CHARS: usize = 24_000;

/// Maximum share of [`READ_CHARS`] reserved for the child's final reply so
/// `ReadRun` always includes the complete answer ahead of raw tool output.
const READ_FINAL_REPLY_CHARS: usize = 16_000;

/// How much of a run's result a search hit or live preview quotes.
const SNIPPET_CHARS: usize = 600;

/// How much of a child's final reply fits into a `subagent.finished` notification.
const NOTIFICATION_SUMMARY_CHARS: usize = 8_000;

/// Maximum length of a sanitized subagent title.
const MAX_TITLE_CHARS: usize = 60;

/// Whether a delegated run starts tucked-away (passive) or immediately in the
/// background (active).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr,
)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum SubagentMode {
    /// Quick lookup/read: waits up to [`PASSIVE_INLINE_BEAT`] to return inline,
    /// then auto-promotes to background if still working.
    #[default]
    Passive,
    /// Multi-step, creative, or longer background work: returns immediately so
    /// the user can keep chatting while it runs.
    Active,
}

/// Which model & reasoning-effort tier a subagent run should use.
/// Without one, runs default to [`SubagentTier::Hydrogen`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum SubagentTier {
    /// Fastest single-step lookups, reads, or trivial edits.
    Flash,
    /// Go-to default for concrete multi-tool workspace execution, doc/task
    /// creation, structured updates, and parallel bulk fan-out.
    Hydrogen,
    /// Gemini 4 Neon with low reasoning effort: concrete multi-step work
    /// needing stronger tool precision.
    NeonLow,
    /// Gemini 4 Neon with medium reasoning effort: rich synthesis,
    /// multi-source reports, and careful audits.
    NeonMedium,
    /// Gemini 4 Neon with high reasoning effort: deepest reasoning and hardest
    /// open-ended analysis.
    NeonHigh,
    /// Frontier model (Opus): reserve only for rare open-ended creative or
    /// frontier tasks when explicitly needed.
    Smart,
}

/// The model ids a run uses: the host knows the runtime's catalog.
#[derive(Debug, Clone)]
pub struct SubagentModels {
    /// [`SubagentTier::Flash`].
    pub flash: String,
    /// [`SubagentTier::Hydrogen`] and default when `tier` is omitted.
    pub hydrogen: String,
    /// [`SubagentTier::NeonLow`], [`SubagentTier::NeonMedium`], and
    /// [`SubagentTier::NeonHigh`] (paired with `low` / `medium` / `high`
    /// reasoning effort).
    pub neon: String,
    /// [`SubagentTier::Smart`].
    pub smart: String,
}

impl SubagentModels {
    /// Resolve `tier` to `(model_id, optional_reasoning_effort)`.
    #[must_use]
    pub fn resolve(&self, tier: Option<SubagentTier>) -> (&str, Option<&'static str>) {
        match tier {
            None | Some(SubagentTier::Hydrogen) => (&self.hydrogen, Some("low")),
            Some(SubagentTier::Flash) => (&self.flash, Some("low")),
            Some(SubagentTier::NeonLow) => (&self.neon, Some("low")),
            Some(SubagentTier::NeonMedium) => (&self.neon, Some("medium")),
            Some(SubagentTier::NeonHigh) => (&self.neon, Some("high")),
            Some(SubagentTier::Smart) => (&self.smart, None),
        }
    }
}

/// One delegation, made by the parent session's owner.
#[derive(Debug, Clone)]
pub struct DelegateCommand {
    /// Who is delegating: refused unless they own the parent. The run's own
    /// identity comes from the parent's row ([`ParentSession::run_identity`]).
    pub owner: MacroUserIdStr<'static>,
    /// The delegating session.
    pub parent: AgentSessionId,
    /// Short 2–6 word human label for this run.
    pub title: String,
    /// The self-contained task.
    pub task: String,
    /// Passive (wait briefly inline) or active (background immediately).
    pub mode: SubagentMode,
    /// The requested tier, if any.
    pub tier: Option<SubagentTier>,
    /// The parent's turn's cancellation: only cancels a passive run during its
    /// brief inline beat, never a detached background run.
    pub cancel: CancellationToken,
}

/// How a run stands or ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum SubagentRunStatus {
    /// The run finished its turn.
    Completed,
    /// The run's turn ended unsuccessfully.
    Failed,
    /// The run was stopped.
    Cancelled,
    /// The run is working in the background.
    Running,
    /// The run stopped to ask a person something, which nobody answers.
    NeedsInput,
}

/// What a delegation, stop, or follow-up message hands back to the model.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubagentRun {
    /// The run's session id, for `ReadRun`, `StopRun`, `MessageRun`, and links.
    pub run_id: uuid::Uuid,
    /// Short human label for this subagent task.
    pub title: String,
    /// Effective mode (`active` if started active or auto-promoted).
    pub mode: SubagentMode,
    /// Current or terminal status.
    pub status: SubagentRunStatus,
    /// The model the run's session was opened on.
    pub model: String,
    /// The selected tier (`flash`, `hydrogen`, `neon_low`, `neon_medium`,
    /// `neon_high`, `smart`), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<SubagentTier>,
    /// Reasoning effort configured on the run (`low`, `medium`, `high`), if set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// The run's final reply, background notice, or why there is none.
    pub result: String,
}

/// A Macro entity created or touched by a subagent run, surfaced live as a
/// clickable chip while the subagent works and after it finishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubagentArtifact {
    /// Macro mention `blockName` (`md`, `project`, `initiative`, `task`,
    /// `channel`, `email`, `calendar`, `database`, `company`, `canvas`, `image`).
    pub kind: String,
    /// Macro entity id.
    pub id: String,
    /// Human title if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// Live or persisted snapshot of one subagent run for the session UI dock.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubagentRunSnapshot {
    /// The run's session id.
    pub run_id: uuid::Uuid,
    /// Short human label.
    pub title: String,
    /// Whether the run is passive or active.
    pub mode: SubagentMode,
    /// Current or terminal status.
    pub status: SubagentRunStatus,
    /// The model the run's session was opened on.
    pub model: String,
    /// The selected tier, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<SubagentTier>,
    /// Reasoning effort configured on the run (`low`, `medium`, `high`), if set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// When the run started.
    pub started_at: DateTime<Utc>,
    /// When the run reached a terminal status, if it has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<DateTime<Utc>>,
    /// Number of tool calls observed in the run so far.
    pub tool_count: u32,
    /// Most recent active tool label while running.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_tool: Option<String>,
    /// Last few human-readable steps observed in the run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_steps: Vec<String>,
    /// Live Macro entities created or touched by the subagent so far.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<SubagentArtifact>,
    /// Bounded preview of the run's final reply.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_preview: Option<String>,
    /// Calls the run holds for the owner's approval, answered at
    /// `POST /agent-sessions/{runId}/tool-approvals/{approvalId}`. Omitted
    /// when none wait.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_approvals: Vec<SubagentPendingApproval>,
}

/// A call a subagent run holds for the owner's approval, read from the run's
/// log so the delegating session can show it and its owner can answer it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubagentPendingApproval {
    /// The approval an answer names.
    pub approval_id: String,
    /// `macro`, `macro-sdk`, or the connected app's slug.
    pub server_slug: String,
    /// What a person calls the server the tool is on.
    pub server_name: String,
    /// The tool called.
    pub tool_name: String,
    /// What it was called with; for a `macro-sdk` hold, the held program
    /// (`{methods, sdk, module?}`).
    pub arguments: serde_json::Value,
    /// Who prompted the run's turn; absent for a bot on nobody's behalf.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_by: Option<String>,
    /// For a `macro-sdk` hold, the only person who may approve or decline it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approver: Option<String>,
}

/// A run found by [`SubagentRuns::search`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubagentRunSummary {
    /// The run's session id.
    pub run_id: uuid::Uuid,
    /// Short human label for the run.
    pub title: String,
    /// The task it was given.
    pub task: String,
    /// The start of its final reply.
    pub result_snippet: String,
    /// How many of the query's terms its transcript contains.
    pub matched_terms: usize,
    /// When it started.
    pub started_at: DateTime<Utc>,
}

/// A run's transcript, read back by [`SubagentRuns::read`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SubagentRunTranscript {
    /// The run's session id.
    pub run_id: uuid::Uuid,
    /// The model it was opened on.
    pub model: String,
    /// Its whole transcript, tool activity included, oldest first.
    pub transcript: String,
    /// Whether the transcript was cut to fit.
    pub truncated: bool,
}

/// Why a subagent operation failed. Safe to show the model.
#[derive(Debug, thiserror::Error)]
pub enum SubagentRunError {
    /// The task or message was blank.
    #[error("give the subagent a task or message")]
    EmptyTask,
    /// The caller does not own the parent session (e.g. a shared-session
    /// collaborator calling `Delegate` with `acting_as: "requester"`).
    #[error(
        "only the session owner can delegate subagents in this conversation; choose acting_as: owner"
    )]
    NotParentOwner,
    /// The run is not one of this session's.
    #[error("no run with that id belongs to this conversation")]
    UnknownRun,
    /// Opening or prompting the run failed.
    #[error("the subagent could not start: {0}")]
    Start(RoutineSessionError),
    /// Reading runs failed.
    #[error("subagent runs could not be read")]
    Internal(rootcause::Report),
}

/// A child run's row, as the registry lists it.
#[derive(Debug, Clone)]
pub struct ChildRun {
    /// The run's session id.
    pub id: AgentSessionId,
    /// The agent the run acts as: its parent's, fixed when it was opened.
    pub bot_id: bot_id::BotId,
    /// The model it was opened on.
    pub model: String,
    /// When it was opened.
    pub created_at: DateTime<Utc>,
}

/// The delegating session, as a run's identity is taken from it.
#[derive(Debug, Clone)]
pub struct ParentSession {
    /// Who owns it.
    pub owner: Owner,
    /// The agent it runs as. For a parent that is itself a run, the agent it
    /// inherited, so inheritance holds at any depth.
    pub bot_id: bot_id::BotId,
    /// The model it runs on.
    pub model: String,
}

/// Who a subagent run acts as, decided once from its parent session's row:
/// never from anything the delegating model or caller says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunIdentity {
    /// The parent's owner; the run acts as them.
    pub owner: MacroUserIdStr<'static>,
    /// The parent's agent, whose permission policy and persona the run uses.
    pub bot_id: bot_id::BotId,
}

impl ParentSession {
    /// The identity a run `delegator` starts in this session has: the
    /// session's owner and agent. Refused unless `delegator` owns the
    /// session, so a collaborator on a shared session (`acting_as:
    /// "requester"`) can't attach a run to, or wake, another user's session
    /// without going through `acting_as: "owner"` approval.
    pub fn run_identity(
        &self,
        delegator: &MacroUserIdStr<'static>,
    ) -> Result<RunIdentity, SubagentRunError> {
        match self.owner.as_user() {
            Some(owner) if owner == delegator => Ok(RunIdentity {
                owner: owner.clone(),
                bot_id: self.bot_id,
            }),
            _ => Err(SubagentRunError::NotParentOwner),
        }
    }
}

/// Which models an agent's own API key serves. A run's tier model the key
/// doesn't serve would refuse to run, so the run takes its parent's model.
/// Object-safe: the service holds it erased.
pub trait AgentKeyModels: Send + Sync + 'static {
    /// Whether a session of `agent` owned by `owner` may run `model`: any
    /// model on Macro usage, only its key's provider's on the agent's key.
    /// A key that can't be read serves nothing.
    fn serves<'a>(
        &'a self,
        agent: bot_id::BotId,
        owner: &'a MacroUserIdStr<'static>,
        model: &'a str,
    ) -> BoxFuture<'a, bool>;
}

/// [`AgentKeyModels`] for a host with no agent keys: every model is served.
pub struct NoAgentKeys;

impl AgentKeyModels for NoAgentKeys {
    fn serves<'a>(
        &'a self,
        _agent: bot_id::BotId,
        _owner: &'a MacroUserIdStr<'static>,
        _model: &'a str,
    ) -> BoxFuture<'a, bool> {
        Box::pin(async { true })
    }
}

/// Reads and names a session's subagent runs.
pub trait SubagentRunRepo: Send + Sync + 'static {
    /// The delegating session, if it exists. `Ok(None)` when it doesn't, so
    /// callers fail closed.
    fn parent(
        &self,
        parent: AgentSessionId,
    ) -> impl Future<Output = Result<Option<ParentSession>, rootcause::Report>> + Send;

    /// `owner`'s runs delegated by `parent`, oldest first.
    fn children(
        &self,
        owner: &MacroUserIdStr<'static>,
        parent: AgentSessionId,
    ) -> impl Future<Output = Result<Vec<ChildRun>, rootcause::Report>> + Send;

    /// A run's whole log.
    fn log(
        &self,
        run: AgentSessionId,
    ) -> impl Future<Output = Result<Vec<StoredAgentSessionLog>, rootcause::Report>> + Send;

    /// Set the child session's stored display name.
    fn set_name(
        &self,
        run: AgentSessionId,
        name: &str,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send {
        let _ = (run, name);
        async { Ok(()) }
    }

    /// Read the child session's stored display name, if available.
    fn name(
        &self,
        run: AgentSessionId,
    ) -> impl Future<Output = Result<Option<String>, rootcause::Report>> + Send {
        let _ = run;
        async { Ok(None) }
    }
}

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Delegation, live control, search and reads over a session's runs.
/// Object-safe so the turn engine, built before the harness that runs sessions,
/// holds it erased and late-bound.
pub trait SubagentRuns: Send + Sync + 'static {
    /// Run one task in a new child session (passive inline beat or immediate active background).
    fn delegate(
        &self,
        command: DelegateCommand,
    ) -> BoxFuture<'_, Result<SubagentRun, SubagentRunError>>;

    /// Stop a running subagent belonging to `(owner, parent)`.
    fn stop<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
        notify_parent: bool,
    ) -> BoxFuture<'a, Result<SubagentRun, SubagentRunError>>;

    /// Send a follow-up prompt to an existing subagent belonging to `(owner, parent)`
    /// and watch it in the background.
    fn message<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
        message: String,
    ) -> BoxFuture<'a, Result<SubagentRun, SubagentRunError>>;

    /// Live + persisted subagent snapshots for `parent`, newest first.
    fn list<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
    ) -> BoxFuture<'a, Result<Vec<SubagentRunSnapshot>, SubagentRunError>>;

    /// `parent`'s runs whose transcript holds the query's terms, best first.
    fn search<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        query: &'a str,
    ) -> BoxFuture<'a, Result<Vec<SubagentRunSummary>, SubagentRunError>>;

    /// One of `parent`'s runs, whole.
    fn read<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
    ) -> BoxFuture<'a, Result<SubagentRunTranscript, SubagentRunError>>;
}

/// [`SubagentRuns`] bound after the harness exists. Calls made before binding
/// fail as internal errors; a host binds it before serving.
#[derive(Default)]
pub struct LateBoundSubagentRuns {
    runs: std::sync::OnceLock<Arc<dyn SubagentRuns>>,
}

impl LateBoundSubagentRuns {
    /// Attach the real service. A second bind is ignored.
    pub fn bind(&self, runs: Arc<dyn SubagentRuns>) {
        let _ = self.runs.set(runs);
    }

    fn bound(&self) -> Result<&Arc<dyn SubagentRuns>, SubagentRunError> {
        self.runs.get().ok_or_else(|| {
            SubagentRunError::Internal(rootcause::report!("subagent runs are not bound yet"))
        })
    }
}

impl SubagentRuns for LateBoundSubagentRuns {
    fn delegate(
        &self,
        command: DelegateCommand,
    ) -> BoxFuture<'_, Result<SubagentRun, SubagentRunError>> {
        Box::pin(async move { self.bound()?.delegate(command).await })
    }

    fn stop<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
        notify_parent: bool,
    ) -> BoxFuture<'a, Result<SubagentRun, SubagentRunError>> {
        Box::pin(async move { self.bound()?.stop(owner, parent, run, notify_parent).await })
    }

    fn message<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
        message: String,
    ) -> BoxFuture<'a, Result<SubagentRun, SubagentRunError>> {
        Box::pin(async move { self.bound()?.message(owner, parent, run, message).await })
    }

    fn list<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
    ) -> BoxFuture<'a, Result<Vec<SubagentRunSnapshot>, SubagentRunError>> {
        Box::pin(async move { self.bound()?.list(owner, parent).await })
    }

    fn search<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        query: &'a str,
    ) -> BoxFuture<'a, Result<Vec<SubagentRunSummary>, SubagentRunError>> {
        Box::pin(async move { self.bound()?.search(owner, parent, query).await })
    }

    fn read<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
    ) -> BoxFuture<'a, Result<SubagentRunTranscript, SubagentRunError>> {
        Box::pin(async move { self.bound()?.read(owner, parent, run).await })
    }
}

/// How a watched run's turn came to rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEnd {
    /// The turn closed.
    Ended {
        /// How it stopped.
        stop: StopReason,
        /// Its last prose, if any.
        last_text: Option<String>,
    },
    /// The turn is holding a question for a person.
    NeedsInput,
    /// The session's actor went away with no turn end.
    Stopped,
}

/// In-memory live state of a subagent run on this replica.
#[derive(Debug, Clone)]
struct LiveSubagentRecord {
    run_id: AgentSessionId,
    parent_id: AgentSessionId,
    owner: MacroUserIdStr<'static>,
    bot_id: bot_id::BotId,
    title: String,
    mode: SubagentMode,
    status: SubagentRunStatus,
    model: String,
    tier: Option<SubagentTier>,
    reasoning_effort: Option<String>,
    started_at: DateTime<Utc>,
    finished_at: Option<DateTime<Utc>>,
    tool_count: u32,
    current_tool: Option<String>,
    recent_steps: Vec<String>,
    result_preview: Option<String>,
    action_id: AgentActionId,
    initial_action: bool,
    suppressed_wakeup: bool,
    pending_wake_since: Option<DateTime<Utc>>,
    /// Cancelled when `StopRun` stops this run so an async active launch
    /// racing startup either skips prompting or cancels immediately after.
    startup_cancel: CancellationToken,
    /// Held while an async `Delegate(Active)` launch is delivering its initial
    /// prompt (and checking startup cancellation) so a racing `MessageRun`
    /// waits instead of superseding or dropping the initial delegated task.
    startup_gate: Arc<tokio::sync::Mutex<()>>,
}

impl LiveSubagentRecord {
    fn snapshot(
        &self,
        artifacts: Vec<SubagentArtifact>,
        fallback_steps: Vec<String>,
        pending_approvals: Vec<SubagentPendingApproval>,
    ) -> SubagentRunSnapshot {
        let recent_steps = if !self.recent_steps.is_empty() {
            self.recent_steps.clone()
        } else {
            fallback_steps
        };
        SubagentRunSnapshot {
            run_id: self.run_id.as_uuid(),
            title: self.title.clone(),
            mode: self.mode,
            status: self.status,
            model: self.model.clone(),
            tier: self.tier,
            reasoning_effort: self.reasoning_effort.clone(),
            started_at: self.started_at,
            finished_at: self.finished_at,
            tool_count: self.tool_count,
            current_tool: if self.status == SubagentRunStatus::Running {
                self.current_tool.clone()
            } else {
                None
            },
            recent_steps,
            artifacts,
            result_preview: self.result_preview.clone(),
            pending_approvals,
        }
    }
}

/// Small safety margin added to [`SiblingWakeHold::MAX_HOLD`] when arming a
/// per-parent deadline wake timer so the wake fires strictly after hold expiry.
const WAKE_DEADLINE_SLACK: Duration = Duration::from_millis(50);

struct ScheduledWake {
    id: u64,
    deadline: tokio::time::Instant,
    max_deadline: tokio::time::Instant,
    cancel: CancellationToken,
}

/// Hears child runs' turns progress and end, as one more [`SessionTurnObserver`]
/// in the harness's chain. Each watch is registered before the run is prompted,
/// so no end is missed, and removed when it fires or its waiter gives up.
#[derive(Default)]
pub struct SubagentTurnWatch {
    waiting: DashMap<AgentSessionId, (AgentActionId, oneshot::Sender<RunEnd>)>,
    /// Lock-free upper bound on `waiting.len()` (incremented before insert,
    /// decremented on overwrite or removal) so turns with no watched subagents
    /// skip `DashMap` shard locks completely.
    active_waiting: AtomicUsize,
    live: DashMap<AgentSessionId, LiveSubagentRecord>,
    /// Lock-free upper bound on `live.len()` so `TurnSignal::Progressed` skips
    /// `DashMap` shard write locks whenever zero subagents are live (100% of
    /// Flag-OFF traffic).
    active_live: AtomicUsize,
    parent_events: DashMap<AgentSessionId, Arc<tokio::sync::Notify>>,
    pending_notifications: DashMap<AgentSessionId, std::sync::Mutex<Vec<ProduceNotification>>>,
    completion_gates: DashMap<AgentSessionId, Arc<Mutex<()>>>,
    /// At most one coalesced deadline wake timer per parent while an earlier
    /// sibling completion is held by [`SiblingWakeHold`].
    wake_deadlines: DashMap<AgentSessionId, ScheduledWake>,
    next_deadline_id: AtomicU64,
}

impl Drop for SubagentTurnWatch {
    fn drop(&mut self) {
        for entry in &self.wake_deadlines {
            entry.cancel.cancel();
        }
    }
}

/// An owned registered watch that can move into a detached background task;
/// dropping it unregisters its exact action watch.
pub struct RunWatch {
    watch: Arc<SubagentTurnWatch>,
    session: AgentSessionId,
    action_id: AgentActionId,
    ended: oneshot::Receiver<RunEnd>,
}

impl RunWatch {
    /// How the run's turn came to rest.
    pub async fn ended(&mut self) -> RunEnd {
        (&mut self.ended).await.unwrap_or(RunEnd::Stopped)
    }
}

impl Drop for RunWatch {
    fn drop(&mut self) {
        if self
            .watch
            .waiting
            .remove_if(&self.session, |_, (action, _)| *action == self.action_id)
            .is_some()
        {
            self.watch.active_waiting.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

impl SubagentTurnWatch {
    fn insert_live(&self, id: AgentSessionId, record: LiveSubagentRecord) {
        self.active_live.fetch_add(1, Ordering::AcqRel);
        if self.live.insert(id, record).is_some() {
            self.active_live.fetch_sub(1, Ordering::AcqRel);
        }
    }

    fn remove_live(&self, id: &AgentSessionId) -> Option<(AgentSessionId, LiveSubagentRecord)> {
        let removed = self.live.remove(id);
        if removed.is_some() {
            self.active_live.fetch_sub(1, Ordering::AcqRel);
        }
        removed
    }

    /// Whether this replica opened the in-flight action with Delegate.
    /// Untracked actions, including after a restart, use ordinary guidance.
    pub fn is_initial_delegate_action(
        &self,
        session: AgentSessionId,
        action: AgentActionId,
    ) -> bool {
        self.live.get(&session).is_some_and(|run| {
            run.initial_action
                && run.action_id == action
                && run.status == SubagentRunStatus::Running
        })
    }

    /// Watch `session`'s turn opened by `action`.
    pub fn watch(self: &Arc<Self>, session: AgentSessionId, action: AgentActionId) -> RunWatch {
        let (sender, ended) = oneshot::channel();
        self.active_waiting.fetch_add(1, Ordering::AcqRel);
        if self.waiting.insert(session, (action, sender)).is_some() {
            self.active_waiting.fetch_sub(1, Ordering::AcqRel);
        }
        RunWatch {
            watch: Arc::clone(self),
            session,
            action_id: action,
            ended,
        }
    }

    fn fire(&self, session: AgentSessionId, end: RunEnd) {
        if self.active_waiting.load(Ordering::Acquire) == 0 {
            return;
        }
        if let Some((_, (_, sender))) = self.waiting.remove(&session) {
            self.active_waiting.fetch_sub(1, Ordering::AcqRel);
            let _ = sender.send(end);
        }
    }

    fn parent_notify(&self, parent: AgentSessionId) -> Arc<tokio::sync::Notify> {
        self.parent_events
            .entry(parent)
            .or_insert_with(|| Arc::new(tokio::sync::Notify::new()))
            .clone()
    }

    fn notify_parent(&self, parent: AgentSessionId) {
        if let Some(notify) = self.parent_events.get(&parent) {
            notify.notify_waiters();
        }
    }

    fn has_other_running_siblings(&self, parent: AgentSessionId, exclude: AgentSessionId) -> bool {
        self.live.iter().any(|entry| {
            entry.parent_id == parent
                && entry.run_id != exclude
                && entry.status == SubagentRunStatus::Running
        })
    }

    async fn lock_completion(&self, run_id: AgentSessionId) -> OwnedMutexGuard<()> {
        let gate = self.completion_gates.entry(run_id).or_default().clone();
        gate.lock_owned().await
    }

    /// Snapshot the oldest live run of this parent that can still contribute
    /// a completion. A later wave must not hold an earlier wave's results.
    ///
    /// Lock-free `None` fast-path whenever zero subagents are live (100% of
    /// Flag-OFF traffic).
    pub fn sibling_wake_hold(&self, parent: AgentSessionId) -> Option<SiblingWakeHold> {
        if self.active_live.load(Ordering::Acquire) == 0 {
            return None;
        }
        let oldest_outstanding = self
            .live
            .iter()
            .filter(|entry| entry.parent_id == parent)
            .filter_map(|entry| entry.pending_wake_since)
            .min()?;
        Some(SiblingWakeHold::new(oldest_outstanding))
    }

    /// Cancel and remove any pending hold-expiry wake timer for `parent`.
    fn cancel_wake_deadline(&self, parent: AgentSessionId) -> bool {
        if let Some((_, scheduled)) = self.wake_deadlines.remove(&parent) {
            scheduled.cancel.cancel();
            true
        } else {
            false
        }
    }

    /// Ensure a bounded wake timer is armed for `parent` so a completion held
    /// by [`SiblingWakeHold`] wakes the parent right at hold expiry without
    /// waiting for the background recovery ticker.
    ///
    /// Keeps the earliest armed deadline (matching `SiblingWakeHold`'s expiry
    /// from the first unclaimed result) while remembering the latest deferred
    /// deadline so a later completion still wakes cleanly if a real user prompt
    /// consumes the earlier result first.
    fn schedule_wake_deadline(
        self: &Arc<Self>,
        parent: AgentSessionId,
        wake_trigger: &Arc<dyn NotificationWakeTrigger>,
    ) {
        let hold = SiblingWakeHold::MAX_HOLD
            .to_std()
            .unwrap_or(Duration::from_secs(10));
        let target = tokio::time::Instant::now() + hold + WAKE_DEADLINE_SLACK;
        self.arm_wake_deadline_at(parent, target, wake_trigger);
    }

    fn arm_wake_deadline_at(
        self: &Arc<Self>,
        parent: AgentSessionId,
        target: tokio::time::Instant,
        wake_trigger: &Arc<dyn NotificationWakeTrigger>,
    ) {
        use dashmap::mapref::entry::Entry;

        let spawned = match self.wake_deadlines.entry(parent) {
            Entry::Occupied(mut occupied) => {
                let existing = occupied.get_mut();
                if existing.deadline <= target {
                    if target > existing.max_deadline {
                        existing.max_deadline = target;
                    }
                    None
                } else {
                    let prev_max = existing.max_deadline.max(target);
                    existing.cancel.cancel();
                    let id = self.next_deadline_id.fetch_add(1, Ordering::Relaxed);
                    let cancel = CancellationToken::new();
                    occupied.insert(ScheduledWake {
                        id,
                        deadline: target,
                        max_deadline: prev_max,
                        cancel: cancel.clone(),
                    });
                    Some((id, cancel))
                }
            }
            Entry::Vacant(vacant) => {
                let id = self.next_deadline_id.fetch_add(1, Ordering::Relaxed);
                let cancel = CancellationToken::new();
                vacant.insert(ScheduledWake {
                    id,
                    deadline: target,
                    max_deadline: target,
                    cancel: cancel.clone(),
                });
                Some((id, cancel))
            }
        };

        let Some((id, cancel)) = spawned else {
            return;
        };

        let watch = Arc::downgrade(self);
        let wake_trigger = Arc::clone(wake_trigger);
        tokio::spawn(async move {
            tokio::select! {
                () = cancel.cancelled() => return,
                () = tokio::time::sleep_until(target) => {}
            }
            if cancel.is_cancelled() {
                return;
            }
            let Some(watch) = watch.upgrade() else {
                return;
            };
            let removed = match watch.wake_deadlines.entry(parent) {
                Entry::Occupied(occupied) if occupied.get().id == id => Some(occupied.remove()),
                _ => None,
            };
            let Some(entry) = removed else {
                return;
            };
            wake_trigger.wake(parent);
            if entry.max_deadline > entry.deadline && watch.sibling_wake_hold(parent).is_some() {
                watch.arm_wake_deadline_at(parent, entry.max_deadline, &wake_trigger);
            }
        });
    }

    fn push_pending_notification(&self, parent: AgentSessionId, notification: ProduceNotification) {
        let entry = self.pending_notifications.entry(parent).or_default();
        entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(notification);
    }

    fn has_pending_notifications(&self, parent: AgentSessionId) -> bool {
        self.pending_notifications
            .get(&parent)
            .is_some_and(|entry| {
                !entry
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .is_empty()
            })
    }

    fn take_pending_notifications(&self, parent: AgentSessionId) -> Vec<ProduceNotification> {
        let Some(entry) = self.pending_notifications.get(&parent) else {
            return Vec::new();
        };
        let mut guard = entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *guard)
    }
}

impl SessionTurnObserver for SubagentTurnWatch {
    fn signal(&self, id: AgentSessionId, signal: TurnSignal) {
        match signal {
            TurnSignal::Progressed { segments, .. } => {
                if self.active_live.load(Ordering::Acquire) == 0 {
                    return;
                }
                if let Some(mut record) = self.live.get_mut(&id) {
                    let rows: Vec<_> = segments
                        .iter()
                        .filter(|projected| projected.segment.kind == SegmentKind::Activity)
                        .flat_map(|projected| &projected.segment.rows)
                        .collect();
                    if !rows.is_empty() {
                        record.tool_count = u32::try_from(rows.len()).unwrap_or(u32::MAX);
                        let calm_rows: Vec<_> = rows
                            .into_iter()
                            .filter(|row| is_live_progress_row(row))
                            .collect();
                        if !calm_rows.is_empty() {
                            let format_row =
                                |row: &agent_fold_core::model::ActivityRow| match &row.detail {
                                    Some(detail) if !detail.trim().is_empty() => {
                                        format!("{} · {}", row.label, detail.trim())
                                    }
                                    _ => row.label.clone(),
                                };
                            let start = calm_rows.len().saturating_sub(4);
                            record.recent_steps = calm_rows[start..]
                                .iter()
                                .map(|row| format_row(row))
                                .collect();
                            record.current_tool = record.recent_steps.last().cloned();
                        }
                    }
                }
            }
            TurnSignal::TurnEnded {
                action_id,
                stop,
                last_text,
                ..
            } => {
                if self.active_waiting.load(Ordering::Acquire) == 0 {
                    return;
                }
                let ours = self
                    .waiting
                    .get(&id)
                    .is_some_and(|entry| Some(entry.0) == action_id);
                if ours {
                    self.fire(id, RunEnd::Ended { stop, last_text });
                }
            }
            TurnSignal::ElicitationRaised { .. } => self.fire(id, RunEnd::NeedsInput),
            TurnSignal::ElicitationCleared { .. } => {}
        }
    }

    fn session_stopped(&self, id: AgentSessionId, _reason: crate::session::StopReason) {
        self.fire(id, RunEnd::Stopped);
    }

    fn runtime_closed(&self, _id: AgentSessionId) {}

    fn runtime_credential(&self, _id: AgentSessionId, _stale: bool) {}
}

/// [`SubagentRuns`] over the routine session path, the run registry, the
/// in-process turn watch, and the durable session notification outbox.
pub struct SubagentRunService<Sessions, Repo> {
    sessions: Arc<Sessions>,
    repo: Arc<Repo>,
    watch: Arc<SubagentTurnWatch>,
    notifications: Option<Arc<NotificationService>>,
    wake_trigger: Option<Arc<dyn NotificationWakeTrigger>>,
    models: SubagentModels,
    key_models: Arc<dyn AgentKeyModels>,
    passive_inline_beat: Duration,
    coalesce_window: Duration,
    durable_wakes: bool,
}

impl<Sessions, Repo> SubagentRunService<Sessions, Repo> {
    /// Runs open as their parent session's agent, on `models`.
    pub fn new(
        sessions: Sessions,
        repo: Repo,
        watch: Arc<SubagentTurnWatch>,
        models: SubagentModels,
    ) -> Self {
        Self {
            sessions: Arc::new(sessions),
            repo: Arc::new(repo),
            watch,
            notifications: None,
            wake_trigger: None,
            models,
            key_models: Arc::new(NoAgentKeys),
            passive_inline_beat: PASSIVE_INLINE_BEAT,
            coalesce_window: WAKEUP_COALESCE_WINDOW,
            durable_wakes: false,
        }
    }

    /// Check tier models against agents' own API keys with `key_models`;
    /// without it every model is taken as served.
    pub fn with_agent_key_models(mut self, key_models: Arc<dyn AgentKeyModels>) -> Self {
        self.key_models = key_models;
        self
    }

    /// Wire the durable session notification outbox so detached background runs
    /// wake their parent session reactively when they finish.
    pub fn with_notifications(mut self, notifications: Arc<NotificationService>) -> Self {
        self.notifications = Some(notifications);
        self
    }

    /// Wire a non-blocking push-wake trigger so durable subagent completions
    /// wake their parent session immediately (or right at [`SiblingWakeHold`]
    /// expiry) instead of waiting for periodic notification recovery.
    pub fn with_wake_trigger(mut self, trigger: Arc<dyn NotificationWakeTrigger>) -> Self {
        self.wake_trigger = Some(trigger);
        self
    }

    /// Persist completions immediately when delivery owns sibling coalescing.
    pub fn with_durable_wakes(mut self, enabled: bool) -> Self {
        self.durable_wakes = enabled;
        self
    }

    /// Override the passive inline beat duration (useful in tests).
    pub fn with_passive_inline_beat(mut self, beat: Duration) -> Self {
        self.passive_inline_beat = beat;
        self
    }

    /// Override the sibling wakeup coalescing window (useful in tests).
    pub fn with_coalesce_window(mut self, window: Duration) -> Self {
        self.coalesce_window = window;
        self
    }
}

impl<Sessions: RoutineSessions, Repo: SubagentRunRepo> SubagentRunService<Sessions, Repo> {
    #[tracing::instrument(
        name = "agent.subagent.delegate",
        skip_all,
        fields(
            agent.session.id = %command.parent,
            agent.subagent.run_id = tracing::field::Empty,
            agent.subagent.mode = <&str>::from(command.mode),
            agent.subagent.tier = command.tier.map(<&str>::from),
            agent.subagent.status = tracing::field::Empty,
            bot_id = tracing::field::Empty,
        )
    )]
    async fn run(&self, command: DelegateCommand) -> Result<SubagentRun, SubagentRunError> {
        if command.task.trim().is_empty() {
            return Err(SubagentRunError::EmptyTask);
        }
        // The run's identity comes from its parent's row, never from the
        // command: a missing parent fails closed like a foreign one.
        let parent = self
            .repo
            .parent(command.parent)
            .await
            .map_err(SubagentRunError::Internal)?
            .ok_or(SubagentRunError::NotParentOwner)?;
        let identity = parent.run_identity(&command.owner)?;
        let title = sanitize_title(&command.title, &command.task);
        let run_id = AgentSessionId::new();
        let span = tracing::Span::current();
        span.record("agent.subagent.run_id", tracing::field::display(run_id));
        span.record("bot_id", tracing::field::display(identity.bot_id));
        let effective_tier = Some(command.tier.unwrap_or(SubagentTier::Hydrogen));
        let (model, reasoning_effort) = self.run_model(&identity, &parent, effective_tier).await;
        let action_id = AgentActionId::mint();
        let started_at = Utc::now();

        let prepared = self
            .sessions
            .prepare(PrepareRoutineSession {
                selection: ValidateRoutineSession {
                    owner: identity.owner.clone(),
                    bot_id: identity.bot_id,
                    model: Some(model.clone()),
                    mcp_servers: Vec::new(),
                },
                session_id: run_id,
                source: SessionSource::Agent,
                visibility: SessionVisibility::Hidden,
                origin: trigger_context::TriggerOrigin::Dispatched {
                    on_behalf_of: identity.owner.clone(),
                },
                billing: Default::default(),
                // The persona's own instructions, like its parent's; the
                // runtime adds the subagent role for `SessionPurpose::Subagent`.
                instructions: None,
                parent_session_id: Some(command.parent),
                reasoning_effort: reasoning_effort.clone(),
            })
            .await
            .map_err(SubagentRunError::Start)?;
        let prompt_effort = (!prepared.reasoning_effort_applied)
            .then(|| reasoning_effort.clone())
            .flatten();

        if let Err(error) = self.repo.set_name(run_id, &title).await {
            tracing::warn!(error = ?error, %run_id, "could not store subagent title on child session");
        }

        // Track live state and register the turn watch BEFORE prompting so no
        // progress or fast completion is missed.
        let effective_mode = if command.mode == SubagentMode::Active
            || self
                .watch
                .has_other_running_siblings(command.parent, run_id)
        {
            SubagentMode::Active
        } else {
            SubagentMode::Passive
        };
        let startup_cancel = CancellationToken::new();
        let startup_gate = Arc::new(tokio::sync::Mutex::new(()));
        let startup_guard = (effective_mode == SubagentMode::Active).then(|| {
            Arc::clone(&startup_gate)
                .try_lock_owned()
                .expect("fresh startup gate cannot be contended")
        });
        self.watch.insert_live(
            run_id,
            LiveSubagentRecord {
                run_id,
                parent_id: command.parent,
                owner: identity.owner.clone(),
                bot_id: identity.bot_id,
                title: title.clone(),
                mode: effective_mode,
                status: SubagentRunStatus::Running,
                model: model.clone(),
                tier: effective_tier,
                reasoning_effort: reasoning_effort.clone(),
                started_at,
                finished_at: None,
                tool_count: 0,
                current_tool: None,
                recent_steps: Vec::new(),
                result_preview: None,
                action_id,
                initial_action: true,
                suppressed_wakeup: false,
                pending_wake_since: self.durable_wakes.then_some(started_at),
                startup_cancel: startup_cancel.clone(),
                startup_gate,
            },
        );
        self.watch.notify_parent(command.parent);
        let mut watch = self.watch.watch(run_id, action_id);

        let action = RoutineSessionAction {
            owner: identity.owner.clone(),
            bot_id: identity.bot_id,
            session_id: run_id,
            action_id,
        };

        if let Some(startup_guard) = startup_guard {
            // Active runs return `runId` immediately after fail-closed authz
            // and child session preparation; handshake + first prompt run in a
            // supervised background task so multiple `Delegate` calls emitted
            // in one turn launch concurrently instead of blocking serially.
            self.spawn_active_run(
                command.parent,
                run_id,
                action,
                title.clone(),
                model.clone(),
                command.task,
                prompt_effort,
                watch,
                startup_cancel,
                startup_guard,
            );
            let span = tracing::Span::current();
            span.record("agent.subagent.status", "running");
            return Ok(SubagentRun {
                run_id: run_id.as_uuid(),
                title,
                mode: SubagentMode::Active,
                status: SubagentRunStatus::Running,
                model,
                tier: effective_tier,
                reasoning_effort,
                result: "Running now; you will receive the result automatically when it finishes. \
                         Give a brief natural reply without mentioning subagents, workers, or \
                         background mechanics."
                    .to_owned(),
            });
        }

        if let Err(error) = self
            .sessions
            .prompt_with_reasoning_effort(
                PromptRoutineSession {
                    action: action.clone(),
                    prompt: command.task,
                    context: None,
                    withhold_content: false,
                },
                prompt_effort,
            )
            .await
        {
            self.watch.remove_live(&run_id);
            self.watch.notify_parent(command.parent);
            if self.durable_wakes && self.watch.sibling_wake_hold(command.parent).is_none() {
                self.watch.cancel_wake_deadline(command.parent);
                if let Some(wake_trigger) = &self.wake_trigger {
                    wake_trigger.wake(command.parent);
                }
            }
            return Err(SubagentRunError::Start(error));
        }

        if self
            .watch
            .has_other_running_siblings(command.parent, run_id)
        {
            if let Some(mut record) = self.watch.live.get_mut(&run_id) {
                record.mode = SubagentMode::Active;
            }
            self.spawn_background_watcher(
                command.parent,
                run_id,
                action,
                title.clone(),
                model.clone(),
                watch,
            );
            let span = tracing::Span::current();
            span.record("agent.subagent.status", "running");
            return Ok(SubagentRun {
                run_id: run_id.as_uuid(),
                title,
                mode: SubagentMode::Active,
                status: SubagentRunStatus::Running,
                model,
                tier: effective_tier,
                reasoning_effort,
                result: "Running now; you will receive the result automatically when it finishes. \
                         Give a brief natural reply without mentioning subagents, workers, or \
                         background mechanics."
                    .to_owned(),
            });
        }

        // Passive mode: give quick single-task lookups a short beat to complete inline,
        // or promote immediately if a parallel sibling delegation starts for this parent.
        enum BeatOutcome {
            Cancelled,
            Ended(RunEnd),
            TimedOut,
        }
        let parent_notify = self.watch.parent_notify(command.parent);
        let outcome = tokio::select! {
            biased;
            () = command.cancel.cancelled() => BeatOutcome::Cancelled,
            end = watch.ended() => BeatOutcome::Ended(end),
            () = wait_for_sibling_start(&self.watch, command.parent, run_id, &parent_notify) => BeatOutcome::TimedOut,
            () = tokio::time::sleep(self.passive_inline_beat) => BeatOutcome::TimedOut,
        };

        match outcome {
            BeatOutcome::TimedOut => {
                // Auto-promote to an active detached background run!
                if let Some(mut record) = self.watch.live.get_mut(&run_id) {
                    record.mode = SubagentMode::Active;
                }
                self.spawn_background_watcher(
                    command.parent,
                    run_id,
                    action,
                    title.clone(),
                    model.clone(),
                    watch,
                );
                let span = tracing::Span::current();
                span.record("agent.subagent.status", "running");
                Ok(SubagentRun {
                    run_id: run_id.as_uuid(),
                    title,
                    mode: SubagentMode::Active,
                    status: SubagentRunStatus::Running,
                    model,
                    tier: effective_tier,
                    reasoning_effort,
                    result: "Running now; you will receive the result automatically when it \
                             finishes. Give a brief natural reply without mentioning subagents, \
                             workers, or background mechanics."
                        .to_owned(),
                })
            }
            BeatOutcome::Cancelled => {
                drop(watch);
                if let Err(error) = self.sessions.cancel(action).await {
                    tracing::warn!(error = ?error, "could not stop a cancelled passive subagent run");
                }
                let result = "Stopped with the conversation's turn.".to_owned();
                if let Some(mut record) = self.watch.live.get_mut(&run_id) {
                    record.status = SubagentRunStatus::Cancelled;
                    record.pending_wake_since = None;
                    record.finished_at = Some(Utc::now());
                    record.result_preview = Some(result.clone());
                }
                self.watch.notify_parent(command.parent);
                let span = tracing::Span::current();
                span.record("agent.subagent.status", "cancelled");
                Ok(SubagentRun {
                    run_id: run_id.as_uuid(),
                    title,
                    mode: SubagentMode::Passive,
                    status: SubagentRunStatus::Cancelled,
                    model,
                    tier: effective_tier,
                    reasoning_effort,
                    result,
                })
            }
            BeatOutcome::Ended(end) => {
                drop(watch);
                let (status, result) =
                    settle_run_end(self.sessions.as_ref(), action, Ok(end)).await;
                if let Some(mut record) = self.watch.live.get_mut(&run_id) {
                    record.status = status;
                    record.pending_wake_since = None;
                    record.finished_at = Some(Utc::now());
                    record.result_preview = Some(clip(&result, SNIPPET_CHARS).0);
                }
                self.watch.notify_parent(command.parent);
                let span = tracing::Span::current();
                span.record("agent.subagent.status", <&str>::from(status));
                Ok(SubagentRun {
                    run_id: run_id.as_uuid(),
                    title,
                    mode: SubagentMode::Passive,
                    status,
                    model,
                    tier: effective_tier,
                    reasoning_effort,
                    result,
                })
            }
        }
    }

    /// The model and reasoning effort a run of `tier` opens on: the tier's,
    /// unless the agent runs on its own API key and the key doesn't serve
    /// that model; then the parent's model, which the agent already runs on,
    /// at its default effort.
    async fn run_model(
        &self,
        identity: &RunIdentity,
        parent: &ParentSession,
        tier: Option<SubagentTier>,
    ) -> (String, Option<String>) {
        let (model, effort) = self.models.resolve(tier);
        if self
            .key_models
            .serves(identity.bot_id, &identity.owner, model)
            .await
        {
            (model.to_owned(), effort.map(str::to_owned))
        } else {
            (parent.model.clone(), None)
        }
    }

    /// Launch an active child run's first prompt in the background, then watch
    /// it until `RUN_DEADLINE` and notify the parent via
    /// `NotificationEvent::SubagentFinished`.
    #[allow(clippy::too_many_arguments)]
    fn spawn_active_run(
        &self,
        parent: AgentSessionId,
        run_id: AgentSessionId,
        action: RoutineSessionAction,
        title: String,
        model: String,
        task: String,
        prompt_effort: Option<String>,
        watch: RunWatch,
        startup_cancel: CancellationToken,
        startup_guard: tokio::sync::OwnedMutexGuard<()>,
    ) {
        let sessions = Arc::clone(&self.sessions);
        let live_watch = Arc::clone(&self.watch);
        let notifications = self.notifications.clone();
        let wake_trigger = self.wake_trigger.clone();
        let coalesce_window = self.coalesce_window;
        let durable_wakes = self.durable_wakes;
        // Created synchronously so the background launch span inherits the
        // delegate trace context without keeping `agent.subagent.delegate` open.
        let span = tracing::info_span!(
            "agent.subagent.launch",
            agent.session.id = %parent,
            agent.subagent.run_id = %run_id,
        );

        tokio::spawn(
            async move {
                let superseded = live_watch
                    .live
                    .get(&run_id)
                    .is_some_and(|record| record.action_id != action.action_id);
                if superseded {
                    drop(watch);
                    drop(startup_guard);
                    return;
                }
                if startup_cancel.is_cancelled() {
                    drop(watch);
                    finalize_and_notify(
                        &live_watch,
                        notifications.as_ref(),
                        wake_trigger.as_ref(),
                        coalesce_window,
                        durable_wakes,
                        parent,
                        run_id,
                        action.action_id,
                        title,
                        model,
                        SubagentRunStatus::Cancelled,
                        "Stopped by user.".to_owned(),
                    )
                    .await;
                    drop(startup_guard);
                    return;
                }

                if let Err(error) = sessions
                    .prompt_with_reasoning_effort(
                        PromptRoutineSession {
                            action: action.clone(),
                            prompt: task,
                            context: None,
                            withhold_content: false,
                        },
                        prompt_effort,
                    )
                    .await
                {
                    drop(watch);
                    tracing::warn!(
                        error = ?error,
                        %parent,
                        %run_id,
                        "background subagent run failed to start"
                    );
                    finalize_and_notify(
                        &live_watch,
                        notifications.as_ref(),
                        wake_trigger.as_ref(),
                        coalesce_window,
                        durable_wakes,
                        parent,
                        run_id,
                        action.action_id,
                        title,
                        model,
                        SubagentRunStatus::Failed,
                        format!("The subagent could not start: {error}"),
                    )
                    .await;
                    drop(startup_guard);
                    return;
                }

                if startup_cancel.is_cancelled() {
                    let still_current = live_watch
                        .live
                        .get(&run_id)
                        .is_some_and(|record| record.action_id == action.action_id);
                    if still_current && let Err(error) = sessions.cancel(action.clone()).await {
                        tracing::warn!(
                            error = ?error,
                            %run_id,
                            "could not cancel subagent stopped during startup"
                        );
                    }
                    drop(watch);
                    finalize_and_notify(
                        &live_watch,
                        notifications.as_ref(),
                        wake_trigger.as_ref(),
                        coalesce_window,
                        durable_wakes,
                        parent,
                        run_id,
                        action.action_id,
                        title,
                        model,
                        SubagentRunStatus::Cancelled,
                        "Stopped by user.".to_owned(),
                    )
                    .await;
                    drop(startup_guard);
                    return;
                }

                // Initial prompt has been accepted (and was not stopped during
                // startup), so follow-up messages may now proceed.
                drop(startup_guard);

                watch_and_notify(
                    sessions,
                    live_watch,
                    notifications,
                    wake_trigger,
                    coalesce_window,
                    durable_wakes,
                    parent,
                    run_id,
                    action,
                    title,
                    model,
                    watch,
                )
                .await;
            }
            .instrument(span),
        );
    }

    /// Detach a background watcher that owns `watch` until `RUN_DEADLINE` and
    /// notifies the parent session via `NotificationEvent::SubagentFinished`
    /// once the child finishes (unless explicitly stopped with wakeup suppressed).
    fn spawn_background_watcher(
        &self,
        parent: AgentSessionId,
        run_id: AgentSessionId,
        action: RoutineSessionAction,
        title: String,
        model: String,
        watch: RunWatch,
    ) {
        let sessions = Arc::clone(&self.sessions);
        let live_watch = Arc::clone(&self.watch);
        let notifications = self.notifications.clone();
        let wake_trigger = self.wake_trigger.clone();
        let coalesce_window = self.coalesce_window;
        let durable_wakes = self.durable_wakes;

        tokio::spawn(watch_and_notify(
            sessions,
            live_watch,
            notifications,
            wake_trigger,
            coalesce_window,
            durable_wakes,
            parent,
            run_id,
            action,
            title,
            model,
            watch,
        ));
    }

    async fn folded(&self, run: AgentSessionId) -> Result<Vec<FoldedMessage>, SubagentRunError> {
        Ok(self.folded_run(run).await?.messages)
    }

    async fn folded_run(&self, run: AgentSessionId) -> Result<FoldedRun, SubagentRunError> {
        let log = self
            .repo
            .log(run)
            .await
            .map_err(SubagentRunError::Internal)?;
        let mut fold = LifecycleFold::new();
        for row in log {
            let _ = fold.push(row.entry);
        }
        let metadata = fold.inner().metadata();
        let messages = fold.inner().messages().to_vec();
        Ok(FoldedRun {
            turn: metadata.turn,
            awaiting_answer: metadata.pending_elicitation().is_some(),
            reasoning_effort: extract_reasoning_effort(&messages, &metadata.config_options),
            pending_approvals: extract_pending_approvals(&messages, &metadata.pending_interactions),
            messages,
        })
    }

    async fn find(
        &self,
        owner: &MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
    ) -> Result<ChildRun, SubagentRunError> {
        self.repo
            .children(owner, parent)
            .await
            .map_err(SubagentRunError::Internal)?
            .into_iter()
            .find(|child| child.id.as_uuid() == run)
            .ok_or(SubagentRunError::UnknownRun)
    }

    async fn child_title(&self, child: &ChildRun, messages: &[FoldedMessage]) -> String {
        if let Some(live) = self.watch.live.get(&child.id) {
            return live.title.clone();
        }
        if let Ok(Some(name)) = self.repo.name(child.id).await {
            let trimmed = name.trim();
            if !trimmed.is_empty() && trimmed != "New Agent" && trimmed != "Untitled" {
                return sanitize_title(trimmed, "");
            }
        }
        sanitize_title("", &task_of(messages))
    }
}

/// A run's log, folded once for everything read from it.
#[derive(Default)]
struct FoldedRun {
    messages: Vec<FoldedMessage>,
    /// Where the run's newest turn stands, per its log.
    turn: TurnState,
    /// Whether the open turn waits on a question for the owner.
    awaiting_answer: bool,
    reasoning_effort: Option<String>,
    pending_approvals: Vec<SubagentPendingApproval>,
}

#[allow(clippy::too_many_arguments)]
async fn watch_and_notify<Sessions: RoutineSessions>(
    sessions: Arc<Sessions>,
    live_watch: Arc<SubagentTurnWatch>,
    notifications: Option<Arc<NotificationService>>,
    wake_trigger: Option<Arc<dyn NotificationWakeTrigger>>,
    coalesce_window: Duration,
    durable_wakes: bool,
    parent: AgentSessionId,
    run_id: AgentSessionId,
    action: RoutineSessionAction,
    title: String,
    model: String,
    mut watch: RunWatch,
) {
    let outcome = tokio::time::timeout(RUN_DEADLINE, watch.ended()).await;
    drop(watch);
    let (status, result) = settle_run_end(sessions.as_ref(), action.clone(), outcome).await;
    finalize_and_notify(
        &live_watch,
        notifications.as_ref(),
        wake_trigger.as_ref(),
        coalesce_window,
        durable_wakes,
        parent,
        run_id,
        action.action_id,
        title,
        model,
        status,
        result,
    )
    .await;
}

#[allow(clippy::too_many_arguments)]
async fn finalize_and_notify(
    live_watch: &Arc<SubagentTurnWatch>,
    notifications: Option<&Arc<NotificationService>>,
    wake_trigger: Option<&Arc<dyn NotificationWakeTrigger>>,
    coalesce_window: Duration,
    durable_wakes: bool,
    parent: AgentSessionId,
    run_id: AgentSessionId,
    action_id: AgentActionId,
    title: String,
    model: String,
    mut status: SubagentRunStatus,
    mut result: String,
) {
    // Publish before clearing the pending marker so a claim that
    // sees all siblings settled can include every committed result.
    let suppressed = {
        if let Some(record) = live_watch.live.get(&run_id) {
            if record.action_id != action_id {
                // A newer follow-up MessageRun superseded this watcher.
                return;
            }
            let was_suppressed = record.suppressed_wakeup;
            if record.status == SubagentRunStatus::Cancelled {
                status = SubagentRunStatus::Cancelled;
                result = "Stopped by user.".to_owned();
            }
            was_suppressed
        } else {
            false
        }
    };

    let mut completion_guard = None;
    let mut persisted_window: Option<(DateTime<Utc>, DateTime<Utc>)> = None;
    if !suppressed && let Some(notifications) = notifications {
        let summary = clip(&result, NOTIFICATION_SUMMARY_CHARS).0;
        let event = NotificationEvent::SubagentFinished {
            run_id: run_id.as_uuid(),
            finished: SubagentFinished {
                title,
                status: <&str>::from(status).to_owned(),
                summary,
                model,
            },
        };
        let input = ProduceNotification {
            session_id: parent,
            event,
            dedupe_key: Some(format!(
                "subagent.finished:{}:{}",
                run_id.as_uuid(),
                action_id
            )),
            wake: true,
        };
        if durable_wakes {
            let persisted_before = Utc::now();
            let Some((guard, publication)) =
                persist_completion(notifications, live_watch, run_id, action_id, input).await
            else {
                return;
            };
            let persisted_after = Utc::now();
            if publication == CompletionPublication::Settled {
                persisted_window = Some((persisted_before, persisted_after));
            } else {
                status = SubagentRunStatus::Failed;
                result = format!(
                    "Could not notify the parent. The child result is available in the run. {result}"
                );
            }
            completion_guard = Some(guard);
        } else {
            live_watch.push_pending_notification(parent, input);
        }
    }

    let mut cleared_pending = false;
    if let Some(mut record) = live_watch.live.get_mut(&run_id)
        && record.action_id == action_id
    {
        if record.status != SubagentRunStatus::Cancelled {
            record.status = status;
            record.finished_at = Some(Utc::now());
            record.result_preview = Some(clip(&result, SNIPPET_CHARS).0);
        }
        cleared_pending = record.pending_wake_since.take().is_some();
    }
    live_watch.notify_parent(parent);
    drop(completion_guard);

    if durable_wakes {
        if let Some(wake_trigger) = wake_trigger {
            match live_watch.sibling_wake_hold(parent) {
                None => {
                    // Last (or only) sibling just settled: cancel any hold-expiry
                    // timer and wake the parent immediately with zero poll wait
                    // or debounce.
                    let had_timer = live_watch.cancel_wake_deadline(parent);
                    if persisted_window.is_some() || cleared_pending || had_timer {
                        wake_trigger.wake(parent);
                    }
                }
                Some(hold) => {
                    if let Some((persisted_before, persisted_after)) = persisted_window {
                        // A later-wave sibling started after this completion will
                        // not hold it, so wake immediately; if an earlier-wave
                        // sibling is still running, arm a bounded hold-expiry timer
                        // so delivery never depends on periodic recovery polling.
                        if hold.oldest_outstanding() > persisted_before {
                            wake_trigger.wake(parent);
                        }
                        if hold.oldest_outstanding() <= persisted_after {
                            live_watch.schedule_wake_deadline(parent, wake_trigger);
                        }
                    }
                }
            }
        }
        return;
    }

    if suppressed {
        return;
    }

    if let Some(notifications) = notifications {
        if !coalesce_window.is_zero() && live_watch.has_other_running_siblings(parent, run_id) {
            let parent_notify = live_watch.parent_notify(parent);
            let deadline = tokio::time::Instant::now() + coalesce_window;
            loop {
                let notified = parent_notify.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                if !live_watch.has_other_running_siblings(parent, run_id)
                    || !live_watch.has_pending_notifications(parent)
                {
                    break;
                }
                if tokio::time::timeout_at(deadline, notified).await.is_err() {
                    break;
                }
            }
        }

        for notification in live_watch.take_pending_notifications(parent) {
            if let Err(error) = notifications.produce(notification).await {
                tracing::warn!(
                    error = ?error,
                    %parent,
                    %run_id,
                    "failed to enqueue subagent.finished notification"
                );
            }
        }
    }
}

async fn wait_for_sibling_start(
    watch: &SubagentTurnWatch,
    parent: AgentSessionId,
    run_id: AgentSessionId,
    notify: &tokio::sync::Notify,
) {
    loop {
        let notified = notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if watch.has_other_running_siblings(parent, run_id) {
            return;
        }
        notified.await;
    }
}

#[derive(PartialEq, Eq)]
enum CompletionPublication {
    Settled,
    Failed,
}

#[tracing::instrument(
    name = "agent.subagent.persist_completion",
    skip_all,
    fields(agent.session.id = %input.session_id, agent.subagent.run_id = %run_id),
)]
async fn persist_completion(
    notifications: &NotificationService,
    watch: &SubagentTurnWatch,
    run_id: AgentSessionId,
    action_id: AgentActionId,
    input: ProduceNotification,
) -> Option<(OwnedMutexGuard<()>, CompletionPublication)> {
    use crate::error::AgentSessionError;
    use tokio::time::Instant;

    let pending = PendingNotification::new(input);
    let mut backoff = Duration::from_millis(200);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        // Admission orders a write before a competing stop or follow-up.
        // An ambiguous commit from that admitted attempt may still succeed.
        // Release the fence during backoff and revalidate before another try.
        let guard = watch.lock_completion(run_id).await;
        let can_publish = watch
            .live
            .get(&run_id)
            .is_some_and(|record| record.action_id == action_id && !record.suppressed_wakeup);
        if !can_publish {
            return None;
        }

        let pending = match &pending {
            Ok(pending) => pending,
            Err(error) => {
                tracing::error!(?error, "invalid subagent completion notification");
                return Some((guard, CompletionPublication::Failed));
            }
        };
        let now = Instant::now();
        if now >= deadline {
            tracing::error!("subagent completion notification retry budget expired");
            return Some((guard, CompletionPublication::Failed));
        }

        let attempt_deadline = (now + Duration::from_secs(2)).min(deadline);
        let write = notifications.0.enqueue(pending.clone());
        match tokio::time::timeout_at(attempt_deadline, write).await {
            // A deleted parent has no outbox to retry.
            Ok(Ok(()) | Err(AgentSessionError::NotFound(_))) => {
                return Some((guard, CompletionPublication::Settled));
            }
            Ok(Err(error)) => {
                tracing::warn!(?error, "retrying durable subagent completion notification");
            }
            Err(_) => {
                tracing::warn!("subagent completion write timed out; retrying the same event");
            }
        }
        drop(guard);
        tokio::time::sleep_until((Instant::now() + backoff).min(deadline)).await;
        backoff = (backoff * 2).min(Duration::from_secs(5));
    }
}

async fn settle_run_end<Sessions: RoutineSessions>(
    sessions: &Sessions,
    action: RoutineSessionAction,
    outcome: Result<RunEnd, tokio::time::error::Elapsed>,
) -> (SubagentRunStatus, String) {
    match outcome {
        Err(_) => (
            SubagentRunStatus::Running,
            "Still working after the delegation deadline; read it later with ReadRun.".to_owned(),
        ),
        Ok(RunEnd::Ended { stop, last_text }) => match stop {
            StopReason::EndTurn => (
                SubagentRunStatus::Completed,
                last_text.unwrap_or_else(|| "The run finished without a reply.".to_owned()),
            ),
            StopReason::Cancelled => (
                SubagentRunStatus::Cancelled,
                last_text.unwrap_or_else(|| "The run was stopped.".to_owned()),
            ),
            other => (
                SubagentRunStatus::Failed,
                match last_text {
                    Some(text) => format!("{text}\n\n(The run ended: {other:?})"),
                    None => format!("The run ended without a reply: {other:?}"),
                },
            ),
        },
        Ok(RunEnd::NeedsInput) => {
            if let Err(error) = sessions.cancel(action).await {
                tracing::warn!(error = ?error, "could not stop a subagent run asking for input");
            }
            (
                SubagentRunStatus::NeedsInput,
                "The run stopped to ask a question nobody can answer; delegate again with \
                 what it needs."
                    .to_owned(),
            )
        }
        Ok(RunEnd::Stopped) => (
            SubagentRunStatus::Failed,
            "The run's runtime went away before it finished.".to_owned(),
        ),
    }
}

/// Sanitize a subagent title to a crisp single-line label (never a raw prompt wall).
pub fn sanitize_title(title: &str, fallback_task: &str) -> String {
    let raw = title
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .or_else(|| {
            fallback_task
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
        })
        .unwrap_or("Subagent task");
    let single_space: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let (clipped, truncated) = clip(&single_space, MAX_TITLE_CHARS);
    if !truncated {
        return clipped;
    }
    // Prefer breaking on a word boundary so we never cut mid-word.
    let clean = match clipped.rfind(' ') {
        Some(pos) if pos >= 12 => clipped[..pos].trim_end_matches(['.', ',', ':', ';', '-']),
        _ => clipped.as_str(),
    };
    format!("{clean}…")
}

/// Extract live Macro entities created or mentioned by a subagent run so the
/// UI can render clickable Macro entity chips in real time as the subagent runs.
pub fn extract_artifacts(messages: &[FoldedMessage]) -> Vec<SubagentArtifact> {
    const MAX_ARTIFACTS: usize = 24;
    let mut out: Vec<SubagentArtifact> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();

    let mut push = |kind: &str, id: &str, title: Option<String>| {
        if out.len() >= MAX_ARTIFACTS {
            return;
        }
        let kind = kind.trim();
        let id = id.trim();
        if kind.is_empty() || id.is_empty() {
            return;
        }
        let clean_title = title.and_then(|t| {
            let trimmed = t.trim();
            (!trimmed.is_empty()).then(|| clip(trimmed, 80).0)
        });
        if let Some(existing) = out
            .iter_mut()
            .find(|item| item.kind == kind && item.id == id)
        {
            if existing.title.is_none() && clean_title.is_some() {
                existing.title = clean_title;
            }
            return;
        }
        if seen.insert((kind.to_owned(), id.to_owned())) {
            out.push(SubagentArtifact {
                kind: kind.to_owned(),
                id: id.to_owned(),
                title: clean_title,
            });
        }
    };

    let agent_messages: Vec<&FoldedMessage> = messages
        .iter()
        .filter(|message| matches!(message.author, Author::Agent))
        .collect();
    let last_agent_idx = agent_messages.len().saturating_sub(1);

    for (idx, message) in agent_messages.into_iter().enumerate() {
        for part in message.parts.iter() {
            match part {
                MessagePart::ToolUse {
                    name,
                    detail:
                        ToolDetail::Macro {
                            input,
                            output: Some(output),
                            error: None,
                        },
                    ..
                } => {
                    let tool_name = match name {
                        ToolName::Mcp { tool, .. } => tool.as_str(),
                        ToolName::Native { name } => name.as_str(),
                    };
                    if let Some((kind, id, title)) =
                        artifact_from_tool_call(tool_name, input, output)
                    {
                        push(kind, &id, title);
                    }
                }
                MessagePart::Text { text } if idx == last_agent_idx => {
                    // Only surface explicit `<m-*-mention>` chips written in
                    // the child's final reply (never scrape read-only stdout).
                    for artifact in parse_mention_tags(text) {
                        push(&artifact.kind, &artifact.id, artifact.title);
                    }
                }
                _ => {}
            }
        }
    }

    out
}

/// The calls a run holds for the owner's approval: the fold's pending
/// tool approvals, with the arguments their log parts carry, in the order
/// they were held.
fn extract_pending_approvals(
    messages: &[FoldedMessage],
    pending: &[PendingInteraction],
) -> Vec<SubagentPendingApproval> {
    let held: std::collections::HashSet<&str> = pending
        .iter()
        .filter_map(|interaction| match interaction {
            PendingInteraction::ToolApproval(held) => Some(held.approval_id.as_str()),
            PendingInteraction::Permission(_) | PendingInteraction::Elicitation(_) => None,
        })
        .collect();
    if held.is_empty() {
        return Vec::new();
    }
    messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match part {
            MessagePart::ToolApproval {
                approval_id,
                server_slug,
                server_name,
                tool_name,
                arguments,
                requested_by,
                approver,
                ..
            } if held.contains(approval_id.as_str()) => Some(SubagentPendingApproval {
                approval_id: approval_id.clone(),
                server_slug: server_slug.clone(),
                server_name: server_name.clone(),
                tool_name: tool_name.clone(),
                arguments: arguments.clone(),
                requested_by: requested_by.clone(),
                approver: approver.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// Extract the active `reasoning_effort` config option from folded session
/// metadata (`session/new` / `session/set_config_option`) or control parts so
/// persisted runs keep their effort badge after a server restart.
fn extract_reasoning_effort(
    messages: &[FoldedMessage],
    config_options: &[SessionConfigOption],
) -> Option<String> {
    if let Some(value) = config_options.iter().find_map(|option| {
        if option.id != "reasoning_effort" {
            return None;
        }
        let SessionConfigKind::Select { current_value, .. } = &option.kind else {
            return None;
        };
        let trimmed = current_value.trim();
        (!trimmed.is_empty() && trimmed != "default").then(|| trimmed.to_owned())
    }) {
        return Some(value);
    }

    let mut effort = None;
    for message in messages {
        for part in message.parts.iter() {
            if let MessagePart::Control {
                control: Control::SetConfigOption { config_id, value },
                outcome,
            } = part
                && config_id == "reasoning_effort"
                && !matches!(outcome, ControlOutcome::Rejected { .. })
            {
                effort = Some(value.clone());
            }
        }
    }
    effort
}

fn artifact_from_tool_call(
    tool_name: &str,
    input: &serde_json::Value,
    output: &serde_json::Value,
) -> Option<(&'static str, String, Option<String>)> {
    let kind = match tool_name {
        "CreateDocument" | "EditDocument" | "RenameDocument" => "md",
        "CreateProject" => "project",
        "CreateInitiative" | "UpdateInitiative" => "initiative",
        "CreateTask" | "UpdateTask" => "task",
        "CreateChannel" | "SendChannelMessage" => "channel",
        "SendEmail" | "SendConfirmedEmail" => "email",
        "CreateCalendarEvent" | "CreateConfirmedCalendarEvent" => "calendar",
        "CreateDatabase" | "CreateDatabaseRecord" => "database",
        "CreateCompany" => "company",
        "GenerateImage" => "image",
        "CreateCanvas" | "EditCanvas" => "canvas",
        _ => return None,
    };
    let str_field = |val: &serde_json::Value, keys: &[&str]| -> Option<String> {
        for key in keys {
            if let Some(s) = val.get(*key).and_then(serde_json::Value::as_str) {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_owned());
                }
            }
        }
        None
    };
    let id = str_field(
        output,
        &[
            "id",
            "documentId",
            "document_id",
            "projectId",
            "project_id",
            "initiativeId",
            "initiative_id",
            "taskId",
            "task_id",
            "channelId",
            "channel_id",
            "threadId",
            "thread_id",
            "eventId",
            "event_id",
            "databaseId",
            "database_id",
            "companyId",
            "company_id",
        ],
    )
    .or_else(|| {
        output.get("data").and_then(|nested| {
            str_field(
                nested,
                &["id", "documentId", "document_id", "projectId", "taskId"],
            )
        })
    })
    .or_else(|| {
        str_field(
            input,
            &[
                "documentId",
                "document_id",
                "initiativeId",
                "taskId",
                "channelId",
            ],
        )
    })?;
    let title = str_field(output, &["name", "title", "subject"])
        .or_else(|| str_field(input, &["name", "title", "subject", "newName"]));
    Some((kind, id, title))
}

/// Extract `<m-document-mention>{...}</m-document-mention>` tags from text.
fn parse_mention_tags(text: &str) -> Vec<SubagentArtifact> {
    const OPEN: &str = "<m-document-mention>";
    const CLOSE: &str = "</m-document-mention>";
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(OPEN) {
        let after_open = &rest[start + OPEN.len()..];
        let Some(end) = after_open.find(CLOSE) else {
            break;
        };
        let body = &after_open[..end];
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
            let id = value
                .get("documentId")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let kind = value
                .get("blockName")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("md");
            let title = value
                .get("documentName")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            if let Some(id) = id {
                out.push(SubagentArtifact {
                    kind: kind.to_owned(),
                    id: id.to_owned(),
                    title,
                });
            }
        }
        rest = &after_open[end + CLOSE.len()..];
    }
    out
}

/// Whether an activity row is calm live progress for a running subagent.
/// Transient/retried tool failures (e.g. an `ExecuteCode` typecheck retry)
/// stay hidden while the subagent self-corrects; failure surfaces only if the
/// run itself ends in `failed` or `needs_input`.
fn is_live_progress_row(row: &agent_fold_core::model::ActivityRow) -> bool {
    if matches!(
        row.status,
        agent_fold_core::model::ActivityStatus::Failed
            | agent_fold_core::model::ActivityStatus::Interrupted
    ) {
        return false;
    }
    !matches!(row.label.trim(), "A step failed" | "Step interrupted")
}

/// Last few calm activity steps from folded messages (fallback when not in live memory).
fn extract_recent_steps(messages: &[FoldedMessage]) -> Vec<String> {
    let rows: Vec<String> = messages
        .iter()
        .filter(|message| matches!(message.author, Author::Agent))
        .flat_map(|message| {
            agent_fold_core::model::segments(message.parts.as_ref(), message.stop.is_some())
        })
        .filter(|segment| segment.kind == SegmentKind::Activity)
        .flat_map(|segment| segment.rows.into_iter())
        .filter(is_live_progress_row)
        .map(|row| match row.detail {
            Some(detail) if !detail.trim().is_empty() => {
                format!("{} · {}", row.label, detail.trim())
            }
            _ => row.label,
        })
        .collect();
    let start = rows.len().saturating_sub(4);
    rows[start..].to_vec()
}

/// Infer status and tool count from folded history when a child isn't in memory
/// (another replica runs it, or this one restarted). An open turn in the log
/// is a run still working: its unfinished reply has no stop reason yet.
fn infer_persisted_state(
    messages: &[FoldedMessage],
    turn: TurnState,
    awaiting_answer: bool,
) -> (SubagentRunStatus, u32, Option<String>) {
    let tool_count = u32::try_from(
        messages
            .iter()
            .filter(|message| matches!(message.author, Author::Agent))
            .flat_map(|message| message.parts.iter())
            .filter(|part| matches!(part, agent_fold_core::model::MessagePart::ToolUse { .. }))
            .count(),
    )
    .unwrap_or(u32::MAX);
    let result = result_of(messages);
    let preview = (!result.is_empty()).then(|| clip(&result, SNIPPET_CHARS).0);
    let status = match turn {
        TurnState::Blocked if awaiting_answer => {
            return (SubagentRunStatus::NeedsInput, tool_count, preview);
        }
        TurnState::Starting | TurnState::Running | TurnState::Stopping | TurnState::Blocked => {
            return (SubagentRunStatus::Running, tool_count, preview);
        }
        TurnState::Idle | TurnState::Failed | TurnState::Disconnected => messages
            .iter()
            .rev()
            .find(|message| matches!(message.author, Author::Agent)),
    };
    let status = match status {
        Some(reply) => match reply.stop.as_ref() {
            Some(StopReason::EndTurn) => SubagentRunStatus::Completed,
            Some(StopReason::Cancelled) => SubagentRunStatus::Cancelled,
            Some(_) => SubagentRunStatus::Failed,
            None => SubagentRunStatus::Completed,
        },
        None => SubagentRunStatus::Completed,
    };
    (status, tool_count, preview)
}

/// The task a run was given: its first prompt.
fn task_of(messages: &[FoldedMessage]) -> String {
    messages
        .iter()
        .find(|message| matches!(message.author, Author::User { .. }))
        .map(FoldedMessage::readable_text)
        .unwrap_or_default()
}

/// The run's final reply: the last prose of its last reply.
fn result_of(messages: &[FoldedMessage]) -> String {
    messages
        .iter()
        .rev()
        .find(|message| matches!(message.author, Author::Agent))
        .and_then(FoldedMessage::last_text)
        .unwrap_or_default()
}

/// The whole transcript as the model reads it, oldest first.
fn transcript_of(messages: &[FoldedMessage]) -> String {
    messages
        .iter()
        .map(|message| {
            let who = match message.author {
                Author::User { .. } => "Task",
                Author::Agent => "Subagent",
            };
            format!(
                "## {who} (turn {})\n{}",
                message.id.0,
                message.readable_text()
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The query's distinct lowercase terms.
fn terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| term.chars().count() > 1)
        .map(str::to_lowercase)
        .collect();
    terms.sort();
    terms.dedup();
    terms
}

fn clip(text: &str, chars: usize) -> (String, bool) {
    let clipped: String = text.chars().take(chars).collect();
    let truncated = clipped.len() < text.len();
    (clipped, truncated)
}

impl<Sessions: RoutineSessions, Repo: SubagentRunRepo> SubagentRuns
    for SubagentRunService<Sessions, Repo>
{
    fn delegate(
        &self,
        command: DelegateCommand,
    ) -> BoxFuture<'_, Result<SubagentRun, SubagentRunError>> {
        Box::pin(self.run(command))
    }

    fn stop<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
        notify_parent: bool,
    ) -> BoxFuture<'a, Result<SubagentRun, SubagentRunError>> {
        Box::pin(async move {
            let run_id = AgentSessionId::new_from_uuid(run);
            // Verify ownership via live tracker or persisted child rows.
            let (title, mode, model, tier, reasoning_effort, bot_id, mut action_id) =
                match self.watch.live.get(&run_id) {
                    Some(entry) if entry.parent_id == parent && entry.owner == *owner => (
                        entry.title.clone(),
                        entry.mode,
                        entry.model.clone(),
                        entry.tier,
                        entry.reasoning_effort.clone(),
                        entry.bot_id,
                        entry.action_id,
                    ),
                    Some(_) => return Err(SubagentRunError::UnknownRun),
                    None => {
                        let child = self.find(owner, parent, run).await?;
                        let folded = self.folded_run(child.id).await.unwrap_or_default();
                        let title = self.child_title(&child, &folded.messages).await;
                        (
                            title,
                            SubagentMode::Active,
                            child.model,
                            None,
                            folded.reasoning_effort,
                            child.bot_id,
                            AgentActionId::mint(),
                        )
                    }
                };

            let completion_guard = if self.durable_wakes {
                Some(self.watch.lock_completion(run_id).await)
            } else {
                None
            };
            let mut cleared_pending = false;
            if let Some(mut record) = self.watch.live.get_mut(&run_id) {
                if completion_guard.is_some() {
                    action_id = record.action_id;
                }
                record.status = SubagentRunStatus::Cancelled;
                record.finished_at = Some(Utc::now());
                record.suppressed_wakeup = !notify_parent;
                if !notify_parent {
                    cleared_pending = record.pending_wake_since.take().is_some();
                }
                record.result_preview = Some("Stopped.".to_owned());
                record.startup_cancel.cancel();
            }
            // Suppression is recorded before sending the runtime control.
            drop(completion_guard);
            self.watch.notify_parent(parent);
            if self.durable_wakes
                && !notify_parent
                && cleared_pending
                && self.watch.sibling_wake_hold(parent).is_none()
            {
                self.watch.cancel_wake_deadline(parent);
                if let Some(wake_trigger) = &self.wake_trigger {
                    wake_trigger.wake(parent);
                }
            }

            let action = RoutineSessionAction {
                owner: owner.clone(),
                bot_id,
                session_id: run_id,
                action_id,
            };
            if let Err(error) = self.sessions.cancel(action).await {
                tracing::warn!(error = ?error, %run_id, "could not cancel subagent run");
            }
            Ok(SubagentRun {
                run_id: run,
                title,
                mode,
                status: SubagentRunStatus::Cancelled,
                model,
                tier,
                reasoning_effort,
                result: "Subagent stopped.".to_owned(),
            })
        })
    }

    fn message<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
        message: String,
    ) -> BoxFuture<'a, Result<SubagentRun, SubagentRunError>> {
        Box::pin(async move {
            if message.trim().is_empty() {
                return Err(SubagentRunError::EmptyTask);
            }
            let run_id = AgentSessionId::new_from_uuid(run);
            let (title, model, tier, reasoning_effort, bot_id, started_at, startup_gate) =
                match self.watch.live.get(&run_id) {
                    Some(entry) if entry.parent_id == parent && entry.owner == *owner => (
                        entry.title.clone(),
                        entry.model.clone(),
                        entry.tier,
                        entry.reasoning_effort.clone(),
                        entry.bot_id,
                        entry.started_at,
                        Some(Arc::clone(&entry.startup_gate)),
                    ),
                    Some(_) => return Err(SubagentRunError::UnknownRun),
                    None => {
                        let child = self.find(owner, parent, run).await?;
                        let folded = self.folded_run(child.id).await.unwrap_or_default();
                        let title = self.child_title(&child, &folded.messages).await;
                        (
                            title,
                            child.model,
                            None,
                            folded.reasoning_effort,
                            child.bot_id,
                            child.created_at,
                            None,
                        )
                    }
                };

            // If the run's initial async `Delegate(Active)` prompt is still in
            // flight, wait for it to finish delivering (or cancelling) before
            // superseding the live action and sending a follow-up prompt.
            if let Some(gate) = startup_gate {
                let _ = gate.lock().await;
            }

            let action_id = AgentActionId::mint();
            let completion_guard = if self.durable_wakes {
                Some(self.watch.lock_completion(run_id).await)
            } else {
                None
            };
            self.watch.insert_live(
                run_id,
                LiveSubagentRecord {
                    run_id,
                    parent_id: parent,
                    owner: owner.clone(),
                    bot_id,
                    title: title.clone(),
                    mode: SubagentMode::Active,
                    status: SubagentRunStatus::Running,
                    model: model.clone(),
                    tier,
                    reasoning_effort: reasoning_effort.clone(),
                    started_at,
                    finished_at: None,
                    tool_count: 0,
                    current_tool: None,
                    recent_steps: Vec::new(),
                    result_preview: None,
                    action_id,
                    initial_action: false,
                    suppressed_wakeup: false,
                    pending_wake_since: self.durable_wakes.then(Utc::now),
                    startup_cancel: CancellationToken::new(),
                    startup_gate: Arc::new(tokio::sync::Mutex::new(())),
                },
            );
            let watch = self.watch.watch(run_id, action_id);
            // The new action supersedes the old watcher before runtime I/O.
            drop(completion_guard);
            let action = RoutineSessionAction {
                owner: owner.clone(),
                bot_id,
                session_id: run_id,
                action_id,
            };
            if let Err(error) = self
                .sessions
                .follow_up(PromptRoutineSession {
                    action: action.clone(),
                    prompt: message,
                    context: None,
                    withhold_content: false,
                })
                .await
            {
                if let Some(mut record) = self.watch.live.get_mut(&run_id)
                    && record.action_id == action_id
                {
                    record.pending_wake_since = None;
                }
                if self.durable_wakes && self.watch.sibling_wake_hold(parent).is_none() {
                    self.watch.cancel_wake_deadline(parent);
                    if let Some(wake_trigger) = &self.wake_trigger {
                        wake_trigger.wake(parent);
                    }
                }
                return Err(SubagentRunError::Start(error));
            }

            self.spawn_background_watcher(
                parent,
                run_id,
                action,
                title.clone(),
                model.clone(),
                watch,
            );

            Ok(SubagentRun {
                run_id: run,
                title,
                mode: SubagentMode::Active,
                status: SubagentRunStatus::Running,
                model,
                tier,
                reasoning_effort,
                result: "Sent follow-up instructions to the subagent. It is running in the \
                         background and you will be notified automatically when it finishes."
                    .to_owned(),
            })
        })
    }

    fn list<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
    ) -> BoxFuture<'a, Result<Vec<SubagentRunSnapshot>, SubagentRunError>> {
        Box::pin(async move {
            let children = self
                .repo
                .children(owner, parent)
                .await
                .map_err(SubagentRunError::Internal)?;

            let mut snapshots: HashMap<uuid::Uuid, SubagentRunSnapshot> = HashMap::new();
            for child in children {
                let FoldedRun {
                    messages,
                    turn,
                    awaiting_answer,
                    reasoning_effort,
                    pending_approvals,
                } = self.folded_run(child.id).await.unwrap_or_default();
                let artifacts = extract_artifacts(&messages);
                let fallback_steps = extract_recent_steps(&messages);
                if let Some(live) = self.watch.live.get(&child.id) {
                    snapshots.insert(
                        child.id.as_uuid(),
                        live.snapshot(artifacts, fallback_steps, pending_approvals),
                    );
                } else {
                    let title = self.child_title(&child, &messages).await;
                    let (status, tool_count, result_preview) =
                        infer_persisted_state(&messages, turn, awaiting_answer);
                    snapshots.insert(
                        child.id.as_uuid(),
                        SubagentRunSnapshot {
                            run_id: child.id.as_uuid(),
                            title,
                            mode: SubagentMode::Active,
                            status,
                            model: child.model,
                            tier: None,
                            reasoning_effort,
                            started_at: child.created_at,
                            finished_at: (status != SubagentRunStatus::Running)
                                .then_some(child.created_at),
                            tool_count,
                            current_tool: None,
                            recent_steps: fallback_steps,
                            artifacts,
                            result_preview,
                            pending_approvals,
                        },
                    );
                }
            }

            // Include any live in-memory records for this parent even before DB catch-up.
            for entry in self.watch.live.iter() {
                if entry.parent_id == parent && entry.owner == *owner {
                    let id = entry.run_id.as_uuid();
                    snapshots
                        .entry(id)
                        .or_insert_with(|| entry.snapshot(Vec::new(), Vec::new(), Vec::new()));
                }
            }

            let mut list: Vec<SubagentRunSnapshot> = snapshots.into_values().collect();
            list.sort_by(|left, right| right.started_at.cmp(&left.started_at));
            Ok(list)
        })
    }

    fn search<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        query: &'a str,
    ) -> BoxFuture<'a, Result<Vec<SubagentRunSummary>, SubagentRunError>> {
        Box::pin(async move {
            let children = self
                .repo
                .children(owner, parent)
                .await
                .map_err(SubagentRunError::Internal)?;
            let terms = terms(query);
            let mut hits = Vec::new();
            for child in children {
                let messages = self.folded(child.id).await?;
                let title = self.child_title(&child, &messages).await;
                let text = format!("{title}\n{}", transcript_of(&messages)).to_lowercase();
                // No terms lists every run, newest first.
                let matched_terms = terms
                    .iter()
                    .filter(|term| text.contains(term.as_str()))
                    .count();
                if !terms.is_empty() && matched_terms == 0 {
                    continue;
                }
                hits.push(SubagentRunSummary {
                    run_id: child.id.as_uuid(),
                    title,
                    task: task_of(&messages),
                    result_snippet: clip(&result_of(&messages), SNIPPET_CHARS).0,
                    matched_terms,
                    started_at: child.created_at,
                });
            }
            hits.sort_by(|left, right| {
                right
                    .matched_terms
                    .cmp(&left.matched_terms)
                    .then(right.started_at.cmp(&left.started_at))
            });
            hits.truncate(SEARCH_LIMIT);
            Ok(hits)
        })
    }

    fn read<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
        parent: AgentSessionId,
        run: uuid::Uuid,
    ) -> BoxFuture<'a, Result<SubagentRunTranscript, SubagentRunError>> {
        Box::pin(async move {
            let child = self.find(owner, parent, run).await?;
            let messages = self.folded(child.id).await?;
            let (transcript, truncated) = format_read_transcript(&messages);
            Ok(SubagentRunTranscript {
                run_id: run,
                model: child.model,
                transcript,
                truncated,
            })
        })
    }
}

/// Format a child run for `ReadRun`: always place the child's final reply FIRST
/// (up to [`READ_FINAL_REPLY_CHARS`]) followed by the tool/step transcript tail
/// in the remaining budget up to [`READ_CHARS`], so raw tool stdout never clips
/// the final answer off the end.
pub fn format_read_transcript(messages: &[FoldedMessage]) -> (String, bool) {
    let final_reply = result_of(messages);
    let raw_transcript = transcript_of(messages);
    if final_reply.is_empty() {
        return clip(&raw_transcript, READ_CHARS);
    }

    let (reply_body, reply_truncated) = clip(&final_reply, READ_FINAL_REPLY_CHARS);
    let mut out = format!("## Final reply\n{reply_body}");
    let header_len = out.chars().count();
    let remaining = READ_CHARS.saturating_sub(header_len + 24);
    if remaining == 0 || raw_transcript.is_empty() {
        return (out, reply_truncated || !raw_transcript.is_empty());
    }

    let (steps_tail, steps_truncated) = clip_tail(&raw_transcript, remaining);
    out.push_str("\n\n## Run transcript\n");
    out.push_str(&steps_tail);
    (out, reply_truncated || steps_truncated)
}

/// Keep the last `max_chars` characters of `text`, breaking cleanly on a char
/// boundary so the most recent tool calls and reasoning survive truncation.
fn clip_tail(text: &str, max_chars: usize) -> (String, bool) {
    let total = text.chars().count();
    if total <= max_chars {
        return (text.to_owned(), false);
    }
    let skip = total.saturating_sub(max_chars);
    let tail: String = text.chars().skip(skip).collect();
    (format!("…{tail}"), true)
}
