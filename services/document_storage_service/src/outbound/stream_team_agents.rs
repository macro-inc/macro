//! Whether a live-stream subscriber is an agent teammate, from `team_agents`.

use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use team_agents::domain::ports::TeamAgentRepository;
use webhook::domain::ports::WebhookTeamAgentChecker;

/// Answers with the agent repository's lookup by primary key, once per stream.
pub struct TeamAgentStreamChecker<R> {
    repository: Arc<R>,
}

impl<R> TeamAgentStreamChecker<R> {
    /// Wrap the agent repository.
    pub fn new(repository: R) -> Self {
        Self {
            repository: Arc::new(repository),
        }
    }
}

impl<R> Clone for TeamAgentStreamChecker<R> {
    fn clone(&self) -> Self {
        Self {
            repository: self.repository.clone(),
        }
    }
}

impl<R: TeamAgentRepository> WebhookTeamAgentChecker for TeamAgentStreamChecker<R> {
    type Err = anyhow::Error;

    async fn is_team_agent(&self, user: MacroUserIdStr<'static>) -> Result<bool, Self::Err> {
        Ok(self.repository.get(&user).await?.is_some())
    }
}
