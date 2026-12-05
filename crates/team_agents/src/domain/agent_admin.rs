//! The `agents` area of the teammates control plane (`POST /internal/admin`):
//! list a team's or an owner's agent teammates, show one, create or remove
//! one on its owner's behalf, and restart one. [`AgentCommand`] in,
//! [`AgentOutcome`] out, run by [`AgentAdmin::run`].
//!
//! An agent's user id carries its name, so nothing here answers or traces
//! one: agents are shown by their telemetry id
//! ([`agent_credentials::telemetry_id`]) and computer, and named by the
//! computer or the user id the operator types.
//!
//! Creation is the invite a team admin sends from Members, sent as its
//! owner through [`AgentInvites`] to the same route and service, never a
//! copy. Removal is the operator path of the same removal an admin runs
//! ([`TeamAgentService::finish_removal`](crate::domain::ports::TeamAgentService::finish_removal)),
//! guarded by what the operator read ([`ExpectedAgent`]); until the
//! provisioning reconciler gives teammates a generation, that is the
//! agent's status and computer. Restart reuses the computer operator's wake
//! and redelivery.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use entity_access::domain::models::{AdminTeamRole, EntityPermission, TeamRole};
use hosted_runtimes::domain::agent_redelivery::{AgentRedeliveryError, Revocation};
use hosted_runtimes::domain::computer_admin::{ComputerFacts, ComputerOperations, WakeFound};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::browser_proxies::BrowserProxyService;
use crate::domain::models::{
    ComputerId, CreateTeamAgent, TeamAgent, TeamAgentError, TeamAgentRecord, TeamAgentStatus,
};
use crate::domain::oversight::{AgentMailboxReader, TeamAgentMailboxSetup};
use crate::domain::ports::{Computers, TeamAgentRepository};
use crate::domain::service::validate;

#[cfg(test)]
mod test;

/// Why an operator removes an agent: a closed set, never free text, since
/// the audit log keeps it forever and free text can carry names.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr, strum::EnumIter,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum RemovalReason {
    /// The owner's or the team's use of it ended.
    SeatEnded,
    /// It misbehaves.
    Misbehaving,
    /// It is removed to be invited again.
    Recreate,
    /// None of these.
    Other,
}

/// Why an operator creates an agent on its owner's behalf: a closed set,
/// like [`RemovalReason`], within the audit log's.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr, strum::EnumIter,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum CreationReason {
    /// It was removed and is invited again.
    Recreate,
    /// None of these.
    Other,
}

/// An agent teammate, by its computer or its account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "by",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AgentRef {
    /// Its computer.
    Computer {
        /// The computer's id.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        computer: ComputerId,
    },
    /// Its account.
    Agent {
        /// Its user id, `macro|<agent address>`.
        user_id: String,
    },
}

impl AgentRef {
    /// What the operator typed to name it, which `confirm` must equal.
    pub fn typed(&self) -> String {
        match self {
            Self::Computer { computer } => computer.to_string(),
            Self::Agent { user_id } => user_id.clone(),
        }
    }
}

/// An agent as the operator read it, for a guarded write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct AgentRead {
    /// Its status.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub status: TeamAgentStatus,
    /// Its computer.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    pub computer: Option<ComputerId>,
}

/// What a write was decided from. The provisioning reconciler adds a
/// generation.
///
/// The check is check-then-act: the agent is read, compared, and then
/// removed through authentication_service, which crosses services and holds
/// no lock between the two. The guard catches a stale read, not a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum ExpectedAgent {
    /// The agent's status and computer, as [`AgentCommand::Show`] answered.
    Read {
        /// What the operator read.
        read: AgentRead,
    },
}

