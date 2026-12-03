//! Whether an account is an agent teammate the vault may admit: the facts a
//! caller outside this crate (the vault's `AgentDirectory`) needs, read from
//! the owning domains each time and never cached.
//!
//! An agent is admitted to a team when its `team_agents` row is for that
//! team, its account is marked as an agent and still a member, a human
//! answers for it, and a computer that isn't released runs it: a
//! `hosted_runtime` whose `agent_user_id` is the agent. A purchase still
//! confirming is not a computer yet. Any dependency failing fails closed.
//!
//! The human who answers for it is its creator, or, once the creator's
//! account is deleted, its team's owner, as the agent teammates rollout
//! follows (`agent_credentials::AgentCreators`). A creator that is itself an
//! agent answers for nothing, so its agents are not admitted.
//!
//! It needs two reads on the database pool, and a third for the team owner
//! only when the creator is gone, so the storage service composes it without
//! the computer service.

use agent_credentials::AgentCreators;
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
    /// Who answers for the agent: its creator (`team_agents.created_by`), or
    /// its team's owner once the creator's account is deleted. Not a grant of
    /// anything.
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
    /// Its creator is an agent, or its creator is gone and its team has no owner.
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
    team_owner: Option<MacroUserIdStr<'static>>,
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
    let responsible = match (account.created_by, team_owner) {
        (Some(creator), _) if !account.created_by_is_agent => creator,
        (None, Some(owner)) => owner,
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

/// Agent admission over the account, team owner and computer reads.
pub struct AgentAdmission<Accounts, Computers, Creators> {
    accounts: Accounts,
    computers: Computers,
    creators: Creators,
}

impl<Accounts: AgentAccounts, Computers: ComputerAgents, Creators: AgentCreators>
    AgentAdmission<Accounts, Computers, Creators>
{
    /// Build it.
    pub fn new(accounts: Accounts, computers: Computers, creators: Creators) -> Self {
        Self {
            accounts,
            computers,
            creators,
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
        let team_owner = match &account {
            Some(facts) if facts.created_by.is_none() => self.team_owner(agent_user_id).await?,
            _ => None,
        };
        // Decide on the account first, so a non-agent never costs a computer lookup.
        decide(
            agent_user_id,
            team_id,
            account.clone(),
            team_owner.clone(),
            true,
        )?;
        let live = self
            .computers
            .has_live_computer(team_id, agent_user_id)
            .await
            .map_err(|error| {
                tracing::warn!(error = %error, "agent computer lookup unavailable");
                AdmissionError::Unavailable
            })?;
        Ok(decide(agent_user_id, team_id, account, team_owner, live)?)
    }

    /// The team owner who answers for an agent whose creator is gone: the
    /// teammates rollout's lookup, which falls back to the owner exactly then.
    async fn team_owner(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<MacroUserIdStr<'static>>, AdmissionError> {
        self.creators
            .creator_of(agent_user_id)
            .await
            .map_err(|error| {
                tracing::warn!(error = ?error, "agent team owner unavailable");
                AdmissionError::Unavailable
            })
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
