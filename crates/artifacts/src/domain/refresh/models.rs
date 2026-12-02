//! Routine grants, what a routine looks like to its approver, and what a
//! page and the Access tab are told.

use chrono::{DateTime, TimeDelta, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::models::RefreshDeclaration;
use crate::domain::shared_reads::models::Person;

/// The fixed configuration of an approved refresh, stored with its grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshConfig {
    /// The shortest time between runs, in seconds.
    pub gap_seconds: u32,
    /// The routine's configuration revision the owner approved.
    pub revision: i64,
}

impl RefreshConfig {
    /// The gap as a duration.
    pub fn gap(&self) -> TimeDelta {
        TimeDelta::seconds(i64::from(self.gap_seconds))
    }
}

/// A live approval of one routine a page may ask to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineGrant {
    /// The grant.
    pub id: Uuid,
    /// The artifact document.
    pub document_id: String,
    /// The name the page asks for.
    pub name: String,
    /// The routine approved.
    pub routine_id: Uuid,
    /// Fixed at approval.
    pub config: RefreshConfig,
    /// Who it runs as: the owner who approved it.
    pub approved_by: MacroUserIdStr<'static>,
    /// The approver's team at approval.
    pub team_id: Option<Uuid>,
    /// When.
    pub approved_at: DateTime<Utc>,
}

impl RoutineGrant {
    /// Whether the grant serves exactly what `declared` asks for.
    pub fn serves(&self, declared: &RefreshDeclaration) -> bool {
        self.routine_id == declared.routine && self.config.gap_seconds == declared.gap_seconds
    }
}

/// Why a routine grant stopped. Stored with the revoked row as its audit
/// trail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutineRevokeReason {
    /// The owner withdrew it.
    Revoked,
    /// The owner approved another routine or gap under the same name.
    Replaced,
    /// The approver no longer owns the routine, or it is gone.
    AccessLost,
    /// The approver left the team they were on at approval.
    LeftTeam,
}

impl RoutineRevokeReason {
    /// As stored.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Revoked => "revoked",
            Self::Replaced => "replaced",
            Self::AccessLost => "access_lost",
            Self::LeftTeam => "left_team",
        }
    }
}

/// A routine as its owner can see it, read when it is approved or run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineFacts {
    /// Its name.
    pub name: String,
    /// Its owner, when a person owns it.
    pub owner: Option<MacroUserIdStr<'static>>,
    /// Whether it runs on its own triggers; a page's request needs it too.
    pub enabled: bool,
    /// Its configuration revision.
    pub revision: i64,
    /// The apps it lists, by display name.
    pub apps: Vec<String>,
    /// Whether a step hands the run to a model, which costs a model call.
    pub has_agent_step: bool,
    /// When its latest run started, finished or not.
    pub last_started_at: Option<DateTime<Utc>>,
    /// Whether a run is in progress.
    pub running: bool,
}

/// Why a routine run was not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RunRefusal {
    /// The owner's AI allowance is spent.
    AllowanceExhausted,
    /// An app the routine lists is not connected for its owner.
    AppsNotConnected,
    /// The scheduler is unavailable; try again later.
    Unavailable,
}

/// What asking the scheduler for a run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStart {
    /// A run started.
    Started,
    /// A run was already in progress.
    AlreadyRunning,
    /// No run started.
    Refused(RunRefusal),
}

/// What a page's request did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RefreshOutcome {
    /// The routine ran within the gap; nothing started.
    Fresh,
    /// A run started.
    Started,
    /// A run was already in progress; the page waits for it.
    Running,
}

/// A page's answer: what happened, and when the routine last ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefreshAnswer {
    /// What the request did.
    pub outcome: RefreshOutcome,
    /// When the routine's latest run started, before this request.
    pub last_run_at: Option<DateTime<Utc>>,
}

/// Where a routine run stands, for a page waiting on one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefreshRunStatus {
    /// When the routine's latest run started.
    pub last_run_at: Option<DateTime<Utc>>,
    /// Whether a run is in progress.
    pub running: bool,
}

/// Why an approved refresh does not run now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RefreshStop {
    /// The routine is paused.
    Paused,
    /// The routine changed since the owner approved it.
    RoutineChanged,
    /// The routine is gone, or the approver no longer owns it or the
    /// artifact.
    RoutineUnavailable,
}

/// Where a refresh stands, for the Access tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RefreshStatus {
    /// Approved, serving what the current version declares, and runnable.
    Approved,
    /// Declared and never approved: a page's request runs nothing.
    Waiting,
    /// Approved, but the current version declares another routine or gap,
    /// which waits while the approved one keeps serving.
    Changed,
    /// Approved and still serving, but the current version no longer
    /// declares it.
    Undeclared,
    /// Approved, but the routine changed since; it runs nothing until the
    /// owner approves it again.
    RoutineChanged,
    /// Approved, but the routine is paused.
    Paused,
    /// Approved, but the routine is gone or no longer the approver's.
    RoutineUnavailable,
}

/// One refresh as the Access tab lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshState {
    /// The name the page asks for.
    pub name: String,
    /// Where it stands.
    pub status: RefreshStatus,
    /// What the current version declares.
    pub declared: Option<RefreshDeclaration>,
    /// The live grant, when there is one.
    pub grant: Option<RoutineGrant>,
    /// The served routine's name, as its approver sees it.
    pub routine_name: Option<String>,
    /// When the served routine last ran.
    pub last_run_at: Option<DateTime<Utc>>,
}

/// An artifact's refreshes, for its Access tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshOverview {
    /// The recorded owner, the only person who approves.
    pub owner: Option<Person>,
    /// Whether the caller is that owner.
    pub caller_is_owner: bool,
    /// Every refresh the current version declares or a live grant serves.
    pub refreshes: Vec<RefreshState>,
}

/// What the approval dialog shows before the owner agrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshPreview {
    /// The name the page asks for.
    pub name: String,
    /// The declared routine.
    pub routine_id: Uuid,
    /// The declared gap.
    pub gap_seconds: u32,
    /// The routine as the owner sees it.
    pub routine: RoutineFacts,
}
