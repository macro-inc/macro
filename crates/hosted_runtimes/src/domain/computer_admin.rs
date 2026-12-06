//! The `computers` area of the teammates control plane (`POST /internal/admin`):
//! the computers that match a search, one computer's moves, a move to another host, an operator's retry, a
//! running agent teammate's environment handed over again, and a wake of an
//! agent teammate's computer. [`ComputerCommand`] in, [`ComputerOutcome`]
//! out, run by [`ComputerAdmin::run`] over the computer operator
//! ([`ComputerOperations`]), which only a service that drives a fleet has.
//!
//! A write carries the id the operator typed (`confirm`). An agent's user id
//! is an email: it is never a span field, so commands that name one have no
//! target.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

use crate::domain::agent_redelivery::{
    AgentRedeliveries, AgentRedelivery, AgentRedeliveryError, NotRedeliverable, Revocation,
};
use crate::domain::ids::{ComputerId, HostId};
use crate::domain::models::ComputerStatusKind;
use crate::domain::moves::{ComputerMove, MoveStage};
use crate::domain::service::ComputerError;
use crate::domain::setup::SetupTimeline;

#[cfg(test)]
mod test;

/// An agent teammate, by its computer or its account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "by",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum Teammate {
    /// Its computer.
    Computer {
        /// The computer's id.
        computer: ComputerId,
    },
    /// Its account.
    Agent {
        /// Its user id, `macro|<agent email>`.
        user_id: String,
    },
}

impl Teammate {
    /// What the operator typed to name it, which `confirm` must equal.
    pub fn typed(&self) -> String {
        match self {
            Self::Computer { computer } => computer.to_string(),
            Self::Agent { user_id } => user_id.clone(),
        }
    }
}

/// The most computers one `list` returns, and how many it returns unless
/// asked for fewer.
pub const MAX_LISTED_COMPUTERS: u8 = 100;

/// Which computers a `list` returns, newest first; every field narrows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct ComputerSearch {
    /// On this host.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    #[serde(default)]
    pub host: Option<HostId>,
    /// Owned by this team.
    #[serde(default)]
    pub team: Option<uuid::Uuid>,
    /// Running this agent teammate (`macro|<agent email>`).
    #[serde(default)]
    pub agent: Option<String>,
    /// Hibernated (`true`) or awake (`false`).
    #[serde(default)]
    pub hibernated: Option<bool>,
    /// At most this many, up to [`MAX_LISTED_COMPUTERS`] (the default).
    #[serde(default)]
    pub limit: Option<u8>,
}

/// [`ComputerSearch`] as the store runs it: the agent parsed and the limit
/// bounded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputerQuery {
    /// On this host.
    pub host: Option<HostId>,
    /// Owned by this team.
    pub team: Option<uuid::Uuid>,
    /// Running this agent teammate.
    pub agent: Option<MacroUserIdStr<'static>>,
    /// Hibernated or awake.
    pub hibernated: Option<bool>,
    /// At most this many, 1 to [`MAX_LISTED_COMPUTERS`].
    pub limit: u8,
}

impl ComputerSearch {
    fn query(self) -> Result<ComputerQuery, ComputerAdminError> {
        Ok(ComputerQuery {
            host: self.host,
            team: self.team,
            agent: self.agent.map(agent).transpose()?,
            hibernated: self.hibernated,
            limit: self
                .limit
                .unwrap_or(MAX_LISTED_COMPUTERS)
                .clamp(1, MAX_LISTED_COMPUTERS),
        })
    }
}