/// One `agents` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[strum_discriminants(
    name(AgentCommandKind),
    doc = "Which agents command it is, for spans and tests.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AgentCommand {
    /// A team's agents, or the agents an owner invited, oldest first.
    List {
        /// Who.
        of: AgentsOf,
    },
    /// One agent: its status, computer, mailbox and browser network.
    Show {
        /// The agent.
        agent: AgentRef,
    },
    /// Remove an agent on its owner's behalf, as removing it in Members
    /// does: its computer, keys, connections, mailbox and repository go,
    /// then its membership and seat. Only while it is still as `expected`.
    /// With `dry_run`, answers what would be released and changes nothing.
    Remove {
        /// The agent.
        agent: AgentRef,
        /// What the operator read.
        expected: ExpectedAgent,
        /// Why, for the audit log.
        reason: RemovalReason,
        /// The agent's computer or user id as the operator typed it.
        confirm: String,
        /// Plan only.
        dry_run: bool,
    },
    /// Create an agent on its owner's behalf, as inviting it in Members
    /// does: the owner's own invite, sent as them, so it joins their team,
    /// counts as theirs and buys its computer on their plan. With
    /// `dry_run`, answers the team it would join and changes nothing.
    Create {
        /// Its owner-to-be: their user id, `macro|<email>`.
        owner: String,
        /// The owner's team as the operator expects it; refused if they
        /// are on another.
        team: Option<Uuid>,
        /// Its display name.
        name: String,
        /// What it is responsible for; empty, it asks its owner.
        #[serde(default)]
        job_description: String,
        /// Why, for the audit log.
        reason: CreationReason,
        /// The invite's idempotency key: a retry with the same key creates
        /// nothing new.
        purchase_key: String,
        /// The owner's user id as the operator typed it.
        confirm: String,
        /// Check only.
        dry_run: bool,
    },
    /// Restart an agent: wake its computer if it sleeps, else hand the
    /// running agent its environment again, which restarts it.
    Restart {
        /// The agent.
        agent: AgentRef,
        /// The agent's computer or user id as the operator typed it.
        confirm: String,
    },
}

/// Whose agents to list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "by",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AgentsOf {
    /// A team's.
    Team {
        /// The team.
        team: Uuid,
    },
    /// The ones a person invited.
    Owner {
        /// Their user id.
        user_id: String,
    },
}

impl AgentCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> AgentCommandKind {
        AgentCommandKind::from(self)
    }

    /// Why it runs, for the audit log; a creation and a removal say.
    pub fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Create { reason, .. } => Some((*reason).into()),
            Self::Remove { reason, .. } => Some((*reason).into()),
            Self::List { .. } | Self::Show { .. } | Self::Restart { .. } => None,
        }
    }

    /// What it acts on, for spans: a team or computer, never a user id.
    pub fn target(&self) -> Option<String> {
        let agent = match self {
            Self::List {
                of: AgentsOf::Team { team },
            } => return Some(team.to_string()),
            Self::List {
                of: AgentsOf::Owner { .. },
            }
            | Self::Create { team: None, .. } => return None,
            Self::Create {
                team: Some(team), ..
            } => return Some(team.to_string()),
            Self::Show { agent } | Self::Remove { agent, .. } | Self::Restart { agent, .. } => {
                agent
            }
        };
        match agent {
            AgentRef::Computer { computer } => Some(computer.to_string()),
            AgentRef::Agent { user_id } => Some(agent_credentials::telemetry_id(user_id)),
        }
    }
}

/// An agent as a list shows it: ids, states and times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct AgentSummary {
    /// Its telemetry id: the SHA-256 of its user id.
    pub id: String,
    /// Its team.
    pub team_id: Uuid,
    /// Its computer, once bought.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    pub computer: Option<ComputerId>,
    /// Its status.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub status: TeamAgentStatus,
    /// When it was invited.
    pub created_at: DateTime<Utc>,
    /// When it first reported itself online.
    pub first_online_at: Option<DateTime<Utc>>,
}

impl AgentSummary {
    /// What a guarded write names as read.
    pub fn read(&self) -> AgentRead {
        AgentRead {
            status: self.status,
            computer: self.computer,
        }
    }
}

/// Where the agent's mailbox stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum MailboxState {
    /// It exists.
    Ready,
    /// It is being made.
    Pending,
    /// Making it failed and is retried.
    Failed {
        /// Attempts so far.
        attempts: u32,
    },
    /// The mail service could not be read.
    Unknown,
}

/// One agent in full: ids, versions and states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct AgentDetail {
    /// As a list shows it.
    pub agent: AgentSummary,
    /// Its computer; `None` without one, or where this service runs none.
    pub computer: Option<ComputerFacts>,
    /// Its mailbox.
    pub mailbox: MailboxState,
    /// Whether its browser runs through a residential proxy now.
    pub residential: bool,
    /// Its provisioning generation; `None` until the reconciler gives one.
    pub generation: Option<u64>,
}

