//! The agents a person may assign to a task or project, for the properties
//! domain's Assignees writes.

#[cfg(test)]
mod test;

use std::pin::Pin;

use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;
use properties::{AgentAssignees, AssigneeAgent};

use crate::domain::models::{BotKind, BotOwner};
use crate::domain::ports::BotRepo;

/// [`AgentAssignees`] over a [`BotRepo`]. Who may assign an agent matches who
/// may start it from a task (`agent_trigger`'s gate): a system agent that runs
/// sessions, or an active agent the person owns or shares through their team.
/// Bots that run no sessions, classic Macro among them, and deleted agents are
/// not agents here. The web assignee menu offers a subset of what this allows
/// (it also leaves out agents behind rollout flags and retired ones).
pub struct BotRepoAgentAssignees<Repo> {
    repo: Repo,
}

impl<Repo> BotRepoAgentAssignees<Repo> {
    /// Read agent facts through `repo`.
    pub const fn new(repo: Repo) -> Self {
        Self { repo }
    }
}

impl<Repo> std::fmt::Debug for BotRepoAgentAssignees<Repo> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BotRepoAgentAssignees")
            .finish_non_exhaustive()
    }
}

impl<Repo: BotRepo> BotRepoAgentAssignees<Repo> {
    async fn find(
        &self,
        user: Option<&MacroUserIdStr<'static>>,
        bot_id: BotId,
    ) -> anyhow::Result<Option<AssigneeAgent>> {
        let Some(bot) = self.repo.get_bot(bot_id).await.map_err(Into::into)? else {
            return Ok(None);
        };
        if !bot.has_agent || bot.deleted_at.is_some() {
            return Ok(None);
        }
        let assignable = match (user, bot.kind, &bot.owner) {
            (None, _, _) => false,
            (Some(_), BotKind::System, _) => true,
            (Some(user), BotKind::Owned, Some(BotOwner::User { user_id })) => {
                user_id == user.as_ref()
            }
            (Some(user), BotKind::Owned, Some(BotOwner::Team { team_id })) => self
                .repo
                .user_has_team(user.clone(), *team_id)
                .await
                .map_err(Into::into)?,
            (Some(_), BotKind::Owned, None) => false,
        };
        Ok(Some(AssigneeAgent {
            name: bot.name,
            assignable,
        }))
    }
}

impl<Repo: BotRepo> AgentAssignees for BotRepoAgentAssignees<Repo> {
    fn agent<'a>(
        &'a self,
        user: Option<&'a MacroUserIdStr<'static>>,
        bot_id: BotId,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<Option<AssigneeAgent>>> + Send + 'a>> {
        Box::pin(self.find(user, bot_id))
    }
}
