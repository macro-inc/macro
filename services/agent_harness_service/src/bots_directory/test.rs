use super::*;
use bots_core::models::{Agent, Bot, BotKind, BotOwner};
use chrono::{TimeZone, Utc};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::Notify;
use uuid::Uuid;

const OWNER: &str = "macro|owner@example.com";
const OTHER_USER: &str = "macro|other@example.com";

#[derive(Default)]
struct FakeState {
    harnesses: HashMap<HarnessId, String>,
    team_agent_harnesses: HashSet<HarnessId>,
    /// All bot IDs ever bound to a harness (including soft-deleted bots,
    /// mirroring `agent_configs`).
    bound_ids: HashMap<HarnessId, Vec<BotId>>,
    /// Active bots (absent once soft-deleted).
    bots: HashMap<BotId, Bot>,
    agents: HashMap<BotId, Agent>,
    created_requests: Vec<CreateAgentRequest>,
    provision_locks: HashMap<HarnessId, String>,
}

#[derive(Clone, Default)]
struct FakeStore {
    state: Arc<Mutex<FakeState>>,
    create_started: Option<Arc<Notify>>,
    create_release: Option<Arc<Notify>>,
    third_bound_lookup: Option<Arc<Notify>>,
    lock_contended: Option<Arc<Notify>>,
    bound_lookups: Arc<AtomicUsize>,
    create_calls: Arc<AtomicUsize>,
}

impl FakeStore {
    fn with_harness(harness: HarnessId, name: &str) -> Self {
        let store = Self::default();
        store
            .state
            .lock()
            .unwrap()
            .harnesses
            .insert(harness, name.to_owned());
        store
    }

    fn insert_agent(
        &self,
        bot_id: BotId,
        owner: BotOwner,
        harness_id: Option<HarnessId>,
        harness_slug: &str,
        handle: &str,
        created_at_secs: i64,
    ) {
        let now = Utc.timestamp_opt(created_at_secs, 0).unwrap();
        let bot = Bot {
            id: bot_id,
            kind: BotKind::Owned,
            owner: Some(owner),
            name: handle.to_owned(),
            handle: handle.to_owned(),
            description: None,
            avatar_url: None,
            created_by: Some(OWNER.to_owned()),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            has_agent: true,
        };
        let agent = Agent {
            bot: bot.clone(),
            instructions: String::new(),
            harness: harness_slug.to_owned(),
            harness_id,
            default_model: DEFAULT_MODEL.to_owned(),
            channel_scope: AgentChannelScope::All,
            channel_ids: Vec::new(),
            mcp: AgentMcpServers::default(),
            auto_accept_permissions: None,
            is_coding: true,
            stopped_reason: None,
        };
        let mut state = self.state.lock().unwrap();
        if let Some(harness) = harness_id {
            state.bound_ids.entry(harness).or_default().push(bot_id);
        }
        state.bots.insert(bot_id, bot);
        state.agents.insert(bot_id, agent);
    }

    fn soft_delete_bot(&self, bot_id: BotId) {
        // Mirrors `delete_bot`: `bots` filters `deleted_at IS NULL` while
        // `agent_configs` still retains the `harness_id` row.
        self.state.lock().unwrap().bots.remove(&bot_id);
    }
}

impl DirectoryStore for FakeStore {
    async fn get_bot(&self, bot_id: BotId) -> Result<Option<Bot>> {
        Ok(self.state.lock().unwrap().bots.get(&bot_id).cloned())
    }

    async fn get_agent(&self, bot_id: BotId) -> Result<Option<Agent>> {
        Ok(self.state.lock().unwrap().agents.get(&bot_id).cloned())
    }

    async fn bots_on_harness(&self, harness: HarnessId) -> Result<Vec<BotId>> {
        let lookup = self.bound_lookups.fetch_add(1, Ordering::SeqCst) + 1;
        if lookup == 3
            && let Some(notify) = &self.third_bound_lookup
        {
            notify.notify_one();
        }
        Ok(self
            .state
            .lock()
            .unwrap()
            .bound_ids
            .get(&harness)
            .cloned()
            .unwrap_or_default())
    }