/// What removing an agent releases, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct RemovalPlan {
    /// The agent.
    pub agent: AgentSummary,
    /// Its computer, released first; `None` without one.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    pub computer: Option<ComputerId>,
    /// Its API keys, repository token and browser network key: revoked.
    pub keys: bool,
    /// Its connected apps: removed and revoked.
    pub connections: bool,
    /// Its mailbox and mail: deleted.
    pub mailbox: bool,
    /// Its workspace repository: deleted.
    pub repository: bool,
    /// Its team membership and seat: taken last; its account stays,
    /// deactivated.
    pub seat: bool,
}

/// What creating an agent would do: the team it joins, as its owner's
/// invite resolves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct CreationPlan {
    /// The owner's team, which it joins.
    pub team_id: Uuid,
    /// Its display name.
    pub name: String,
    /// The invite's idempotency key; rerun with it to retry.
    pub purchase_key: String,
}

/// An agent just created: ids and state, never its user id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct CreatedAgent {
    /// Its telemetry id: the SHA-256 of its user id.
    pub id: String,
    /// Its team.
    pub team_id: Uuid,
    /// Its computer, once bought.
    #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
    pub computer: Option<ComputerId>,
    /// Its status.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub status: TeamAgentStatus,
    /// When it was invited; earlier than now when the purchase key
    /// repeated an invite.
    pub created_at: DateTime<Utc>,
    /// The invite's idempotency key; rerun with it to retry.
    pub purchase_key: String,
}

/// What a [`AgentCommand`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum AgentOutcome {
    /// The agents (`List`).
    Agents {
        /// Oldest first.
        agents: Vec<AgentSummary>,
    },
    /// The agent (`Show`).
    Agent {
        /// It.
        agent: Box<AgentDetail>,
    },
    /// The team it would join (`Create` with `dry_run`).
    WouldCreate {
        /// The plan.
        plan: CreationPlan,
    },
    /// Created (`Create`).
    Created {
        /// It.
        agent: CreatedAgent,
    },
    /// What removing it would release (`Remove` with `dry_run`).
    WouldRemove {
        /// The plan.
        plan: RemovalPlan,
    },
    /// Removed (`Remove`).
    Removed {
        /// What was released.
        plan: RemovalPlan,
    },
    /// What a restart did (`Restart`).
    Restarted {
        /// What waking its computer found.
        found: WakeFound,
        /// When it was awake: whether the agent took its environment again.
        redelivered: Option<bool>,
        /// When it took it: what becomes of the agent's previous API key.
        #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
        revocation: Option<Revocation>,
    },
}

/// Why an agents command failed. Messages never quote a user id.
#[derive(Debug, thiserror::Error)]
pub enum AgentAdminError {
    /// The command's `confirm` is not the agent or owner it names.
    #[error("not confirmed: type the computer or user id you named exactly")]
    Unconfirmed,
    /// The owner is on no team, or has no account.
    #[error("the owner is on no team")]
    OwnerWithoutTeam,
    /// The owner may not invite agents: a member, not an admin or owner,
    /// of their team.
    #[error("the owner is not an admin or owner of their team")]
    OwnerNotAdmin,
    /// The owner is on another team than the one named.
    #[error("the owner is on team {0}, not the one named")]
    OtherTeam(Uuid),
    /// The invite was refused or failed.
    #[error(transparent)]
    Invite(AgentInviteError),
    /// A user id is not a Macro user id.
    #[error("the user id is not a Macro user id")]
    UserId,
    /// No such agent.
    #[error("no such agent")]
    NotFound,
    /// The agent is no longer as the operator read it.
    #[error("the agent changed since it was read: it is now {0:?}")]
    Changed(AgentRead),
    /// This service runs no computers, so it cannot restart one.
    #[error("this service runs no computers")]
    NoFleet,
    /// The agent's computer cannot take its environment now.
    #[error("{0}")]
    NotRestartable(String),
    /// A service the command needs failed.
    #[error(transparent)]
    Agents(TeamAgentError),
}

impl From<TeamAgentError> for AgentAdminError {
    fn from(error: TeamAgentError) -> Self {
        match error {
            TeamAgentError::NotFound => Self::NotFound,
            error => Self::Agents(error),
        }
    }
}

