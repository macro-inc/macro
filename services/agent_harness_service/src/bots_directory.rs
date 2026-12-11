//! Postgres-backed [`BotDirectory`] for the agent-session create route.
//!
//! A composition-root adapter: the port in `agent_session` asks for the few
//! facts that gate opening sessions, and this answers them from the bots
//! repo without either domain crate growing a dependency on `bots`.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use agent_harness_core::model::AgentKind;
use bot_id::BotId;
use bots_core::models::{
    Agent, AgentChannelScope, AgentMcpServers, Bot, BotKind, BotOwner, CreateAgentRequest,
};
use bots_core::ports::{BotError, BotRepo, BotService, HarnessAssignments};
use bots_outbound::pg_bots_repo::PgBotsRepo;
use harness_id::HarnessId;
use harnesses_core::ports::{HarnessRepo, HarnessTeamAgents};
use harnesses_outbound::pg_harness_repo::PgHarnessRepo;
use macro_user_id::user_id::MacroUserIdStr;
use {agent_session_core::error::AgentSessionError, agent_session_core::error::Result};
use {
    agent_session_core::ports::BotDirectory, agent_session_core::ports::BotFacts,
    agent_session_core::ports::ManagedAgentProfile,
};

use crate::computers::PgHarnessService;
use crate::computers::default_agent::{DEFAULT_MODEL, unique_handle};

#[cfg(test)]
mod test;