    async fn user_has_team(&self, _user: MacroUserIdStr<'static>, _team_id: Uuid) -> Result<bool> {
        Ok(false)
    }

    async fn user_shares_channel_with_bot(
        &self,
        _user: MacroUserIdStr<'static>,
        _bot_id: BotId,
    ) -> Result<bool> {
        Ok(false)
    }

    async fn harness_team_agent(
        &self,
        harness: HarnessId,
    ) -> Result<Option<MacroUserIdStr<'static>>> {
        if self
            .state
            .lock()
            .unwrap()
            .team_agent_harnesses
            .contains(&harness)
        {
            return Ok(Some(
                MacroUserIdStr::try_from("macro|teammate@example.com".to_owned()).unwrap(),
            ));
        }
        Ok(None)
    }

    async fn harness_name(&self, harness: HarnessId) -> Result<Option<String>> {
        Ok(self.state.lock().unwrap().harnesses.get(&harness).cloned())
    }

    async fn list_agents(&self, _owner: MacroUserIdStr<'static>) -> Result<Vec<Agent>> {
        let state = self.state.lock().unwrap();
        // Mirrors `PgBotsRepo::list_manageable_agents` (`b.deleted_at IS NULL`).
        Ok(state
            .agents
            .iter()
            .filter(|(bot_id, _)| state.bots.contains_key(bot_id))
            .map(|(_, agent)| agent.clone())
            .collect())
    }

    async fn create_agent(
        &self,
        owner: MacroUserIdStr<'static>,
        request: CreateAgentRequest,
    ) -> Result<Agent> {
        self.create_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(started) = &self.create_started {
            started.notify_one();
        }
        if let Some(release) = &self.create_release {
            release.notified().await;
        }
        let bot_id = BotId::new_from_uuid(Uuid::new_v4());
        let now = Utc::now();
        let bot = Bot {
            id: bot_id,
            kind: BotKind::Owned,
            owner: Some(BotOwner::User {
                user_id: owner.as_ref().to_owned(),
            }),
            name: request.name.clone(),
            handle: request.handle.clone(),
            description: request.description.clone(),
            avatar_url: request.avatar_url.clone(),
            created_by: Some(owner.as_ref().to_owned()),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            has_agent: true,
        };
        let agent = Agent {
            bot: bot.clone(),
            instructions: request.instructions.clone(),
            harness: request.harness.clone(),
            harness_id: request.harness_id,
            default_model: request.default_model.clone(),
            channel_scope: request.channel_scope,
            channel_ids: request.channel_ids.clone(),
            mcp: request.mcp.clone(),
            auto_accept_permissions: request.auto_accept_permissions,
            is_coding: request.is_coding,
            stopped_reason: None,
        };
        let mut state = self.state.lock().unwrap();
        state.created_requests.push(request);
        if let Some(harness) = agent.harness_id {
            state.bound_ids.entry(harness).or_default().push(bot_id);
        }
        state.bots.insert(bot_id, bot);
        state.agents.insert(bot_id, agent.clone());
        Ok(agent)
    }

    async fn try_acquire_provision_lock(
        &self,
        harness: HarnessId,
    ) -> std::result::Result<Option<String>, anyhow::Error> {
        let mut state = self.state.lock().unwrap();
        if state.provision_locks.contains_key(&harness) {
            drop(state);
            if let Some(notify) = &self.lock_contended {
                notify.notify_one();
            }
            return Ok(None);
        }
        let token = Uuid::new_v4().to_string();
        state.provision_locks.insert(harness, token.clone());
        Ok(Some(token))
    }

    async fn release_provision_lock(&self, harness: HarnessId, token: String) {
        let mut state = self.state.lock().unwrap();
        if state
            .provision_locks
            .get(&harness)
            .is_some_and(|current| current == &token)
        {
            state.provision_locks.remove(&harness);
        }
    }
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(OWNER.to_owned()).unwrap()
}

