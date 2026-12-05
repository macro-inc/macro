//! Postgres-backed runtime profiles for fixed and database-backed agents.

use agent_harness_core::ports::AgentRuntimeDirectory;
use bot_id::BotId;
use bots_core::ports::BotRepo;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use {agent_harness_core::error::HarnessError, agent_harness_core::error::Result};
use {agent_harness_core::model::AgentKind, agent_harness_core::model::AgentRuntimeConfig};

/// Resolves fixed system profiles first, then user/team agent configuration.
#[derive(Clone)]
pub struct PgAgentRuntimeDirectory {
    repo: PgBotsRepo,
    fixed: Vec<(BotId, AgentRuntimeConfig)>,
}

impl PgAgentRuntimeDirectory {
    /// Build the directory over the bots repository and deployment-owned
    /// system profiles.
    pub fn new(repo: PgBotsRepo, fixed: Vec<(BotId, AgentRuntimeConfig)>) -> Self {
        Self { repo, fixed }
    }
}

impl AgentRuntimeDirectory for PgAgentRuntimeDirectory {
    async fn runtime_for(&self, bot_id: BotId) -> Result<Option<AgentRuntimeConfig>> {
        if let Some((_, runtime)) = self.fixed.iter().find(|(fixed, _)| *fixed == bot_id) {
            return Ok(Some(runtime.clone()));
        }

        let agent =
            self.repo.get_agent(bot_id).await.map_err(|error| {
                HarnessError::RuntimeDirectory(rootcause::report!(error).into())
            })?;
        let Some(agent) = agent.filter(|agent| agent.bot.has_agent) else {
            return Ok(None);
        };
        let kind = AgentKind::for_agent(bot_id, &agent.harness)?;
        Ok(Some(AgentRuntimeConfig {
            kind,
            model: agent.default_model,
            harness: agent.harness,
            instructions: agent.instructions,
            mcp_servers: agent.mcp,
        }))
    }
}
