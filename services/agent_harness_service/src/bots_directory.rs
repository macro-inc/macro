//! Postgres-backed [`BotDirectory`] for the agent-session create route.
//!
//! A composition-root adapter: the port in `agent_session` asks for the few
//! facts that gate opening sessions, and this answers them from the bots
//! repo without either domain crate growing a dependency on `bots`.

use agent_harness_core::model::AgentKind;
use bot_id::BotId;
use bots_core::ports::BotRepo;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use harnesses_core::ports::HarnessTeamAgents;
use macro_user_id::user_id::MacroUserIdStr;
use {agent_session_core::error::AgentSessionError, agent_session_core::error::Result};
use {
    agent_session_core::ports::BotDirectory, agent_session_core::ports::BotFacts,
    agent_session_core::ports::ManagedAgentProfile,
};
use {
    bots_core::models::AgentChannelScope, bots_core::models::BotKind, bots_core::models::BotOwner,
};

use crate::computers::PgHarnessService;

/// [`BotDirectory`] over the bots table, and the harness service for which
/// harnesses are agent teammates' computers.
#[derive(Clone)]
pub struct PgBotDirectory {
    repo: PgBotsRepo,
    harnesses: PgHarnessService,
}

impl PgBotDirectory {
    /// Wrap a bots repo and the harness service.
    pub fn new(repo: PgBotsRepo, harnesses: PgHarnessService) -> Self {
        Self { repo, harnesses }
    }
}

impl BotDirectory for PgBotDirectory {
    async fn bot_facts(&self, bot: BotId) -> Result<Option<BotFacts>> {
        let Some(row) = self
            .repo
            .get_bot(bot)
            .await
            .map_err(AgentSessionError::Unknown)?
        else {
            return Ok(None);
        };
        let (owner_user_id, owner_team_id) = match row.owner {
            Some(BotOwner::User { user_id }) => {
                let owner = MacroUserIdStr::try_from(user_id).map_err(|error| {
                    AgentSessionError::Unknown(anyhow::anyhow!(
                        "bot has an unparseable owner: {error}"
                    ))
                })?;
                (Some(owner), None)
            }
            Some(BotOwner::Team { team_id }) => (None, Some(team_id)),
            None => (None, None),
        };
        let (is_managed, harness_id, managed_profile, selected_channels) = if row.has_agent {
            let agent = self
                .repo
                .get_agent(bot)
                .await
                .map_err(AgentSessionError::Unknown)?;
            let harness_id = agent.as_ref().and_then(|agent| agent.harness_id);
            let kind = match &agent {
                Some(agent) => AgentKind::for_agent(bot, &agent.harness)
                    .map_err(|error| AgentSessionError::Unknown(error.into()))?,
                None => AgentKind::of(bot),
            };
            let is_managed = kind.is_managed();
            let selected_channels = agent
                .as_ref()
                .is_some_and(|agent| agent.channel_scope == AgentChannelScope::Selected);
            let managed_profile = agent.map(|agent| ManagedAgentProfile {
                model: agent.default_model,
                harness: agent.harness,
                instructions: agent.instructions,
                mcp_servers: agent.mcp,
            });
            (is_managed, harness_id, managed_profile, selected_channels)
        } else {
            (false, None, None, false)
        };
        let on_team_agent_computer = match harness_id {
            Some(harness_id) => self
                .harnesses
                .harness_team_agent(harness_id)
                .await
                .map_err(|error| AgentSessionError::Unknown(error.into()))?
                .is_some(),
            None => false,
        };
        Ok(Some(BotFacts {
            has_agent: row.has_agent,
            is_managed,
            is_system: row.kind == BotKind::System,
            owner_user_id,
            owner_team_id,
            harness_id,
            on_team_agent_computer,
            managed_profile,
            selected_channels,
        }))
    }

    async fn user_has_team(
        &self,
        user: MacroUserIdStr<'static>,
        team_id: macro_uuid::Uuid,
    ) -> Result<bool> {
        self.repo
            .user_has_team(user, team_id)
            .await
            .map_err(AgentSessionError::Unknown)
    }

    async fn user_shares_channel_with_bot(
        &self,
        user: MacroUserIdStr<'static>,
        bot_id: BotId,
    ) -> Result<bool> {
        self.repo
            .user_shares_channel_with_bot(user, bot_id)
            .await
            .map_err(AgentSessionError::Unknown)
    }
}
