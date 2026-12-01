//! Whether an account is an agent teammate the vault may admit: the facts a
//! caller outside this crate (the vault's `AgentDirectory`) needs, read from
//! the owning domains each time and never cached.
//!
//! An agent is admitted to a team when its `team_agents` row is for that
//! team, its account is marked as an agent and still a member, a human
//! (not an agent) created it, and a computer that isn't released runs it:
//! a `hosted_runtime` whose `agent_user_id` is the agent. A purchase still
//! confirming is not a computer yet. Any dependency failing fails closed.
//!
//! It needs only two reads, both on the database pool, so the storage
//! service composes it without the computer service.

use hosted_runtimes::domain::agent::ComputerAgents;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::ports::AgentAccounts;

#[cfg(test)]
mod test;

/// What the agent's own account says about it, from `team_agents`, `"User"`
/// and `team_user`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentAccountFacts {
    /// The team its `team_agents` row is for.
    pub team_id: Uuid,
    /// Whether `"User"."isAgent"` is set.
    pub is_agent: bool,
    /// Whether it is still a member of that team.
    pub member: bool,
    /// Who created it, if that account still exists.
    pub created_by: Option<MacroUserIdStr<'static>>,
    /// Whether the creator's account is itself an agent.
    pub created_by_is_agent: bool,
}

/// An admitted agent, with the human responsible for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedAgent {
    /// The agent's Macro user id.
    pub agent_user_id: MacroUserIdStr<'static>,
    /// The team it is admitted to.
    pub team_id: Uuid,
    /// The human who created it (`team_agents.created_by`). Not a grant of
    /// anything: only who answers for the agent.
    pub responsible_human_user_id: MacroUserIdStr<'static>,
}

/// Why an account is not an admitted agent of a team.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NotAdmitted {
    /// No `team_agents` row, or the account isn't marked as an agent.
    #[error("not an agent teammate")]
    NotAnAgent,
    /// An agent of another team.
    #[error("an agent of another team")]
    OtherTeam,
    /// No longer a member of its team.
    #[error("no longer a member of its team")]
    NotAMember,
    /// Its creator is gone, or is an agent.
    #[error("no human is responsible for it")]
    NoResponsibleHuman,
    /// No computer runs it: none, a purchase still confirming, or released.
    #[error("no live computer runs it")]
    NoLiveComputer,
}

/// Admission's outcome when it isn't an admitted agent.
#[derive(Debug, thiserror::Error)]
pub enum AdmissionError {
    /// The facts deny it.
    #[error(transparent)]
    NotAdmitted(#[from] NotAdmitted),
    /// A dependency failed, so nothing is admitted (fail closed). The cause
    /// is logged where it happened, never returned.
    #[error("agent admission is unavailable")]
    Unavailable,
}

/// The pure decision, over facts already read.
pub fn decide(
    agent_user_id: &MacroUserIdStr<'_>,
    team_id: Uuid,
    account: Option<AgentAccountFacts>,
    live_computer: bool,
) -> Result<AdmittedAgent, NotAdmitted> {
    let account = account.ok_or(NotAdmitted::NotAnAgent)?;
    if !account.is_agent {
        return Err(NotAdmitted::NotAnAgent);
    }
    if account.team_id != team_id {
        return Err(NotAdmitted::OtherTeam);
    }
    if !account.member {
        return Err(NotAdmitted::NotAMember);
    }
    let responsible = match account.created_by {
        Some(creator) if !account.created_by_is_agent => creator,
        _ => return Err(NotAdmitted::NoResponsibleHuman),
    };
    if !live_computer {
        return Err(NotAdmitted::NoLiveComputer);
    }
    Ok(AdmittedAgent {
        agent_user_id: agent_user_id.clone().into_owned(),
        team_id,
        responsible_human_user_id: responsible,
    })
}

/// Agent admission over the account and computer reads.
pub struct AgentAdmission<Accounts, Computers> {
    accounts: Accounts,
    computers: Computers,
}

impl<Accounts: AgentAccounts, Computers: ComputerAgents> AgentAdmission<Accounts, Computers> {
    /// Build it.
    pub fn new(accounts: Accounts, computers: Computers) -> Self {
        Self {
            accounts,
            computers,
        }
    }

    /// Whether `agent_user_id` is an admitted agent of `team_id`, from
    /// current facts.
    #[tracing::instrument(
        name = "team_agents.admit",
        skip_all,
        fields(
            team_id = %team_id,
            agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()),
            outcome = tracing::field::Empty,
        )
    )]
    pub async fn admit(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> Result<AdmittedAgent, AdmissionError> {
        let account = self.account(agent_user_id).await;
        let result = match account {
            Ok(account) => {
                self.decide_with_computer(agent_user_id, team_id, account)
                    .await
            }
            Err(error) => Err(error),
        };
        record_outcome(&result);
        result
    }

    /// The agent behind an account, admitted to the team its `team_agents`
    /// row is for; none when the account isn't an admitted agent. For callers
    /// that know only the account, such as the vault's directory, which
    /// compares the team itself. Reads the account once.
    #[tracing::instrument(
        name = "team_agents.resolve",
        skip_all,
        fields(
            agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()),
            outcome = tracing::field::Empty,
        )
    )]
    pub async fn resolve(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<AdmittedAgent>, AdmissionError> {
        let result = match self.account(agent_user_id).await {
            Ok(Some(account)) => {
                self.decide_with_computer(agent_user_id, account.team_id, Some(account))
                    .await
            }
            Ok(None) => Err(NotAdmitted::NotAnAgent.into()),
            Err(error) => Err(error),
        };
        record_outcome(&result);
        match result {
            Ok(admitted) => Ok(Some(admitted)),
            Err(AdmissionError::NotAdmitted(_)) => Ok(None),
            Err(AdmissionError::Unavailable) => Err(AdmissionError::Unavailable),
        }
    }

    async fn account(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<AgentAccountFacts>, AdmissionError> {
        self.accounts
            .account_facts(agent_user_id)
            .await
            .map_err(|error| {
                tracing::warn!(error = %error, "agent account facts unavailable");
                AdmissionError::Unavailable
            })
    }

    async fn decide_with_computer(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        account: Option<AgentAccountFacts>,
    ) -> Result<AdmittedAgent, AdmissionError> {
        // Decide on the account first, so a non-agent never costs a computer lookup.
        decide(agent_user_id, team_id, account.clone(), true)?;
        let live = self
            .computers
            .has_live_computer(team_id, agent_user_id)
            .await
            .map_err(|error| {
                tracing::warn!(error = %error, "agent computer lookup unavailable");
                AdmissionError::Unavailable
            })?;
        Ok(decide(agent_user_id, team_id, account, live)?)
    }
}

fn record_outcome(result: &Result<AdmittedAgent, AdmissionError>) {
    let outcome = match result {
        Ok(_) => "admitted",
        Err(AdmissionError::NotAdmitted(_)) => "not_admitted",
        Err(AdmissionError::Unavailable) => "unavailable",
    };
    tracing::Span::current().record("outcome", outcome);
}