/// Why an invite sent on an owner's behalf was not done: the invite route's
/// answer by kind, with its message, which never quotes a user id.
#[derive(Debug, thiserror::Error)]
pub enum AgentInviteError {
    /// Malformed: a name, key or profile text the invite refuses.
    #[error("{0}")]
    Invalid(String),
    /// Not allowed for this owner: the rollout, their role or their plan.
    #[error("{0}")]
    Refused(String),
    /// Not now: no room for a computer, or the same invite in flight.
    #[error("{0}")]
    Conflict(String),
    /// The service failed or could not be reached.
    #[error("{0}")]
    Upstream(String),
}

/// Where a person stands for an invite: their team and role there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnerTeam {
    /// The team.
    pub team_id: Uuid,
    /// Their role in it.
    pub role: TeamRole,
}

/// An owner's invite, sent on their behalf to the service that owns
/// agents' accounts.
pub trait AgentInvites: Send + Sync + 'static {
    /// `owner`'s team and role, resolved as the invite route resolves the
    /// team it invites into; `None` when they are on none.
    fn owner_team(
        &self,
        owner: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<OwnerTeam>, TeamAgentError>> + Send;

    /// Invite an agent as `owner`, as they would in Members
    /// ([`TeamAgentService::create`](crate::domain::ports::TeamAgentService::create)).
    /// Repeating a `purchase_key` creates nothing new.
    fn invite(
        &self,
        owner: &MacroUserIdStr<'_>,
        request: CreateTeamAgent,
    ) -> impl Future<Output = Result<TeamAgent, AgentInviteError>> + Send;
}

/// The agents a person invited.
pub trait AgentDirectory: Send + Sync + 'static {
    /// Storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Every seated agent `owner` invited, oldest first.
    fn invited_by(
        &self,
        owner: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<TeamAgentRecord>, Self::Err>> + Send;
}

/// The operator path of an agent's removal, run by the service that owns
/// agents' accounts.
pub trait AgentRemovals: Send + Sync + 'static {
    /// Remove `agent` from `team_id`, as
    /// [`TeamAgentService::finish_removal`](crate::domain::ports::TeamAgentService::finish_removal)
    /// does. Safe to repeat.
    fn finish_removal(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), TeamAgentError>> + Send;
}

/// The agents commands over agent storage, computers, invites, removal,
/// mail, the proxy pool and, where this service runs one, the computer
/// operator.
pub struct AgentAdmin<Repository, Computer, Invites, Removals, Mail, Pool, Operations> {
    /// Agent rows.
    pub repository: Repository,
    /// Their computers.
    pub computers: Computer,
    /// Their invites.
    pub invites: Invites,
    /// Their removal.
    pub removals: Removals,
    /// Their mailboxes.
    pub mail: Mail,
    /// The proxy pool.
    pub pool: Arc<Pool>,
    /// The computer operator; `None` where this service runs none.
    pub operations: Option<Arc<Operations>>,
}

impl<Repository, Computer, Invites, Removals, Mail, Pool, Operations>
    AgentAdmin<Repository, Computer, Invites, Removals, Mail, Pool, Operations>