#[tokio::test]
async fn zero_bot_harness_provisions_personal_coding_bot_once_under_concurrency() {
    let harness_id = HarnessId::TEST_A;
    let create_started = Arc::new(Notify::new());
    let create_release = Arc::new(Notify::new());
    let third_bound_lookup = Arc::new(Notify::new());
    let mut store = FakeStore::with_harness(harness_id, "Dev Laptop");
    store.create_started = Some(Arc::clone(&create_started));
    store.create_release = Some(Arc::clone(&create_release));
    store.third_bound_lookup = Some(Arc::clone(&third_bound_lookup));
    let dir = PgBotDirectory::with_store(store.clone());

    let first_dir = dir.clone();
    let second_dir = dir.clone();
    let first = tokio::spawn(async move {
        first_dir
            .resolve_or_create_harness_default_bot(harness_id, owner())
            .await
    });
    create_started.notified().await;

    let second = tokio::spawn(async move {
        second_dir
            .resolve_or_create_harness_default_bot(harness_id, owner())
            .await
    });
    // Wait until the second call finishes its unlocked fast-path check and sees
    // 0 bound bots, proving it must rely on the per-harness mutex re-check.
    third_bound_lookup.notified().await;
    create_release.notify_waiters();

    let first_id = first.await.unwrap().unwrap();
    let second_id = second.await.unwrap().unwrap();
    assert_eq!(first_id, second_id);
    assert_eq!(store.create_calls.load(Ordering::SeqCst), 1);

    // Subsequent call reuses the provisioned bot on the fast path.
    let third_id = dir
        .resolve_or_create_harness_default_bot(harness_id, owner())
        .await
        .unwrap();
    assert_eq!(third_id, first_id);
    assert_eq!(store.create_calls.load(Ordering::SeqCst), 1);

    let state = store.state.lock().unwrap();
    assert_eq!(state.created_requests.len(), 1);
    let created = &state.created_requests[0];
    assert_eq!(created.team_id, None);
    assert_eq!(created.harness_id, Some(harness_id));
    assert_eq!(created.name, "Dev Laptop");
    assert_eq!(created.handle, "dev-laptop");
    assert_eq!(created.harness, harness_id::MACROD_HARNESS_SLUG);
    assert_eq!(created.default_model, DEFAULT_MODEL);
    assert!(created.is_coding);
}

