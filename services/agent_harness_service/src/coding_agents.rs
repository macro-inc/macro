//! Compose coding-agent discovery and dispatch from the owning domain services.

use std::{collections::HashMap, sync::Arc};

use agent_session_core::routines::RoutineSessions;
use agent_session_core::updates::CodingAgentUpdatesRepo;
use axum::Router;
use bots_core::ports::BotService;
use codex_connection_core::ConnectionService;
use harness_id::{HarnessId, HarnessSlug};
use harnesses_core::ports::HarnessRepo;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use {
    agent_session_core::coding_agents::CodingAgent,
    agent_session_core::coding_agents::CodingAgentCandidate,
    agent_session_core::coding_agents::CodingAgentDirectory,
    agent_session_core::coding_agents::CodingAgentError,
    agent_session_core::coding_agents::CodingAgentServiceImpl,
};
use {
    agent_session_inbound::coding_agents::CodingAgentsState,
    agent_session_inbound::coding_agents::coding_agents_router,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

#[cfg(test)]
mod test;

/// Read discoverable agents and connection facts using each owning capability.
pub struct AvailableCodingAgents<Bots, Harnesses> {
    bots: Bots,
    harnesses: Harnesses,
    pool: PgPool,
    codex: Option<Arc<dyn ConnectionService>>,
}

impl<Bots, Harnesses> AvailableCodingAgents<Bots, Harnesses> {
    /// Reuse the same credential stores and domains as interactive sessions.
    pub fn new(
        bots: Bots,
        harnesses: Harnesses,
        pool: PgPool,
        codex: Option<Arc<dyn ConnectionService>>,
    ) -> Self {
        Self {
            bots,
            harnesses,
            pool,
            codex,
        }
    }
}

impl<Bots: BotService, Harnesses: HarnessRepo> CodingAgentDirectory
    for AvailableCodingAgents<Bots, Harnesses>
{
    async fn candidates(
        &self,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<CodingAgentCandidate>, CodingAgentError> {
        let (agents, cursor) = tokio::try_join!(
            async {
                self.bots
                    .list_agents(user_id.clone())
                    .await
                    .map_err(|_| CodingAgentError::OperationFailed)
            },
            async {
                cursor_api_key::store::get_cursor_api_key(&self.pool, user_id.as_ref())
                    .await
                    .map_err(|_| CodingAgentError::OperationFailed)
            },
        )?;
        // A persona whose slug names no runtime is left out, not the list.
        let agents = agents
            .into_iter()
            .filter_map(|agent| match HarnessSlug::parse(&agent.harness) {
                Ok(harness) => Some((agent, harness)),
                Err(error) => {
                    tracing::warn!(
                        table = "agent_configs",
                        bot_id = %agent.bot.id,
                        error = %error,
                        "skipping a coding agent whose harness slug names no runtime"
                    );
                    None
                }
            })
            .collect::<Vec<_>>();
        // Persona visibility is already authorized by the bots domain. A
        // shared-channel persona may use a private harness the caller cannot
        // administer or list, so read only that persona's bound runtime facts.
        let harness_ids = agents
            .iter()
            .filter(|(_, harness)| *harness == HarnessSlug::Macrod)
            .filter_map(|(agent, _)| agent.harness_id)
            .collect::<Vec<_>>();
        let harnesses = connected_harnesses(&self.harnesses, harness_ids).await?;
        let codex_connected = if agents
            .iter()
            .any(|(_, harness)| *harness == HarnessSlug::CodexCloud)
        {
            match &self.codex {
                Some(codex) => {
                    let status = codex
                        .status(user_id.as_ref())
                        .await
                        .map_err(|_| CodingAgentError::OperationFailed)?;
                    codex_available(&status)
                }
                None => false,
            }
        } else {
            false
        };
        let mut candidates = vec![CodingAgentCandidate {
            agent: CodingAgent {
                id: bot_id::CURSOR_BOT_ID.as_uuid(),
                name: bot_id::CURSOR_NAME.into(),
                description: Some("Cursor cloud agents, run with your Cursor account.".into()),
                instructions: String::new(),
                harness: "cursor".into(),
                model: cursor
                    .as_ref()
                    .and_then(|config| config.default_model_id.clone()),
            },
            is_coding: true,
            available: cursor.is_some(),
        }];
        let connections = RuntimeConnections {
            cursor: cursor.is_some(),
            codex: codex_connected,
            harnesses,
        };
        candidates.extend(agents.into_iter().map(|(agent, harness)| {
            let available = connections.available(&harness, agent.harness_id);
            CodingAgentCandidate {
                agent: CodingAgent {
                    id: agent.bot.id.as_uuid(),
                    name: agent.bot.name,
                    description: agent.bot.description,
                    instructions: agent.instructions,
                    harness: agent.harness,
                    model: Some(agent.default_model).filter(|model| !model.trim().is_empty()),
                },
                is_coding: agent.is_coding,
                available,
            }
        }));
        Ok(candidates)
    }
}

async fn connected_harnesses(
    harnesses: &impl HarnessRepo,
    ids: impl IntoIterator<Item = HarnessId>,
) -> Result<HashMap<HarnessId, bool>, CodingAgentError> {
    let mut connected = HashMap::new();
    for id in ids {
        if connected.contains_key(&id) {
            continue;
        }
        let harness = harnesses
            .get_harness(id)
            .await
            .map_err(|_| CodingAgentError::OperationFailed)?;
        connected.insert(id, harness.is_some_and(|harness| harness.connected));
    }
    Ok(connected)
}

fn codex_available(status: &codex_connection_core::ConnectionStatus) -> bool {
    status.connected && status.environment_id.is_some()
}

#[derive(Default)]
struct RuntimeConnections {
    cursor: bool,
    codex: bool,
    harnesses: HashMap<HarnessId, bool>,
}

impl RuntimeConnections {
    fn available(&self, harness: &HarnessSlug, harness_id: Option<HarnessId>) -> bool {
        match harness {
            HarnessSlug::Cursor => self.cursor,
            HarnessSlug::CodexCloud => self.codex,
            HarnessSlug::InMemory | HarnessSlug::MacroInMemory => true,
            HarnessSlug::Macrod => harness_id
                .and_then(|id| self.harnesses.get(&id))
                .copied()
                .unwrap_or(false),
            // Whether a self-hosted runtime is dialed in is not tracked here.
            HarnessSlug::SelfHosted(_) => false,
        }
    }
}

/// Reuse authorized session preparation and the normal first-prompt pipeline.
pub fn router<Directory, Sessions, Updates, Auth>(
    directory: Directory,
    sessions: Sessions,
    updates: Updates,
    authorization: MacroAuthorizationState<Auth>,
) -> Router
where
    Directory: CodingAgentDirectory,
    Sessions: RoutineSessions,
    Updates: CodingAgentUpdatesRepo,
    Auth: MacroAuthorizationService,
{
    coding_agents_router(CodingAgentsState::new(
        Arc::new(CodingAgentServiceImpl::new(directory, sessions, updates)),
        authorization,
    ))
}
