//! The agents a name typed after `agent:` can name, read from the bots
//! service the app composes: the viewer's own agents, their teams', and those
//! in channels they are in.

use std::sync::Arc;

use bot_id::BotIdStr;
use bots::domain::ports::BotService;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use rootcause::Report;

use crate::domain::operator_names::{NamedAgent, SearchAgentNames};

/// [`SearchAgentNames`] over the bots service: the agents the viewer can
/// manage or start a session as, deleted ones left out.
pub struct BotAgentNames<S>(pub Arc<S>);

#[async_trait::async_trait]
impl<S: BotService> SearchAgentNames for BotAgentNames<S> {
    async fn agents(&self, viewer: MacroUserIdStr<'_>) -> Result<Vec<NamedAgent>, Report> {
        let agents = self
            .0
            .list_agents(viewer.into_owned())
            .await
            .map_err(|error| rootcause::report!(error))?;
        Ok(agents
            .into_iter()
            .filter(|agent| agent.bot.has_agent && agent.bot.deleted_at.is_none())
            .map(|agent| NamedAgent {
                id: BotIdStr::from(agent.bot.id).to_string(),
                name: agent.bot.name,
                handle: agent.bot.handle,
            })
            .collect())
    }
}