where
    Repository: TeamAgentRepository + AgentDirectory,
    Computer: Computers,
    Invites: AgentInvites,
    Removals: AgentRemovals,
    Mail: AgentMailboxReader,
    Pool: BrowserProxyService,
    Operations: ComputerOperations,
{
    /// Run one command.
    pub async fn run(&self, command: AgentCommand) -> Result<AgentOutcome, AgentAdminError> {
        match command {
            AgentCommand::List { of } => {
                let records = match of {
                    AgentsOf::Team { team } => {
                        TeamAgentRepository::list_for_team(&self.repository, team)
                            .await
                            .map_err(TeamAgentError::internal)?
                    }
                    AgentsOf::Owner { user_id } => self
                        .repository
                        .invited_by(&user(user_id)?)
                        .await
                        .map_err(TeamAgentError::internal)?,
                };
                let mut agents = Vec::with_capacity(records.len());
                for record in &records {
                    agents.push(self.summary(record).await?);
                }
                Ok(AgentOutcome::Agents { agents })
            }
            AgentCommand::Show { agent } => {
                let (record, summary) = self.find(&agent).await?;
                Ok(AgentOutcome::Agent {
                    agent: Box::new(self.detail(&record, summary).await?),
                })
            }
            AgentCommand::Create {
                owner,
                team,
                name,
                job_description,
                // The audit row records it.
                reason: _,
                purchase_key,
                confirm,
                dry_run,
            } => {
                if confirm != owner {
                    return Err(AgentAdminError::Unconfirmed);
                }
                let owner = user(owner)?;
                let request = CreateTeamAgent {
                    purchase_key,
                    name,
                    job_description,
                    personality: String::new(),
                    avatar_url: None,
                    portrait: None,
                    voice: None,
                };
                let plan = self.creation_plan(&owner, team, &request).await?;
                if dry_run {
                    return Ok(AgentOutcome::WouldCreate { plan });
                }
                tracing::info!(
                    team_id = %plan.team_id,
                    "operator creates agent teammate for its owner"
                );
                // Check-then-act, like a removal: the invite resolves the
                // owner's role again and refuses a lost admin role, but it
                // takes the owner's team as it then is, so `--team` holds
                // only as of the plan. A move in between is reported, not
                // undone: the agent exists by then.
                let agent = self
                    .invites
                    .invite(&owner, request)
                    .await
                    .map_err(AgentAdminError::Invite)?;
                if agent.team_id != plan.team_id {
                    tracing::warn!(
                        planned_team_id = %plan.team_id,
                        team_id = %agent.team_id,
                        "the owner changed teams before the invite: created on their new team"
                    );
                }
                Ok(AgentOutcome::Created {
                    agent: CreatedAgent {
                        id: agent_credentials::telemetry_id(agent.user_id.as_ref()),
                        team_id: agent.team_id,
                        computer: agent.computer_id,
                        status: agent.status,
                        created_at: agent.created_at,
                        purchase_key: plan.purchase_key,
                    },
                })
            }
            AgentCommand::Remove {
                agent,
                expected,
                // The audit row records it.
                reason: _,
                confirm,
                dry_run,
            } => {
                if confirm != agent.typed() {
                    return Err(AgentAdminError::Unconfirmed);
                }
                let (record, summary) = self.find(&agent).await?;
                // The guard catches a stale read, not a race: removal crosses
                // services (its first write releases the computer through
                // hosted_runtimes), so it can't share a transaction with this
                // check, and removing again is safe.
                let ExpectedAgent::Read { read } = expected;
                if summary.read() != read {
                    return Err(AgentAdminError::Changed(summary.read()));
                }
                let plan = self.plan(&record, summary).await;
                if dry_run {
                    return Ok(AgentOutcome::WouldRemove { plan });
                }
                tracing::info!(
                    agent_id = %plan.agent.id,
                    team_id = %record.team_id,
                    "operator removes agent teammate"
                );
                self.removals
                    .finish_removal(record.team_id, &record.user_id)
                    .await?;
                Ok(AgentOutcome::Removed { plan })
            }
            AgentCommand::Restart { agent, confirm } => {
                if confirm != agent.typed() {
                    return Err(AgentAdminError::Unconfirmed);
                }
                let operations = self.operations.as_ref().ok_or(AgentAdminError::NoFleet)?;
                let (record, summary) = self.find(&agent).await?;
                let found = operations
                    .wake_agent(&record.user_id)
                    .await
                    .map_err(|error| AgentAdminError::Agents(TeamAgentError::internal(error)))?;
                let (WakeFound::Awake, Some(computer)) = (found, summary.computer) else {
                    return Ok(AgentOutcome::Restarted {
                        found,
                        redelivered: None,
                        revocation: None,
                    });
                };
                let redelivered = operations
                    .redeliver_agent(computer)
                    .await
                    .map_err(|error| match error {
                        AgentRedeliveryError::NotFound => AgentAdminError::NotFound,
                        AgentRedeliveryError::NotRedeliverable(refusal) => {
                            AgentAdminError::NotRestartable(refusal.to_string())
                        }
                        AgentRedeliveryError::Computer(error) => {
                            AgentAdminError::Agents(TeamAgentError::internal(error))
                        }
                    })?;
                Ok(AgentOutcome::Restarted {
                    found,
                    redelivered: Some(redelivered.delivered),
                    revocation: Some(redelivered.revocation),
                })
            }
        }
    }

    /// What the invite decides before it creates anything that can be
    /// checked here: the request is well formed, and the owner is an admin
    /// or owner of a team, the one named if any. The rollout and the plan
    /// are the invite's alone to check.
    async fn creation_plan(
        &self,
        owner: &MacroUserIdStr<'_>,
        team: Option<Uuid>,
        request: &CreateTeamAgent,
    ) -> Result<CreationPlan, AgentAdminError> {
        validate(request.clone()).map_err(|error| {
            AgentAdminError::Invite(AgentInviteError::Invalid(error.to_string()))
        })?;
        let found = self
            .invites
            .owner_team(owner)
            .await?
            .ok_or(AgentAdminError::OwnerWithoutTeam)?;
        let permission = EntityPermission::TeamRole { role: found.role };
        if !permission.satisfies::<AdminTeamRole>() {
            return Err(AgentAdminError::OwnerNotAdmin);
        }
        if team.is_some_and(|team| team != found.team_id) {
            return Err(AgentAdminError::OtherTeam(found.team_id));
        }
        Ok(CreationPlan {
            team_id: found.team_id,
            name: request.name.clone(),
            purchase_key: request.purchase_key.clone(),
        })
    }

    /// The seated agent `agent` names, and its summary.
    async fn find(
        &self,
        agent: &AgentRef,
    ) -> Result<(TeamAgentRecord, AgentSummary), AgentAdminError> {
        let user_id = match agent {
            AgentRef::Agent { user_id } => user(user_id.clone())?,
            AgentRef::Computer { computer } => self
                .computers
                .agent_of(*computer)
                .await?
                .ok_or(AgentAdminError::NotFound)?,
        };
        let record = self
            .repository
            .get(&user_id)
            .await
            .map_err(TeamAgentError::internal)?
            .ok_or(AgentAdminError::NotFound)?;
        let summary = self.summary(&record).await?;
        Ok((record, summary))
    }

    async fn summary(&self, record: &TeamAgentRecord) -> Result<AgentSummary, AgentAdminError> {
        let computer = self
            .computers
            .computer_for_agent(record.team_id, &record.user_id)
            .await?;
        let status = match computer {
            Some(computer) => TeamAgentStatus::of(
                self.computers.state(record.team_id, computer).await?,
                record.first_online_at.is_some(),
            ),
            None => TeamAgentStatus::without_computer(record.created_at, Utc::now()),
        };
        Ok(AgentSummary {
            id: agent_credentials::telemetry_id(record.user_id.as_ref()),
            team_id: record.team_id,
            computer,
            status,
            created_at: record.created_at,
            first_online_at: record.first_online_at,
        })
    }

    async fn detail(
        &self,
        record: &TeamAgentRecord,
        agent: AgentSummary,
    ) -> Result<AgentDetail, AgentAdminError> {
        let computer = match (agent.computer, &self.operations) {
            (Some(computer), Some(operations)) => operations
                .show(computer)
                .await
                .map_err(|error| AgentAdminError::Agents(TeamAgentError::internal(error)))?,
            _ => None,
        };
        let residential = self.pool.exit_of(&record.user_id).await?.is_some();
        Ok(AgentDetail {
            computer,
            mailbox: self.mailbox(record).await,
            residential,
            generation: None,
            agent,
        })
    }

    /// Where its mailbox stands; a mail service it can't read is shown as
    /// unknown rather than failing the read.
    async fn mailbox(&self, record: &TeamAgentRecord) -> MailboxState {
        match self.mail.mailbox(&record.user_id).await {
            Ok(mailbox) => match mailbox.setup {
                TeamAgentMailboxSetup::Ready => MailboxState::Ready,
                TeamAgentMailboxSetup::Pending => MailboxState::Pending,
                TeamAgentMailboxSetup::Failed { attempts, .. } => MailboxState::Failed { attempts },
            },
            Err(error) => {
                tracing::warn!(error = ?error, "agent mailbox could not be read");
                MailboxState::Unknown
            }
        }
    }

    async fn plan(&self, record: &TeamAgentRecord, agent: AgentSummary) -> RemovalPlan {
        let mailbox = !matches!(self.mailbox(record).await, MailboxState::Pending);
        RemovalPlan {
            computer: agent.computer,
            keys: true,
            connections: true,
            mailbox,
            repository: true,
            seat: true,
            agent,
        }
    }
}

fn user(user_id: String) -> Result<MacroUserIdStr<'static>, AgentAdminError> {
    MacroUserIdStr::try_from(user_id).map_err(|_| AgentAdminError::UserId)
}
