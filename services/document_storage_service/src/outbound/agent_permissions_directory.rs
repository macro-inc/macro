//! Which agents a person may set permissions for, answered by the bots
//! service: every first-party agent, and the agents Settings > Agents lists
//! for them (the ones they can manage).

use agent_permissions::domain::ports::AgentDirectory;
use bot_id::BotId;
use bots::domain::ports::{BotError, BotService};
use macro_user_id::user_id::MacroUserIdStr;

/// [`AgentDirectory`] over the bots service.
pub struct BotsPermissionDirectory<Bots>(pub Bots);

/// The bots service could not tell.
#[derive(Debug, thiserror::Error)]
#[error("could not look up the agent: {0}")]
pub struct AgentLookupError(String);

impl<Bots: BotService> AgentDirectory for BotsPermissionDirectory<Bots> {
    type Err = AgentLookupError;

    async fn usable(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<bool, AgentLookupError> {
        if bot_id::system_bot(agent).is_some() {
            return Ok(true);
        }

        match self.0.manageable_agent(user.clone(), agent).await {
            Ok(_) => Ok(true),
            Err(BotError::Unauthorized | BotError::NotFound(_)) => Ok(false),
            Err(error) => Err(AgentLookupError(error.to_string())),
        }
    }
}
