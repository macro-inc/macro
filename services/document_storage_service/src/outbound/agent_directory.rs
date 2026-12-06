//! The vault's agent directory, answered by `team_agents` admission: an agent
//! teammate whose account, team membership, responsible human (its creator,
//! or its team's owner once the creator is deleted) and live computer all
//! check out, read fresh on every call.
use agent_credentials::AgentCreators;
use hosted_runtimes_core::agent::ComputerAgents;
use macro_user_id::user_id::MacroUserIdStr;
use {
    passwords_core::agent::DirectoryAgent, passwords_core::agent::ports::AgentDirectory,
    passwords_core::models::Error, passwords_core::models::TeamId,
};
use {
    team_agents_core::admission::AdmissionError, team_agents_core::admission::AgentAdmission,
    team_agents_core::ports::AgentAccounts,
};

#[cfg(test)]
mod test;

/// Admits the agent teammates `team_agents` admits, each to its own team.
pub struct AdmittedAgentDirectory<Accounts, Computers, Creators> {
    admission: AgentAdmission<Accounts, Computers, Creators>,
}

impl<Accounts, Computers, Creators> AdmittedAgentDirectory<Accounts, Computers, Creators> {
    /// Answer from `admission`.
    pub fn new(admission: AgentAdmission<Accounts, Computers, Creators>) -> Self {
        Self { admission }
    }
}

#[async_trait::async_trait]
impl<Accounts: AgentAccounts, Computers: ComputerAgents, Creators: AgentCreators> AgentDirectory
    for AdmittedAgentDirectory<Accounts, Computers, Creators>
{
    async fn resolve(
        &self,
        api_key_user: &MacroUserIdStr<'_>,
    ) -> Result<Option<DirectoryAgent>, Error> {
        // Admission already requires an enabled account and a live computer;
        // an agent failing either is `None`, never a disabled `DirectoryAgent`.
        match self.admission.resolve(api_key_user).await {
            Ok(Some(agent)) => Ok(Some(DirectoryAgent {
                agent_user_id: agent.agent_user_id,
                team_id: TeamId(agent.team_id),
                owner_user_id: agent.responsible_human_user_id,
                enabled: true,
                computer_live: true,
            })),
            Ok(None) | Err(AdmissionError::NotAdmitted(_)) => Ok(None),
            // The vault fails closed on any directory error.
            Err(AdmissionError::Unavailable) => Err(Error::Unavailable),
        }
    }
}