/// Minimal storage boundary for [`PgBotDirectory`] so default-bot selection,
/// provisioning, and per-harness concurrency locking are directly unit-testable.
pub(crate) trait DirectoryStore: Send + Sync + 'static {
    fn get_bot(&self, bot_id: BotId) -> impl Future<Output = Result<Option<Bot>>> + Send;

    fn get_agent(&self, bot_id: BotId) -> impl Future<Output = Result<Option<Agent>>> + Send;

    fn bots_on_harness(
        &self,
        harness: HarnessId,
    ) -> impl Future<Output = Result<Vec<BotId>>> + Send;

    fn user_has_team(
        &self,
        user: MacroUserIdStr<'static>,
        team_id: macro_uuid::Uuid,
    ) -> impl Future<Output = Result<bool>> + Send;

    fn user_shares_channel_with_bot(
        &self,
        user: MacroUserIdStr<'static>,
        bot_id: BotId,
    ) -> impl Future<Output = Result<bool>> + Send;

    fn harness_team_agent(
        &self,
        harness: HarnessId,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>>> + Send;

    fn harness_name(
        &self,
        harness: HarnessId,
    ) -> impl Future<Output = Result<Option<String>>> + Send;

    fn list_agents(
        &self,
        owner: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<Agent>>> + Send;

    fn create_agent(
        &self,
        owner: MacroUserIdStr<'static>,
        request: CreateAgentRequest,
    ) -> impl Future<Output = Result<Agent>> + Send;

    /// Best-effort cross-replica lease guarding zero-bot provisioning for `harness`.
    /// Returns `Ok(Some(token))` if acquired, `Ok(None)` if currently held by another
    /// replica, or `Err` if the lock backend is unavailable.
    fn try_acquire_provision_lock(
        &self,
        harness: HarnessId,
    ) -> impl Future<Output = std::result::Result<Option<String>, anyhow::Error>> + Send;

    /// Release a previously acquired cross-replica provisioning lease.
    fn release_provision_lock(
        &self,
        harness: HarnessId,
        token: String,
    ) -> impl Future<Output = ()> + Send;
}

const DEFAULT_BOT_LOCK_TTL_SECS: u64 = 15;
const DEFAULT_BOT_LOCK_POLL_INTERVAL: Duration = Duration::from_millis(50);
const DEFAULT_BOT_LOCK_MAX_WAIT: Duration = Duration::from_secs(3);

fn default_bot_lock_key(harness: HarnessId) -> String {
    format!("agent-harness.default-bot-lock.{harness}")
}

/// Postgres-backed [`DirectoryStore`] over bots and harnesses repositories,
/// plus Redis for cross-replica default-bot provisioning serialization.
#[derive(Clone)]
pub struct PgDirectoryStore<Service> {
    repo: PgBotsRepo,
    harnesses: PgHarnessService,
    harness_repo: PgHarnessRepo,
    bot_service: Service,
    redis: redis::Client,
}

impl<Service: BotService> DirectoryStore for PgDirectoryStore<Service> {
    async fn get_bot(&self, bot_id: BotId) -> Result<Option<Bot>> {
        self.repo
            .get_bot(bot_id)
            .await
            .map_err(AgentSessionError::Unknown)
    }

    async fn get_agent(&self, bot_id: BotId) -> Result<Option<Agent>> {
        self.repo
            .get_agent(bot_id)
            .await
            .map_err(AgentSessionError::Unknown)
    }

    async fn bots_on_harness(&self, harness: HarnessId) -> Result<Vec<BotId>> {
        self.repo
            .bots_on_harness(harness)
            .await
            .map_err(|error| AgentSessionError::Unknown(error.into()))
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

    async fn harness_team_agent(
        &self,
        harness: HarnessId,
    ) -> Result<Option<MacroUserIdStr<'static>>> {
        self.harnesses
            .harness_team_agent(harness)
            .await
            .map_err(|error| AgentSessionError::Unknown(error.into()))
    }

    async fn harness_name(&self, harness: HarnessId) -> Result<Option<String>> {
        let record = self
            .harness_repo
            .get_harness(harness)
            .await
            .map_err(AgentSessionError::Unknown)?;
        Ok(record.map(|harness| harness.name))
    }

    async fn list_agents(&self, owner: MacroUserIdStr<'static>) -> Result<Vec<Agent>> {
        self.bot_service
            .list_agents(owner)
            .await
            .map_err(|error| AgentSessionError::Unknown(error.into()))
    }

    async fn create_agent(
        &self,
        owner: MacroUserIdStr<'static>,
        request: CreateAgentRequest,
    ) -> Result<Agent> {
        self.bot_service
            .create_agent(owner, request)
            .await
            .map_err(|error| match error {
                BotError::AgentTeammateComputer => AgentSessionError::TeamAgentComputer,
                BotError::Unauthorized => AgentSessionError::Forbidden,
                other => AgentSessionError::Unknown(other.into()),
            })
    }

    async fn try_acquire_provision_lock(
        &self,
        harness: HarnessId,
    ) -> std::result::Result<Option<String>, anyhow::Error> {
        let token = macro_uuid::Uuid::new_v4().to_string();
        let key = default_bot_lock_key(harness);
        let mut connection = self.redis.get_multiplexed_async_connection().await?;
        let acquired: Option<String> = redis::cmd("SET")
            .arg(&key)
            .arg(&token)
            .arg("NX")
            .arg("EX")
            .arg(DEFAULT_BOT_LOCK_TTL_SECS)
            .query_async(&mut connection)
            .await?;
        Ok(acquired.map(|_| token))
    }

    async fn release_provision_lock(&self, harness: HarnessId, token: String) {
        let key = default_bot_lock_key(harness);
        let script = redis::Script::new(
            r#"
            if redis.call('GET', KEYS[1]) == ARGV[1] then
                return redis.call('DEL', KEYS[1])
            else
                return 0
            end
            "#,
        );
        let result: std::result::Result<(), redis::RedisError> = async {
            let mut connection = self.redis.get_multiplexed_async_connection().await?;
            script
                .key(&key)
                .arg(&token)
                .invoke_async(&mut connection)
                .await
        }
        .await;
        if let Err(error) = result {
            tracing::warn!(?error, %harness, "failed to release default-bot Redis lock");
        }
    }
}

/// [`BotDirectory`] over the bots table, the harness service for which
/// harnesses are agent teammates' computers, and the bot service for
/// auto-provisioning a harness's default personal coding agent when it has none.
pub struct PgBotDirectory<Store> {
    store: Store,
    default_bot_locks: Arc<Mutex<HashMap<HarnessId, Weak<tokio::sync::Mutex<()>>>>>,
}

impl<Store: Clone> Clone for PgBotDirectory<Store> {
    fn clone(&self) -> Self {
        Self {
            store: self.store.clone(),
            default_bot_locks: Arc::clone(&self.default_bot_locks),
        }
    }
}

impl<Service> PgBotDirectory<PgDirectoryStore<Service>> {
    /// Wrap a bots repo, the harness service, the harness repo, the bot service,
    /// and a Redis client for cross-replica default-bot provisioning locks.
    pub fn new(
        repo: PgBotsRepo,
        harnesses: PgHarnessService,
        harness_repo: PgHarnessRepo,
        bot_service: Service,
        redis: redis::Client,
    ) -> Self {
        Self::with_store(PgDirectoryStore {
            repo,
            harnesses,
            harness_repo,
            bot_service,
            redis,
        })
    }
}

impl<Store> PgBotDirectory<Store> {
    pub(crate) fn with_store(store: Store) -> Self {
        Self {
            store,
            default_bot_locks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn harness_lock(&self, harness: HarnessId) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = self
            .default_bot_locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        locks.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = locks.get(&harness).and_then(Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(tokio::sync::Mutex::new(()));
        locks.insert(harness, Arc::downgrade(&lock));
        lock
    }
}

impl<Store: DirectoryStore> PgBotDirectory<Store> {
    /// Find an active external personal agent owned by `owner` and bound to
    /// `harness`, preferring the oldest by `(created_at, id)` for stability.
    async fn find_bound_personal_bot(
        &self,
        harness: HarnessId,
        owner: &MacroUserIdStr<'_>,
    ) -> Result<Option<BotId>> {
        let bound = self.store.bots_on_harness(harness).await?;
        let mut selected: Option<((chrono::DateTime<chrono::Utc>, macro_uuid::Uuid), BotId)> = None;
        for bot_id in bound {
            let Some(bot) = self.store.get_bot(bot_id).await? else {
                continue;
            };
            if !bot.has_agent {
                continue;
            }
            let is_personal_owner = matches!(
                &bot.owner,
                Some(BotOwner::User { user_id }) if user_id == owner.as_ref()
            );
            if !is_personal_owner {
                continue;
            }
            let Some(agent) = self.store.get_agent(bot_id).await? else {
                continue;
            };
            if agent.harness_id != Some(harness) {
                continue;
            }
            if AgentKind::for_agent(bot_id, &agent.harness)
                .map_err(|error| AgentSessionError::Unknown(error.into()))?
                .is_managed()
            {
                continue;
            }
            let key = (bot.created_at, bot_id.as_uuid());
            if selected.is_none_or(|(current, _)| key < current) {
                selected = Some((key, bot_id));
            }
        }
        Ok(selected.map(|(_, bot_id)| bot_id))
    }
}

impl<Store: DirectoryStore> BotDirectory for PgBotDirectory<Store> {
    async fn bot_facts(&self, bot: BotId) -> Result<Option<BotFacts>> {
        let Some(row) = self.store.get_bot(bot).await? else {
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
            let agent = self.store.get_agent(bot).await?;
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
            Some(harness_id) => self.store.harness_team_agent(harness_id).await?.is_some(),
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
        self.store.user_has_team(user, team_id).await
    }

    async fn user_shares_channel_with_bot(
        &self,
        user: MacroUserIdStr<'static>,
        bot_id: BotId,
    ) -> Result<bool> {
        self.store.user_shares_channel_with_bot(user, bot_id).await
    }

    async fn resolve_or_create_harness_default_bot(
        &self,
        harness: HarnessId,
        owner: MacroUserIdStr<'static>,
    ) -> Result<BotId> {
        if self.store.harness_team_agent(harness).await?.is_some() {
            return Err(AgentSessionError::TeamAgentComputer);
        }

        if let Some(bot_id) = self.find_bound_personal_bot(harness, &owner).await? {
            return Ok(bot_id);
        }

        // Serialize provisioning per harness within this replica, and acquire a
        // short cross-replica Redis lease so concurrent zero-bot opens across
        // ECS replicas still create a single default personal coding bot.
        let lock = self.harness_lock(harness);
        let _guard = lock.lock().await;
        if let Some(bot_id) = self.find_bound_personal_bot(harness, &owner).await? {
            return Ok(bot_id);
        }

        let deadline = tokio::time::Instant::now() + DEFAULT_BOT_LOCK_MAX_WAIT;
        let provision_token = loop {
            match self.store.try_acquire_provision_lock(harness).await {
                Ok(Some(token)) => break Some(token),
                Ok(None) => {
                    if tokio::time::Instant::now() >= deadline {
                        tracing::warn!(
                            %harness,
                            "timed out waiting for peer replica default-bot provisioning lock"
                        );
                        break None;
                    }
                    tokio::time::sleep(DEFAULT_BOT_LOCK_POLL_INTERVAL).await;
                    if let Some(bot_id) = self.find_bound_personal_bot(harness, &owner).await? {
                        return Ok(bot_id);
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        ?error,
                        %harness,
                        "default-bot Redis lock unavailable; falling back to local lock"
                    );
                    break None;
                }
            }
        };

        let result = async {
            if let Some(bot_id) = self.find_bound_personal_bot(harness, &owner).await? {
                return Ok(bot_id);
            }

            let Some(harness_name) = self.store.harness_name(harness).await? else {
                return Err(AgentSessionError::Forbidden);
            };
            let trimmed = harness_name.trim();
            let name = if trimmed.is_empty() {
                "Agent".to_owned()
            } else {
                trimmed.to_owned()
            };
            let taken: HashSet<String> = self
                .store
                .list_agents(owner.clone())
                .await?
                .into_iter()
                .map(|agent| agent.bot.handle)
                .collect();
            let handle = unique_handle(&name, &taken);

            let agent = self
                .store
                .create_agent(
                    owner,
                    CreateAgentRequest {
                        team_id: None,
                        harness_id: Some(harness),
                        name,
                        handle,
                        description: None,
                        avatar_url: None,
                        instructions: String::new(),
                        harness: harness_id::MACROD_HARNESS_SLUG.to_owned(),
                        default_model: DEFAULT_MODEL.to_owned(),
                        channel_scope: AgentChannelScope::All,
                        channel_ids: Vec::new(),
                        mcp: AgentMcpServers::default(),
                        auto_accept_permissions: None,
                        is_coding: true,
                    },
                )
                .await?;
            Ok(agent.bot.id)
        }
        .await;

        if let Some(token) = provision_token {
            self.store.release_provision_lock(harness, token).await;
        }
        result
    }
}