#[tokio::test]
async fn prefers_existing_personal_bot_owned_by_harness_owner() {
    let harness_id = HarnessId::TEST_A;
    let store = FakeStore::with_harness(harness_id, "Workstation");

    // Team bot and another user's personal bot bound earlier must be ignored
    // in favor of the harness owner's personal bot.
    store.insert_agent(
        BotId::new_from_uuid(Uuid::new_v4()),
        BotOwner::Team {
            team_id: Uuid::new_v4(),
        },
        Some(harness_id),
        harness_id::MACROD_HARNESS_SLUG,
        "team-bot",
        10,
    );
    store.insert_agent(
        BotId::new_from_uuid(Uuid::new_v4()),
        BotOwner::User {
            user_id: OTHER_USER.to_owned(),
        },
        Some(harness_id),
        harness_id::MACROD_HARNESS_SLUG,
        "other-bot",
        20,
    );
    let personal_old = BotId::new_from_uuid(Uuid::new_v4());
    let personal_new = BotId::new_from_uuid(Uuid::new_v4());
    store.insert_agent(
        personal_new,
        BotOwner::User {
            user_id: OWNER.to_owned(),
        },
        Some(harness_id),
        harness_id::MACROD_HARNESS_SLUG,
        "personal-new",
        40,
    );
    store.insert_agent(
        personal_old,
        BotOwner::User {
            user_id: OWNER.to_owned(),
        },
        Some(harness_id),
        harness_id::MACROD_HARNESS_SLUG,
        "personal-old",
        30,
    );

    let dir = PgBotDirectory::with_store(store.clone());
    let resolved = dir
        .resolve_or_create_harness_default_bot(harness_id, owner())
        .await
        .unwrap();
    assert_eq!(resolved, personal_old);
    assert_eq!(store.create_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn soft_deleted_bound_bot_is_ignored_and_handle_collisions_suffix() {
    let harness_id = HarnessId::TEST_A;
    let store = FakeStore::with_harness(harness_id, "Desk Box");

    let deleted_bot = BotId::new_from_uuid(Uuid::new_v4());
    store.insert_agent(
        deleted_bot,
        BotOwner::User {
            user_id: OWNER.to_owned(),
        },
        Some(harness_id),
        harness_id::MACROD_HARNESS_SLUG,
        "old-desk-box",
        10,
    );
    store.soft_delete_bot(deleted_bot);

    // An active personal bot (unbound to this harness) already claims "desk-box",
    // matching `list_manageable_agents` (`b.deleted_at IS NULL`).
    store.insert_agent(
        BotId::new_from_uuid(Uuid::new_v4()),
        BotOwner::User {
            user_id: OWNER.to_owned(),
        },
        None,
        harness_id::MACROD_HARNESS_SLUG,
        "desk-box",
        20,
    );

    let dir = PgBotDirectory::with_store(store.clone());
    let provisioned = dir
        .resolve_or_create_harness_default_bot(harness_id, owner())
        .await
        .unwrap();
    assert_ne!(provisioned, deleted_bot);
    let state = store.state.lock().unwrap();
    assert_eq!(state.created_requests[0].handle, "desk-box-2");
}

#[tokio::test]
async fn non_ascii_harness_name_falls_back_to_valid_agent_handle() {
    let harness_id = HarnessId::TEST_A;
    let store = FakeStore::with_harness(harness_id, "---");
    let dir = PgBotDirectory::with_store(store.clone());

    dir.resolve_or_create_harness_default_bot(harness_id, owner())
        .await
        .unwrap();
    let state = store.state.lock().unwrap();
    assert_eq!(state.created_requests[0].handle, "agent");
}

#[tokio::test]
async fn team_agent_computer_harness_is_refused() {
    let harness_id = HarnessId::TEST_A;
    let store = FakeStore::with_harness(harness_id, "Teammate Box");
    store
        .state
        .lock()
        .unwrap()
        .team_agent_harnesses
        .insert(harness_id);
    let dir = PgBotDirectory::with_store(store.clone());

    let error = dir
        .resolve_or_create_harness_default_bot(harness_id, owner())
        .await
        .expect_err("teammate computer must be refused");
    assert!(matches!(error, AgentSessionError::TeamAgentComputer));
    assert_eq!(store.create_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn two_replicas_sharing_store_provision_default_bot_once_via_distributed_lock() {
    let harness_id = HarnessId::TEST_A;
    let create_started = Arc::new(Notify::new());
    let create_release = Arc::new(Notify::new());
    let lock_contended = Arc::new(Notify::new());
    let mut store = FakeStore::with_harness(harness_id, "Cloud Desk");
    store.create_started = Some(Arc::clone(&create_started));
    store.create_release = Some(Arc::clone(&create_release));
    store.lock_contended = Some(Arc::clone(&lock_contended));

    // Two distinct PgBotDirectory instances model two separate ECS replicas
    // with independent process-local mutexes sharing only the external store/Redis.
    let replica_a = PgBotDirectory::with_store(store.clone());
    let replica_b = PgBotDirectory::with_store(store.clone());

    let first = tokio::spawn(async move {
        replica_a
            .resolve_or_create_harness_default_bot(harness_id, owner())
            .await
    });
    create_started.notified().await;

    let second = tokio::spawn(async move {
        replica_b
            .resolve_or_create_harness_default_bot(harness_id, owner())
            .await
    });
    // Wait until Replica B hits the shared distributed lock held by Replica A.
    lock_contended.notified().await;
    create_release.notify_waiters();

    let first_id = first.await.unwrap().unwrap();
    let second_id = second.await.unwrap().unwrap();
    assert_eq!(first_id, second_id);
    assert_eq!(store.create_calls.load(Ordering::SeqCst), 1);
    assert!(
        store.state.lock().unwrap().provision_locks.is_empty(),
        "distributed lock must be released after provisioning"
    );
}
