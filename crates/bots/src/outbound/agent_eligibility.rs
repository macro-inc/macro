//! Which agents may go in a task's or project's Agent field: the agents the
//! assignment picker offers and the task-assignment trigger starts.

use std::pin::Pin;

use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;
use properties::{AgentEligibility, AgentEligibilityVerdict};

use crate::domain::models::{BotKind, BotOwner};
use crate::domain::ports::BotRepo;

/// Answers [`AgentEligibility`] from the bot repository, by the rules the
/// trigger applies before it starts a task's agent: a runnable agent (system
/// agents for everyone) that is the setter's own or their team's.
#[derive(Debug, Clone)]
pub struct BotRepoAgentEligibility<R> {
    repo: R,
}

impl<R> BotRepoAgentEligibility<R> {
    /// Answer from `repo`.
    pub const fn new(repo: R) -> Self {
        Self { repo }
    }
}

impl<R: BotRepo + std::fmt::Debug> AgentEligibility for BotRepoAgentEligibility<R> {
    fn eligibility<'a>(
        &'a self,
        setter: Option<&'a MacroUserIdStr<'static>>,
        agent: BotId,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<AgentEligibilityVerdict>> + Send + 'a>> {
        Box::pin(async move {
            // Deleted bots are not returned; system bots answer from the registry.
            let Some(bot) = self.repo.get_bot(agent).await.map_err(Into::into)? else {
                return Ok(AgentEligibilityVerdict::Unavailable);
            };
            if !bot.has_agent {
                return Ok(AgentEligibilityVerdict::NotAnAgent);
            }
            let Some(setter) = setter else {
                return Ok(AgentEligibilityVerdict::Eligible);
            };
            let usable = match (bot.kind, &bot.owner) {
                (BotKind::System, _) => true,
                (BotKind::Owned, Some(BotOwner::User { user_id })) => user_id == setter.as_ref(),
                (BotKind::Owned, Some(BotOwner::Team { team_id })) => self
                    .repo
                    .user_has_team(setter.clone(), *team_id)
                    .await
                    .map_err(Into::into)?,
                (BotKind::Owned, None) => false,
            };
            Ok(if usable {
                AgentEligibilityVerdict::Eligible
            } else {
                AgentEligibilityVerdict::NotYours
            })
        })
    }
}