/// One `computers` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[strum_discriminants(
    name(ComputerCommandKind),
    doc = "Which computers command it is, for spans and tests.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum ComputerCommand {
    /// The computers that match a search, newest first.
    List {
        /// Which.
        search: ComputerSearch,
    },
    /// One computer: where it is, what it runs and its status.
    Show {
        /// The computer.
        computer: ComputerId,
    },
    /// A computer's moves, newest first.
    Moves {
        /// The computer.
        computer: ComputerId,
    },
    /// Start moving a computer to another host; the move pass does the work.
    Move {
        /// The computer.
        computer: ComputerId,
        /// The host it goes to.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        to_host: HostId,
        /// The computer's id as the operator typed it.
        confirm: ComputerId,
    },
    /// Retry a computer that gave up, as the operator: a later give-up
    /// still pages.
    Retry {
        /// The computer.
        computer: ComputerId,
        /// The computer's id as the operator typed it.
        confirm: ComputerId,
    },
    /// Hand a running agent teammate its environment again, issued afresh,
    /// so its guest installs it and restarts the agent.
    Redeliver {
        /// The teammate.
        teammate: Teammate,
        /// The teammate's computer id or user id as the operator typed it.
        confirm: String,
    },
    /// Wake an agent teammate's computer now.
    Wake {
        /// The teammate's user id, `macro|<agent email>`.
        user_id: String,
    },
}

impl ComputerCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> ComputerCommandKind {
        ComputerCommandKind::from(self)
    }

    /// The computer it acts on, for spans; `None` when only an agent's user
    /// id (an email) names it.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::Show { computer }
            | Self::Moves { computer }
            | Self::Move { computer, .. }
            | Self::Retry { computer, .. }
            | Self::Redeliver {
                teammate: Teammate::Computer { computer },
                ..
            } => Some(computer.to_string()),
            Self::Redeliver {
                teammate: Teammate::Agent { .. },
                ..
            }
            | Self::List { .. }
            | Self::Wake { .. } => None,
        }
    }
}

/// One computer as the operator sees it: ids, versions and states only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct ComputerFacts {
    /// The computer.
    pub id: ComputerId,
    /// The team that owns it.
    pub team_id: uuid::Uuid,
    /// The host it is on; `None` for a row that needs repair and names none.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    pub host: Option<HostId>,
    /// Its status as its team sees it (`needs_attention` for a row that needs
    /// repair).
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub status: ComputerStatusKind,
    /// The image its guest was created from.
    pub image: Option<String>,
    /// The teammate runtime release it runs, when what it runs is a release.
    pub runtime_version: Option<String>,
    /// The source commit of the runtime bundle it runs; `None` when that is
    /// unknown (a new image, before its guest installs one).
    pub runtime_bundle: Option<String>,
    /// Its guest's enrollment generation; `None` for a computer that needs
    /// attention, whose row records none.
    #[cfg_attr(feature = "schema", schema(value_type = Option<u32>))]
    pub enrollment_generation: Option<crate::domain::enrollment::EnrollmentGeneration>,
    /// Whether relief hibernated it.
    pub hibernated: bool,
    /// When macrod first connected.
    pub enrolled_at: Option<DateTime<Utc>>,
    /// When it was reserved; `None` for a computer that needs attention,
    /// whose row is not read past its ids.
    pub created_at: Option<DateTime<Utc>>,
    /// Its first setup's milestones, when they were recorded.
    pub setup: Option<SetupTimeline>,
}

/// A move as the operator sees it: never its ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MoveState {
    /// The move.
    pub id: String,
    /// The computer.
    pub computer: ComputerId,
    /// Where it was when the move started.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub from_host: HostId,
    /// Where it goes.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub to_host: HostId,
    /// Where the move stands.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub stage: MoveStage,
    /// Copy rounds started.
    pub rounds: u32,
    /// Bytes the last finished round copied.
    pub last_round_bytes: Option<u64>,
    /// Whether the computer ran when the cutover began.
    pub was_running: Option<bool>,
    /// When its host last flipped.
    pub flipped_at: Option<DateTime<Utc>>,
    /// Why the last pass failed, or why the move gave up.
    pub error: Option<String>,
    /// When it started.
    pub created_at: DateTime<Utc>,
}

impl From<ComputerMove> for MoveState {
    fn from(moved: ComputerMove) -> Self {
        Self {
            id: moved.id.to_string(),
            computer: moved.computer_id,
            from_host: moved.from_host,
            to_host: moved.to_host,
            stage: moved.stage,
            rounds: moved.rounds,
            last_round_bytes: moved.last_round_bytes,
            was_running: moved.was_running,
            flipped_at: moved.flipped_at,
            error: moved.error,
            created_at: moved.created_at,
        }
    }
}

