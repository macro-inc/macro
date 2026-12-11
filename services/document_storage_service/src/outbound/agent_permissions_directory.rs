//! Which agents a person may set permissions for, answered by the bots
//! service: every first-party agent, and the agents Settings > Agents lists
//! for them (the ones they can manage), except one on an agent teammate's
//! computer. An agent teammate is a member people message, not an agent, so
//! it has no permissions policy.

#[cfg(test)]
mod test;

use agent_permissions_core::ports::AgentDirectory;
use bot_id::BotId;
use bots_core::ports::{BotError, BotService};
use harnesses_core::ports::HarnessTeamAgents;
use macro_user_id::user_id::MacroUserIdStr;

/// [`AgentDirectory`] over the bots service, and the harnesses that are
/// agent teammates' computers.
pub struct BotsPermissionDirectory<Bots, TeamAgents> {
    bots: Bots,
    team_agents: TeamAgents,
}

impl<Bots, TeamAgents> BotsPermissionDirectory<Bots, TeamAgents> {
    /// Answer from `bots`, refusing agents on `team_agents`' computers.
    pub fn new(bots: Bots, team_agents: TeamAgents) -> Self {
        Self { bots, team_agents }
    }
}

/// The bots service or the harness lookup could not tell.
#[derive(Debug, thiserror::Error)]
#[error("could not look up the agent: {0}")]
pub struct AgentLookupError(String);

impl<Bots: BotService, TeamAgents: HarnessTeamAgents> AgentDirectory
    for BotsPermissionDirectory<Bots, TeamAgents>
{
    type Err = AgentLookupError;

    async fn usable(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<bool, AgentLookupError> {
        if bot_id::system_bot(agent).is_some() {
            return Ok(true);
        }

        let agent = match self.bots.manageable_agent(user.clone(), agent).await {
            Ok(agent) => agent,
            Err(BotError::Unauthorized | BotError::NotFound(_)) => return Ok(false),
            Err(error) => return Err(AgentLookupError(error.to_string())),
        };
        let Some(harness_id) = agent.harness_id else {
            return Ok(true);
        };
        let teammate = self
            .team_agents
            .harness_team_agent(harness_id)
            .await
            .map_err(|error| AgentLookupError(error.to_string()))?;
        Ok(teammate.is_none())
    }
}