/// What waking an agent teammate's computer found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum WakeFound {
    /// No live computer runs this user as its agent.
    NotAComputer,
    /// The computer was not hibernated.
    Awake,
    /// The computer was restored now.
    Woken,
    /// Its host has no room yet; the overcommit pass wakes it once it has.
    Waiting,
}

/// What a [`ComputerCommand`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum ComputerOutcome {
    /// The computers found, newest first (`List`).
    Computers {
        /// Them.
        computers: Vec<ComputerFacts>,
    },
    /// The computer (`Show`).
    Computer {
        /// It.
        computer: ComputerFacts,
    },
    /// The computer's moves, newest first (`Moves`).
    Moves {
        /// The moves.
        moves: Vec<MoveState>,
    },
    /// The move started (`Move`).
    Moving {
        /// The move.
        moving: MoveState,
    },
    /// The computer is being retried (`Retry`).
    Retried {
        /// The computer.
        computer: ComputerId,
        /// Its status now.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        status: ComputerStatusKind,
    },
    /// What a redelivery did (`Redeliver`).
    Redelivered {
        /// The teammate's computer.
        computer: ComputerId,
        /// The enrollment generation it was handed.
        #[cfg_attr(feature = "schema", schema(value_type = u32))]
        generation: crate::domain::enrollment::EnrollmentGeneration,
        /// Whether the guest took the environment.
        delivered: bool,
        /// What becomes of the agent's previous API key.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        revocation: Revocation,
    },
    /// What the wake found (`Wake`).
    Wake {
        /// It.
        found: WakeFound,
    },
}

impl From<AgentRedelivery> for ComputerOutcome {
    fn from(redelivered: AgentRedelivery) -> Self {
        Self::Redelivered {
            computer: redelivered.computer_id,
            generation: redelivered.generation,
            delivered: redelivered.delivered,
            revocation: redelivered.revocation,
        }
    }
}

/// The computer operator, as the `computers` commands use it.
pub trait ComputerOperations: AgentRedeliveries {
    /// The computers `query` matches, newest first, as the operator sees them.
    fn list(
        &self,
        query: &ComputerQuery,
    ) -> impl Future<Output = Result<Vec<ComputerFacts>, ComputerError>> + Send;

    /// `computer` as the operator sees it; `None` when there is none.
    fn show(
        &self,
        computer: ComputerId,
    ) -> impl Future<Output = Result<Option<ComputerFacts>, ComputerError>> + Send;

    /// Start moving `computer` to `to_host`, recorded as started by `by`.
    fn start_move(
        &self,
        computer: ComputerId,
        to_host: HostId,
        by: &str,
    ) -> impl Future<Output = Result<ComputerMove, ComputerError>> + Send;

    /// `computer`'s moves, newest first.
    fn moves_of(
        &self,
        computer: ComputerId,
    ) -> impl Future<Output = Result<Vec<ComputerMove>, ComputerError>> + Send;

    /// Retry `computer`, which gave up, as the operator; its status now.
    fn retry(
        &self,
        computer: ComputerId,
    ) -> impl Future<Output = Result<ComputerStatusKind, ComputerError>> + Send;

    /// Wake the computer that runs `agent`.
    fn wake_agent(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<WakeFound, ComputerError>> + Send;
}

/// Which computers match a search, as the store finds them.
pub trait ComputerSearches: Send + Sync {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The ids of the computers `query` matches, newest first, at most its
    /// limit.
    fn search(
        &self,
        query: &ComputerQuery,
    ) -> impl Future<Output = Result<Vec<ComputerId>, Self::Err>> + Send;
}

/// What each computer runs, as its last applied install or update recorded
/// it.
pub trait ComputerRuntimeVersions: Send + Sync {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// What `computer` runs; `None` when unknown.
    fn running_runtime(
        &self,
        computer: ComputerId,
    ) -> impl Future<
        Output = Result<Option<crate::domain::runtime_update::RunningRuntime>, Self::Err>,
    > + Send;
}

/// Who a move the control plane starts is recorded as: the internal key
/// names no person.
pub const CONTROL_PLANE_CALLER: &str = "control-plane";

/// Why a computers command failed.
#[derive(Debug, thiserror::Error)]
pub enum ComputerAdminError {
    /// The command's `confirm` is not what it acts on. Names nothing: an
    /// agent's user id is an email.
    #[error("not confirmed: type the computer or user id you named exactly")]
    Unconfirmed,
    /// The user id is not a Macro user id.
    #[error("the user id is not a Macro user id")]
    UserId,
    /// This service runs no computers.
    #[error("this service runs no computers")]
    NoFleet,
    /// No such computer or agent.
    #[error("no such computer or agent")]
    NotFound,
    /// The computer can't take its agent now.
    #[error(transparent)]
    NotRedeliverable(NotRedeliverable),
    /// The computer operator refused or failed.
    #[error(transparent)]
    Computer(ComputerError),
}

impl From<ComputerError> for ComputerAdminError {
    fn from(error: ComputerError) -> Self {
        match error {
            ComputerError::NotFound => Self::NotFound,
            error => Self::Computer(error),
        }
    }
}

impl From<AgentRedeliveryError> for ComputerAdminError {
    fn from(error: AgentRedeliveryError) -> Self {
        match error {
            AgentRedeliveryError::NotFound => Self::NotFound,
            AgentRedeliveryError::NotRedeliverable(refusal) => Self::NotRedeliverable(refusal),
            AgentRedeliveryError::Computer(error) => error.into(),
        }
    }
}

/// The computers commands over the computer operator, where this service
/// runs one.
pub struct ComputerAdmin<Operations> {
    operations: Option<Arc<Operations>>,
}

impl<Operations: ComputerOperations> ComputerAdmin<Operations> {
    /// The commands over `operations`; `None` where this service runs no
    /// computers.
    pub fn new(operations: Option<Arc<Operations>>) -> Self {
        Self { operations }
    }

    /// Run one command.
    pub async fn run(
        &self,
        command: ComputerCommand,
    ) -> Result<ComputerOutcome, ComputerAdminError> {
        let operations = self
            .operations
            .as_ref()
            .ok_or(ComputerAdminError::NoFleet)?;
        match command {
            ComputerCommand::List { search } => Ok(ComputerOutcome::Computers {
                computers: operations.list(&search.query()?).await?,
            }),
            ComputerCommand::Show { computer } => Ok(ComputerOutcome::Computer {
                computer: operations
                    .show(computer)
                    .await?
                    .ok_or(ComputerAdminError::NotFound)?,
            }),
            ComputerCommand::Moves { computer } => Ok(ComputerOutcome::Moves {
                moves: operations
                    .moves_of(computer)
                    .await?
                    .into_iter()
                    .map(MoveState::from)
                    .collect(),
            }),
            ComputerCommand::Move {
                computer,
                to_host,
                confirm,
            } => {
                confirmed(&computer.to_string(), &confirm.to_string())?;
                Ok(ComputerOutcome::Moving {
                    moving: operations
                        .start_move(computer, to_host, CONTROL_PLANE_CALLER)
                        .await?
                        .into(),
                })
            }
            ComputerCommand::Retry { computer, confirm } => {
                confirmed(&computer.to_string(), &confirm.to_string())?;
                Ok(ComputerOutcome::Retried {
                    computer,
                    status: operations.retry(computer).await?,
                })
            }
            ComputerCommand::Redeliver { teammate, confirm } => {
                confirmed(&teammate.typed(), &confirm)?;
                let redelivered = match teammate {
                    Teammate::Computer { computer } => operations.redeliver_agent(computer).await?,
                    Teammate::Agent { user_id } => {
                        operations.redeliver_agent_of(&agent(user_id)?).await?
                    }
                };
                Ok(redelivered.into())
            }
            ComputerCommand::Wake { user_id } => Ok(ComputerOutcome::Wake {
                found: operations.wake_agent(&agent(user_id)?).await?,
            }),
        }
    }
}

fn confirmed(typed: &str, confirm: &str) -> Result<(), ComputerAdminError> {
    if typed == confirm {
        Ok(())
    } else {
        Err(ComputerAdminError::Unconfirmed)
    }
}

fn agent(user_id: String) -> Result<MacroUserIdStr<'static>, ComputerAdminError> {
    MacroUserIdStr::try_from(user_id).map_err(|_| ComputerAdminError::UserId)
}
