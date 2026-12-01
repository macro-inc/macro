use super::*;
use crate::domain::{
    models::{
        AgentChannelScope, AgentHarnessSelection, AgentMcpServer, AgentMcpServers,
        BotChannelListCaller, BotChannelType, CreateAgentRequest, CreateBotRequest,
        CreateBotTokenRequest, CreateChannelScopedBotRequest, PatchAgentRequest, PatchBotRequest,
        UpdateAgentRequest,
    },
    ports::{BotError, BotService, McpAppCatalog},
    service::{BotServiceImpl, test::TeamAgentHarnesses},
};
use entity_access::domain::models::{
    Entity, EntityAccessReceipt, EntityPermission, EntityType, MemberParticipantRole,
    ParticipantRole,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker::{EventBrokerError, MacroEvent, MacroEventBroker, NoopMacroEventBroker};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::{Arc, Mutex};

mod agent_dm;
mod agent_enabled;
mod channel_announcements;
mod profile_fanout;

const USER_OWNER: &str = "macro|bot-owner@example.com";
const USER_OTHER: &str = "macro|bot-other@example.com";
const TEAM_MEMBER: &str = "macro|bot-team-member@example.com";
const TEAM_ADMIN: &str = "macro|bot-team-admin@example.com";
const TEAM_OWNER: &str = "macro|bot-team-owner@example.com";
const TEAM_OTHER: &str = "macro|bot-team-other@example.com";
fn user_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_string()).expect("valid macro user id")
}

fn channel_member_receipt(
    caller: &str,
    channel_id: Uuid,
) -> EntityAccessReceipt<MemberParticipantRole> {
    EntityAccessReceipt::try_new_authenticated_user(
        user_id(caller),
        Entity {
            entity_id: channel_id.to_string(),
            entity_type: EntityType::Channel,
        },
        EntityPermission::ChannelRole {
            role: ParticipantRole::Member,
        },
    )
    .expect("member role satisfies channel membership")
}

fn create_req(handle: &str) -> CreateBotRequest {
    CreateBotRequest {
        team_id: None,
        name: "Datadog Alerts".to_string(),
        handle: handle.to_string(),
        description: Some("Posts alarm notifications".to_string()),
        avatar_url: None,
        has_agent: None,
    }
}

fn create_channel_scoped_req(handle: &str) -> CreateChannelScopedBotRequest {
    CreateChannelScopedBotRequest {
        team_id: None,
        name: "Datadog Alerts".to_string(),
        handle: handle.to_string(),
        description: Some("Posts alarm notifications".to_string()),
        avatar_url: None,
        token_label: Some("Webhook".to_string()),
        token_expires_at: None,
        has_agent: None,
    }
}

fn create_agent_req(handle: &str, channel_scope: AgentChannelScope) -> CreateAgentRequest {
    CreateAgentRequest {
        team_id: None,
        name: "Bug fixer".to_string(),
        handle: handle.to_string(),
        description: Some("Finds and fixes bugs".to_string()),
        avatar_url: Some("https://static.example/bug-fixer.png".to_string()),
        instructions: "Fix the root cause and add tests.".to_string(),
        harness: "cursor".to_string(),
        harness_id: None,
        default_model: "cursor-small".to_string(),
        channel_scope,
        channel_ids: Vec::new(),
        mcp: AgentMcpServers::OwnerConnections,
        auto_accept_permissions: None,
        is_coding: true,
    }
}

fn update_agent_req(handle: &str, channel_scope: AgentChannelScope) -> UpdateAgentRequest {
    UpdateAgentRequest {
        team_id: None,
        name: "Updated bug fixer".to_string(),
        handle: handle.to_string(),
        description: None,
        avatar_url: None,
        instructions: "Diagnose first, then make the smallest tested fix.".to_string(),
        harness: "in-memory".to_string(),
        harness_id: None,
        default_model: "claude-sonnet-4-5".to_string(),
        channel_scope,
        channel_ids: Vec::new(),
        mcp: AgentMcpServers::OwnerConnections,
        auto_accept_permissions: Some(false),
        is_coding: false,
    }
}

fn service(pool: &PgPool) -> BotServiceImpl<PgBotsRepo, NoopMacroEventBroker, TeamAgentHarnesses> {
    BotServiceImpl::new(
        PgBotsRepo::new(pool.clone()),
        NoopMacroEventBroker,
        TeamAgentHarnesses::default(),
    )
}

/// A directory that knows only the slugs it is given.
struct KnownApps(&'static [&'static str]);

impl McpAppCatalog for KnownApps {
    async fn is_connectable_app(&self, slug: &str) -> Result<bool, BotError> {
        Ok(self.0.contains(&slug))
    }
}

#[derive(Clone, Debug)]
struct PublishedEvent {
    topic: &'static str,
    key: String,
    payload: Value,
}

#[derive(Clone, Default)]
struct RecordingEventBroker {
    published: Arc<Mutex<Vec<PublishedEvent>>>,
    fail_scheduling: bool,
}

impl RecordingEventBroker {
    fn failing() -> Self {
        Self {
            fail_scheduling: true,
            ..Self::default()
        }
    }

    fn events(&self) -> Vec<PublishedEvent> {
        self.published.lock().expect("event lock poisoned").clone()
    }

    /// The events published on the bot topic, without the channel updates
    /// that announce a change of the bots in a channel.
    fn bot_events(&self) -> Vec<PublishedEvent> {
        self.events()
            .into_iter()
            .filter(|event| event.topic == "macro.bots")
            .collect()
    }

    fn clear(&self) {
        self.published.lock().expect("event lock poisoned").clear();
    }
}

impl MacroEventBroker for RecordingEventBroker {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        if self.fail_scheduling {
            return Err(EventBrokerError::Publish(
                "intentional scheduling failure".to_string(),
            ));
        }

        self.published
            .lock()
            .expect("event lock poisoned")
            .push(PublishedEvent {
                topic: event.topic(),
                key: event.key().to_string(),
                payload: serde_json::to_value(event.event())?,
            });
        Ok(tokio::spawn(async { Ok(()) }))
    }
}

fn recording_service(
    pool: &PgPool,
    broker: RecordingEventBroker,
) -> BotServiceImpl<PgBotsRepo, RecordingEventBroker, TeamAgentHarnesses> {
    BotServiceImpl::new(
        PgBotsRepo::new(pool.clone()),
        broker,
        TeamAgentHarnesses::default(),
    )
}

fn assert_event(event: &PublishedEvent, bot_id: BotId, event_type: &str, metadata: Value) {
    assert_eq!(event.topic, "macro.bots");
    assert_eq!(event.key, bot_id.to_string());
    assert_eq!(event.payload["schema_version"], 1);
    assert_eq!(event.payload["event_type"], event_type);
    assert_eq!(event.payload["metadata"], metadata);
}

fn assert_no_token_material(payload: &Value, known_token: Option<&str>) {
    let serialized = serde_json::to_string(payload).expect("event serializes");
    if let Some(known_token) = known_token {
        assert!(!serialized.contains(known_token));
    }
    for forbidden_field in [
        "token",
        "bot_token",
        "bearer_token",
        "token_id",
        "token_hash",
        "token_prefix",
        "token_label",
        "label",
        "token_expires_at",
        "expires_at",
        "last_used_at",
        "revoked_at",
    ] {
        assert!(!serialized.contains(&format!("\"{forbidden_field}\"")));
    }
}

async fn insert_user(pool: &PgPool, user_id: &str) -> anyhow::Result<()> {
    let macro_user_id = Uuid::new_v4();
    let email = user_id.strip_prefix("macro|").unwrap_or(user_id);
    let stripe_customer_id = format!("stripe_{macro_user_id}");

    sqlx::query(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(macro_user_id)
    .bind(email)
    .bind(email)
    .bind(stripe_customer_id)
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ($1, $2, $3)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(user_id)
    .bind(email)
    .bind(macro_user_id)
    .execute(pool)
    .await?;

    Ok(())
}

async fn insert_team_user(
    pool: &PgPool,
    team_id: Uuid,
    user_id: &str,
    role: &str,
) -> anyhow::Result<()> {
    insert_user(pool, user_id).await?;
    sqlx::query!(
        r#"
        INSERT INTO team (id, name, owner_id)
        VALUES ($1, $2, $3)
        ON CONFLICT (id) DO NOTHING
        "#,
        team_id,
        "Platform",
        user_id,
    )
    .execute(pool)
    .await?;

    sqlx::query!(
        r#"
        INSERT INTO team_user (user_id, team_id, team_role)
        VALUES ($1, $2, $3::text::team_role)
        ON CONFLICT (user_id, team_id) DO NOTHING
        "#,
        user_id,
        team_id,
        role,
    )
    .execute(pool)
    .await?;

    Ok(())
}

async fn insert_channel(pool: &PgPool, channel_id: Uuid) -> anyhow::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO comms_channels (id, name, channel_type, owner_id)
        VALUES ($1, $2, 'private'::comms_channel_type, $3)
        "#,
    )
    .bind(channel_id)
    .bind("alarms")
    .bind(USER_OWNER)
    .execute(pool)
    .await?;

    Ok(())
}

async fn insert_channel_member(
    pool: &PgPool,
    channel_id: Uuid,
    user_id: &str,
) -> anyhow::Result<()> {
    insert_channel(pool, channel_id).await?;
    sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, user_id, role, left_at)
        VALUES ($1, $2, 'member'::comms_participant_role, NULL)
        "#,
        channel_id,
        user_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn active_channel_participant_count(
    pool: &PgPool,
    channel_id: Uuid,
    bot_id: BotId,
) -> anyhow::Result<i64> {
    let count = sqlx::query_scalar(
        r#"
        SELECT COUNT(*) AS "count!"
        FROM comms_channel_participants
        WHERE channel_id = $1
          AND user_id = $2
          AND left_at IS NULL
        "#,
    )
    .bind(channel_id)
    .bind(principal_id(bot_id))
    .fetch_one(pool)
    .await?;

    Ok(count)
}

async fn token_last_used_at(
    pool: &PgPool,
    token_id: Uuid,
) -> anyhow::Result<Option<chrono::DateTime<chrono::Utc>>> {
    let last_used_at = sqlx::query_scalar(
        r#"
        SELECT last_used_at
        FROM bot_tokens
        WHERE id = $1
        "#,
    )
    .bind(token_id)
    .fetch_one(pool)
    .await?;

    Ok(last_used_at)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn bot_active_in_channel_returns_true_for_active_membership(
    pool: PgPool,
) -> anyhow::Result<()> {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    insert_channel(&pool, channel_id).await?;
    let repo = PgBotsRepo::new(pool);
    repo.add_bot_to_channel(channel_id, bot_id).await?;

    assert!(repo.bot_active_in_channel(channel_id, bot_id).await?);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn bot_active_in_channel_returns_false_for_non_member(pool: PgPool) -> anyhow::Result<()> {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    insert_channel(&pool, channel_id).await?;
    let repo = PgBotsRepo::new(pool);

    assert!(!repo.bot_active_in_channel(channel_id, bot_id).await?);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn bot_active_in_channel_returns_false_for_soft_deleted_membership(
    pool: PgPool,
) -> anyhow::Result<()> {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    insert_channel(&pool, channel_id).await?;
    let repo = PgBotsRepo::new(pool);
    repo.add_bot_to_channel(channel_id, bot_id).await?;
    assert!(repo.remove_bot_from_channel(channel_id, bot_id).await?);

    assert!(!repo.bot_active_in_channel(channel_id, bot_id).await?);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_user_owned_bot_records_user_owner(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);

    let bot = service
        .create_bot(user_id(USER_OWNER), create_req("datadog"))
        .await?;

    assert_eq!(bot.kind, BotKind::Owned);
    assert_eq!(
        bot.owner,
        Some(BotOwner::User {
            user_id: USER_OWNER.to_string(),
        })
    );
    assert_eq!(bot.created_by.as_deref(), Some(USER_OWNER));
    assert_eq!(bot.handle, "datadog");
    assert!(!bot.has_agent);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn get_owner_profiles_returns_persisted_system_deleted_and_missing(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let mut request = create_req("owner-profile-batch");
    request.avatar_url = Some("https://static.example/owner-profile.png".to_string());
    let bot = service.create_bot(user_id(USER_OWNER), request).await?;
    let missing = BotId::new_from_uuid(Uuid::new_v4());
    let repo = PgBotsRepo::new(pool);

    let profiles = repo
        .get_owner_profiles(&[bot.id, bot_id::MACRO_NEW_BOT_ID, missing])
        .await?;
    let profile = profiles.get(&bot.id).expect("persisted bot owner profile");
    assert_eq!(profile.id, bot.id);
    assert_eq!(profile.name, "Datadog Alerts");
    assert_eq!(
        profile.avatar_url.as_deref(),
        Some("https://static.example/owner-profile.png")
    );
    assert_eq!(profile.deleted_at, None);
    assert_eq!(
        profile.owner,
        Some(BotOwner::User {
            user_id: USER_OWNER.to_string(),
        })
    );
    let system = profiles
        .get(&bot_id::MACRO_NEW_BOT_ID)
        .expect("system bot owner profile");
    assert_eq!(system.name, bot_id::MACRO_AI_NAME);
    assert_eq!(system.avatar_url, None);
    assert_eq!(system.deleted_at, None);
    assert_eq!(system.owner, None);
    assert!(!profiles.contains_key(&missing));

    let ordered = service
        .get_owner_profiles(&[bot.id, bot.id, bot_id::MACRO_NEW_BOT_ID])
        .await?;
    assert_eq!(ordered.len(), 2);
    assert_eq!(ordered[0].id, bot.id);
    assert_eq!(ordered[0].name, "Datadog Alerts");
    assert_eq!(
        ordered[0].owner,
        Some(BotOwner::User {
            user_id: USER_OWNER.to_string(),
        })
    );
    assert_eq!(ordered[1].id, bot_id::MACRO_NEW_BOT_ID);
    assert_eq!(ordered[1].name, bot_id::MACRO_AI_NAME);
    assert_eq!(ordered[1].avatar_url, None);
    assert_eq!(ordered[1].deleted_at, None);
    assert_eq!(ordered[1].owner, None);

    service.delete_bot(user_id(USER_OWNER), bot.id).await?;
    assert!(repo.get_bot(bot.id).await?.is_none());
    let deleted = repo.get_owner_profiles(&[bot.id]).await?;
    let deleted = deleted.get(&bot.id).expect("soft-deleted owner profile");
    assert!(deleted.deleted_at.is_some());
    assert_eq!(
        deleted.owner,
        Some(BotOwner::User {
            user_id: USER_OWNER.to_string(),
        })
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn get_owner_profiles_rejects_more_than_100_ids(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let id = BotId::new_from_uuid(Uuid::new_v4());
    let ids = vec![id; 101];

    let error = service
        .get_owner_profiles(&ids)
        .await
        .expect_err("101 ids exceed the cap");

    match error {
        BotError::BadRequest(message) => {
            assert_eq!(message, "at most 100 bot profile ids may be requested");
        }
        other => panic!("expected BadRequest, got {other:?}"),
    }

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn bot_profiles_batch_persisted_system_deleted_and_missing_bots(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let mut request = create_req("profile-batch");
    request.avatar_url = Some("https://static.example/profile-batch.png".to_string());
    let bot = service.create_bot(user_id(USER_OWNER), request).await?;
    let missing = BotId::new_from_uuid(Uuid::new_v4());
    let repo = PgBotsRepo::new(pool);

    let profiles = repo
        .get_bot_profiles(&[bot.id, bot_id::MACRO_NEW_BOT_ID, missing])
        .await?;
    let profile = profiles.get(&bot.id).expect("persisted bot profile");
    assert_eq!(profile.id, bot.id);
    assert_eq!(profile.name, bot.name);
    assert_eq!(profile.avatar_url, bot.avatar_url);
    assert_eq!(
        profiles
            .get(&bot_id::MACRO_NEW_BOT_ID)
            .expect("system bot profile")
            .name,
        bot_id::MACRO_AI_NAME
    );
    assert!(!profiles.contains_key(&missing));

    service.delete_bot(user_id(USER_OWNER), bot.id).await?;
    assert!(repo.get_bot(bot.id).await?.is_none());
    assert!(
        repo.get_bot_profiles(&[bot.id])
            .await?
            .contains_key(&bot.id)
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn created_agent_round_trips_every_agent_field(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let created = service
        .create_agent(
            user_id(USER_OWNER),
            create_agent_req("bug-fixer", AgentChannelScope::All),
        )
        .await?;

    assert!(created.bot.has_agent);
    assert_eq!(created.bot.handle, "bug-fixer");
    assert_eq!(created.instructions, "Fix the root cause and add tests.");
    assert_eq!(created.harness, "cursor");
    assert_eq!(created.default_model, "cursor-small");
    assert_eq!(created.channel_scope, AgentChannelScope::All);
    assert!(created.channel_ids.is_empty());
    assert_eq!(created.auto_accept_permissions, None);

    let listed = service.list_agents(user_id(USER_OWNER)).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].bot.id, created.bot.id);
    assert_eq!(listed[0].instructions, created.instructions);
    assert_eq!(listed[0].harness, created.harness);
    assert_eq!(listed[0].default_model, created.default_model);
    assert_eq!(listed[0].auto_accept_permissions, None);

    let fetched = PgBotsRepo::new(pool.clone())
        .get_agent(created.bot.id)
        .await?
        .expect("created agent should be addressable by bot id");
    assert_eq!(fetched.bot.id, created.bot.id);
    assert_eq!(fetched.instructions, created.instructions);
    assert_eq!(fetched.harness, created.harness);
    assert_eq!(fetched.default_model, created.default_model);
    assert_eq!(fetched.auto_accept_permissions, None);

    assert!(service.list_agents(user_id(USER_OTHER)).await?.is_empty());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_team_agent_requires_membership_not_admin(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let service = service(&pool);
    let mut request = create_agent_req("member-agent", AgentChannelScope::All);
    request.team_id = Some(team_id);

    let created = service
        .create_agent(user_id(TEAM_MEMBER), request.clone())
        .await?;
    assert_eq!(created.bot.owner, Some(BotOwner::Team { team_id }));
    assert_eq!(created.bot.created_by.as_deref(), Some(TEAM_MEMBER));

    request.handle = "outsider-agent".to_string();
    let error = service
        .create_agent(user_id(TEAM_OTHER), request)
        .await
        .expect_err("a non-member must not create a team agent");
    assert!(matches!(error, BotError::Unauthorized));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_member_can_list_a_team_agent_created_by_someone_else(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_ADMIN, "admin").await?;
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let service = service(&pool);
    let mut create = create_agent_req("team-shared", AgentChannelScope::All);
    create.team_id = Some(team_id);
    let created = service.create_agent(user_id(TEAM_ADMIN), create).await?;

    let listed = service.list_agents(user_id(TEAM_MEMBER)).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].bot.id, created.bot.id);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn channel_co_member_can_list_a_selected_agent_they_can_mention(
    pool: PgPool,
) -> anyhow::Result<()> {
    let channel_id = Uuid::new_v4();
    insert_channel_member(&pool, channel_id, USER_OWNER).await?;
    insert_user(&pool, USER_OTHER).await?;
    sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, user_id, role, left_at)
        VALUES ($1, $2, 'member'::comms_participant_role, NULL)
        "#,
        channel_id,
        USER_OTHER,
    )
    .execute(&pool)
    .await?;

    let service = service(&pool);
    let mut request = create_agent_req("shared-reviewer", AgentChannelScope::Selected);
    request.channel_ids = vec![channel_id];
    let created = service.create_agent(user_id(USER_OWNER), request).await?;

    let listed = service.list_agents(user_id(USER_OTHER)).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].bot.id, created.bot.id);
    assert_eq!(listed[0].bot.handle, "shared-reviewer");

    assert!(service.list_agents(user_id(TEAM_OTHER)).await?.is_empty());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn all_channel_private_agent_is_not_listed_for_a_channel_co_member(
    pool: PgPool,
) -> anyhow::Result<()> {
    let channel_id = Uuid::new_v4();
    insert_channel_member(&pool, channel_id, USER_OWNER).await?;
    insert_user(&pool, USER_OTHER).await?;
    sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, user_id, role, left_at)
        VALUES ($1, $2, 'member'::comms_participant_role, NULL)
        "#,
        channel_id,
        USER_OTHER,
    )
    .execute(&pool)
    .await?;

    let service = service(&pool);
    let created = service
        .create_agent(
            user_id(USER_OWNER),
            create_agent_req("private-global", AgentChannelScope::All),
        )
        .await?;
    // All-channel agents are not channel participants unless selected, so a
    // co-member of some other channel still cannot list them.
    assert!(service.list_agents(user_id(USER_OTHER)).await?.is_empty());
    assert_eq!(
        service.list_agents(user_id(USER_OWNER)).await?[0].bot.id,
        created.bot.id
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn updated_agent_replaces_every_field_and_selected_channel(
    pool: PgPool,
) -> anyhow::Result<()> {
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    insert_channel_member(&pool, first, USER_OWNER).await?;
    insert_channel_member(&pool, second, USER_OWNER).await?;
    let service = service(&pool);
    let mut create = create_agent_req("bug-fixer", AgentChannelScope::Selected);
    create.channel_ids = vec![first];
    let created = service.create_agent(user_id(USER_OWNER), create).await?;

    let mut update = update_agent_req("updated-fixer", AgentChannelScope::Selected);
    update.channel_ids = vec![second];
    let updated = service
        .update_agent(user_id(USER_OWNER), created.bot.id, update)
        .await?;

    assert_eq!(updated.bot.name, "Updated bug fixer");
    assert_eq!(updated.bot.handle, "updated-fixer");
    assert_eq!(updated.bot.description, None);
    assert_eq!(updated.bot.avatar_url, None);
    assert_eq!(
        updated.instructions,
        "Diagnose first, then make the smallest tested fix."
    );
    assert_eq!(updated.harness, "in-memory");
    assert_eq!(updated.default_model, "claude-sonnet-4-5");
    assert_eq!(updated.channel_ids, vec![second]);
    assert_eq!(updated.auto_accept_permissions, Some(false));
    assert_eq!(
        active_channel_participant_count(&pool, first, created.bot.id).await?,
        0
    );
    assert_eq!(
        active_channel_participant_count(&pool, second, created.bot.id).await?,
        1
    );

    let listed = service.list_agents(user_id(USER_OWNER)).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].bot.handle, "updated-fixer");
    assert_eq!(listed[0].channel_ids, vec![second]);
    assert_eq!(listed[0].auto_accept_permissions, Some(false));

    let fetched = PgBotsRepo::new(pool.clone())
        .get_agent(created.bot.id)
        .await?
        .expect("updated agent should still be addressable by bot id");
    assert_eq!(fetched.auto_accept_permissions, Some(false));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn patched_agent_changes_only_what_the_patch_names(pool: PgPool) -> anyhow::Result<()> {
    let channel_id = Uuid::new_v4();
    insert_channel_member(&pool, channel_id, USER_OWNER).await?;
    let service = service(&pool);
    let mut create = create_agent_req("bug-fixer", AgentChannelScope::Selected);
    create.channel_ids = vec![channel_id];
    create.mcp = AgentMcpServers::Selected {
        servers: vec![mcp_server("linear", "Linear")],
    };
    let created = service.create_agent(user_id(USER_OWNER), create).await?;

    let patched = service
        .patch_agent(
            user_id(USER_OWNER),
            created.bot.id,
            PatchAgentRequest {
                instructions: Some(
                    "Diagnose first, then make the smallest tested fix.".to_string(),
                ),
                default_model: Some("cursor-large".to_string()),
                ..PatchAgentRequest::default()
            },
        )
        .await?;

    assert_eq!(
        patched.instructions,
        "Diagnose first, then make the smallest tested fix."
    );
    assert_eq!(patched.default_model, "cursor-large");
    // Everything the patch left unnamed survives, the selected channel and
    // apps included - a patch is not a reset to defaults.
    assert_eq!(patched.bot.name, "Bug fixer");
    assert_eq!(patched.bot.handle, "bug-fixer");
    assert_eq!(
        patched.bot.description.as_deref(),
        Some("Finds and fixes bugs")
    );
    assert_eq!(patched.harness, "cursor");
    assert_eq!(patched.channel_scope, AgentChannelScope::Selected);
    assert_eq!(patched.channel_ids, vec![channel_id]);
    assert_eq!(
        patched.mcp,
        AgentMcpServers::Selected {
            servers: vec![mcp_server("linear", "Linear")],
        }
    );
    assert!(patched.is_coding);
    assert_eq!(
        active_channel_participant_count(&pool, channel_id, created.bot.id).await?,
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn patch_agent_refuses_an_mcp_slug_the_directory_does_not_list(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool).with_mcp_apps(KnownApps(&["linear"]));
    let created = service
        .create_agent(
            user_id(USER_OWNER),
            create_agent_req("bug-fixer", AgentChannelScope::All),
        )
        .await?;

    let error = service
        .patch_agent(
            user_id(USER_OWNER),
            created.bot.id,
            PatchAgentRequest {
                mcp: Some(AgentMcpServers::Selected {
                    servers: vec![mcp_server("not-a-real-app", "Not real")],
                }),
                ..PatchAgentRequest::default()
            },
        )
        .await
        .expect_err("an invented Pipedream slug is refused");
    assert!(matches!(error, BotError::BadRequest(_)));

    let stored = PgBotsRepo::new(pool.clone())
        .get_agent(created.bot.id)
        .await?
        .expect("the agent is unchanged");
    assert_eq!(stored.mcp, AgentMcpServers::OwnerConnections);

    let patched = service
        .patch_agent(
            user_id(USER_OWNER),
            created.bot.id,
            PatchAgentRequest {
                mcp: Some(AgentMcpServers::Selected {
                    servers: vec![mcp_server("linear", "Linear")],
                }),
                ..PatchAgentRequest::default()
            },
        )
        .await?;
    assert_eq!(
        patched.mcp,
        AgentMcpServers::Selected {
            servers: vec![mcp_server("linear", "Linear")],
        }
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn patch_agent_is_refused_for_strangers_and_plain_bots(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, USER_OTHER).await?;
    let service = service(&pool);
    let agent = service
        .create_agent(
            user_id(USER_OWNER),
            create_agent_req("bug-fixer", AgentChannelScope::All),
        )
        .await?;
    let plain_bot = service
        .create_bot(user_id(USER_OWNER), create_req("alerts"))
        .await?;
    let patch = PatchAgentRequest {
        instructions: Some("Be terse.".to_string()),
        ..PatchAgentRequest::default()
    };

    let stranger = service
        .patch_agent(user_id(USER_OTHER), agent.bot.id, patch.clone())
        .await;
    assert!(
        matches!(stranger, Err(BotError::Unauthorized)),
        "{stranger:?}"
    );

    let not_an_agent = service
        .patch_agent(user_id(USER_OWNER), plain_bot.id, patch)
        .await;
    assert!(
        matches!(not_an_agent, Err(BotError::NotFound(_))),
        "{not_an_agent:?}"
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn auto_accept_permissions_persists_each_of_its_three_states(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let repo = PgBotsRepo::new(pool.clone());
    let mut create = create_agent_req("permissive", AgentChannelScope::All);
    create.auto_accept_permissions = Some(true);
    let created = service.create_agent(user_id(USER_OWNER), create).await?;
    assert_eq!(created.auto_accept_permissions, Some(true));
    assert_eq!(
        repo.get_agent(created.bot.id)
            .await?
            .unwrap()
            .auto_accept_permissions,
        Some(true)
    );

    // An update that says nothing clears the choice back to the kind default.
    let mut update = update_agent_req("permissive", AgentChannelScope::All);
    update.auto_accept_permissions = None;
    service
        .update_agent(user_id(USER_OWNER), created.bot.id, update)
        .await?;
    assert_eq!(
        repo.get_agent(created.bot.id)
            .await?
            .unwrap()
            .auto_accept_permissions,
        None
    );
    Ok(())
}

/// The coding choice is the persona's own setting, stored as made and read
/// back the same way from every path that returns an agent.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn is_coding_round_trips_through_create_and_update(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let repo = PgBotsRepo::new(pool.clone());
    let mut create = create_agent_req("chatty-coder", AgentChannelScope::All);
    create.is_coding = false;
    let created = service.create_agent(user_id(USER_OWNER), create).await?;
    assert!(!created.is_coding);
    assert!(!repo.get_agent(created.bot.id).await?.unwrap().is_coding);
    assert!(!repo.list_manageable_agents(user_id(USER_OWNER)).await?[0].is_coding);

    let mut update = update_agent_req("chatty-coder", AgentChannelScope::All);
    update.is_coding = true;
    let updated = service
        .update_agent(user_id(USER_OWNER), created.bot.id, update)
        .await?;
    assert!(updated.is_coding);
    assert!(repo.get_agent(created.bot.id).await?.unwrap().is_coding);
    Ok(())
}

fn mcp_server(app_slug: &str, server_name: &str) -> AgentMcpServer {
    AgentMcpServer {
        app_slug: app_slug.to_string(),
        server_name: server_name.to_string(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn selected_mcp_servers_round_trip_and_are_replaced_wholesale(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let selected = |servers: Vec<AgentMcpServer>| AgentMcpServers::Selected { servers };
    let mut create = create_agent_req("mcp-fixer", AgentChannelScope::All);
    // Nothing here is connected for anyone: the persona picks from the whole
    // catalog and the grant is the session owner's business.
    create.mcp = selected(vec![
        mcp_server("notion", "Notion"),
        mcp_server("linear", "Linear"),
    ]);
    let created = service.create_agent(user_id(USER_OWNER), create).await?;
    assert_eq!(
        created.mcp,
        selected(vec![
            mcp_server("notion", "Notion"),
            mcp_server("linear", "Linear"),
        ])
    );

    let fetched = PgBotsRepo::new(pool.clone())
        .get_agent(created.bot.id)
        .await?
        .expect("created agent should be addressable by bot id");
    // Read back ordered by slug, whatever order they were written in.
    assert_eq!(
        fetched.mcp,
        selected(vec![
            mcp_server("linear", "Linear"),
            mcp_server("notion", "Notion"),
        ])
    );
    let listed = service.list_agents(user_id(USER_OWNER)).await?;
    assert_eq!(listed[0].mcp, fetched.mcp);

    let mut update = update_agent_req("mcp-fixer", AgentChannelScope::All);
    update.mcp = selected(vec![mcp_server("hubspot", "HubSpot")]);
    let updated = service
        .update_agent(user_id(USER_OWNER), created.bot.id, update)
        .await?;
    assert_eq!(updated.mcp.servers(), [mcp_server("hubspot", "HubSpot")]);
    let fetched = PgBotsRepo::new(pool.clone())
        .get_agent(created.bot.id)
        .await?
        .expect("updated agent should still be addressable");
    assert_eq!(fetched.mcp.servers(), [mcp_server("hubspot", "HubSpot")]);

    let back_to_owner = update_agent_req("mcp-fixer", AgentChannelScope::All);
    let reverted = service
        .update_agent(user_id(USER_OWNER), created.bot.id, back_to_owner)
        .await?;
    assert_eq!(reverted.mcp, AgentMcpServers::OwnerConnections);
    let rows = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM agent_mcp_servers WHERE bot_id = $1"#,
        created.bot.id.as_uuid(),
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(rows, 0);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mcp_server_selection_is_validated(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let selected = |servers: Vec<AgentMcpServer>| AgentMcpServers::Selected { servers };

    let mut bad_slug = create_agent_req("bad-mcp", AgentChannelScope::All);
    bad_slug.mcp = selected(vec![mcp_server("Linear App", "Linear")]);
    let error = service
        .create_agent(user_id(USER_OWNER), bad_slug)
        .await
        .expect_err("a slug the proxy could never dial is refused");
    assert!(matches!(error, BotError::BadRequest(_)));

    let mut duplicate = create_agent_req("bad-mcp", AgentChannelScope::All);
    duplicate.mcp = selected(vec![
        mcp_server("linear", "Linear"),
        mcp_server("linear", "Also"),
    ]);
    let error = service
        .create_agent(user_id(USER_OWNER), duplicate)
        .await
        .expect_err("duplicate slugs are refused");
    assert!(matches!(error, BotError::BadRequest(_)));

    let mut unnamed = create_agent_req("bad-mcp", AgentChannelScope::All);
    unnamed.mcp = selected(vec![mcp_server("linear", " ")]);
    let error = service
        .create_agent(user_id(USER_OWNER), unnamed)
        .await
        .expect_err("an unnamed server is refused");
    assert!(matches!(error, BotError::BadRequest(_)));

    // An explicit empty selection is a valid choice: this persona gets no
    // connectors at all, not even the owner's.
    let mut empty = create_agent_req("empty-mcp", AgentChannelScope::All);
    empty.mcp = selected(Vec::new());
    let created = service.create_agent(user_id(USER_OWNER), empty).await?;
    assert_eq!(created.mcp, selected(Vec::new()));
    Ok(())
}

#[test]
fn agent_requests_without_mcp_fields_default_to_owner_connections() {
    let legacy = json!({
        "team_id": null,
        "name": "Legacy",
        "handle": "legacy",
        "description": null,
        "avatar_url": null,
        "instructions": "",
        "harness": "cursor",
        "default_model": "cursor-small",
        "channel_scope": "all",
        "is_coding": true,
    });
    let create: CreateAgentRequest = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(create.mcp, AgentMcpServers::OwnerConnections);
    let update: UpdateAgentRequest = serde_json::from_value(legacy).unwrap();
    assert_eq!(update.mcp, AgentMcpServers::OwnerConnections);
}

/// The wire shape is a tagged union, which is what the generated TypeScript
/// consumes: the scope is the discriminator and the servers ride with it.
#[test]
fn agent_mcp_servers_serialize_as_a_tagged_union() {
    let selected = AgentMcpServers::Selected {
        servers: vec![mcp_server("linear", "Linear")],
    };
    assert_eq!(
        serde_json::to_value(&selected).unwrap(),
        json!({"scope": "selected", "servers": [{"app_slug": "linear", "server_name": "Linear"}]})
    );
    assert_eq!(
        serde_json::to_value(AgentMcpServers::OwnerConnections).unwrap(),
        json!({"scope": "owner_connections"})
    );
    let parsed: AgentMcpServers =
        serde_json::from_value(json!({"scope": "selected", "servers": []})).unwrap();
    assert_eq!(parsed, AgentMcpServers::Selected { servers: vec![] });
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_member_creator_can_change_agent_share_between_private_and_team(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let service = service(&pool);
    let created = service
        .create_agent(
            user_id(TEAM_MEMBER),
            create_agent_req("share-fixer", AgentChannelScope::All),
        )
        .await?;

    let mut make_team = update_agent_req("share-fixer", AgentChannelScope::All);
    make_team.team_id = Some(team_id);
    let team_agent = service
        .update_agent(user_id(TEAM_MEMBER), created.bot.id, make_team)
        .await?;
    assert_eq!(team_agent.bot.owner, Some(BotOwner::Team { team_id }));

    let make_private = update_agent_req("share-fixer", AgentChannelScope::All);
    let private_agent = service
        .update_agent(user_id(TEAM_MEMBER), created.bot.id, make_private)
        .await?;
    assert_eq!(
        private_agent.bot.owner,
        Some(BotOwner::User {
            user_id: TEAM_MEMBER.to_string(),
        })
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_member_can_update_team_agent_but_cannot_make_it_private(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_ADMIN, "admin").await?;
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let service = service(&pool);
    let mut create = create_agent_req("team-fixer", AgentChannelScope::All);
    create.team_id = Some(team_id);
    let created = service.create_agent(user_id(TEAM_ADMIN), create).await?;

    let mut update = update_agent_req("changed-by-member", AgentChannelScope::All);
    update.team_id = Some(team_id);
    let updated = service
        .update_agent(user_id(TEAM_MEMBER), created.bot.id, update)
        .await?;
    assert_eq!(updated.bot.handle, "changed-by-member");
    assert_eq!(updated.bot.owner, Some(BotOwner::Team { team_id }));

    let error = service
        .update_agent(
            user_id(TEAM_MEMBER),
            created.bot.id,
            update_agent_req("made-private-by-member", AgentChannelScope::All),
        )
        .await
        .expect_err("only the creator may make a team agent private");
    assert!(matches!(error, BotError::Unauthorized));

    let listed = service.list_agents(user_id(TEAM_ADMIN)).await?;
    assert_eq!(listed[0].bot.handle, "changed-by-member");
    assert_eq!(listed[0].bot.owner, Some(BotOwner::Team { team_id }));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn selected_agent_is_created_atomically_in_authorized_channels(
    pool: PgPool,
) -> anyhow::Result<()> {
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    insert_channel_member(&pool, first, USER_OWNER).await?;
    insert_channel_member(&pool, second, USER_OWNER).await?;
    let service = service(&pool);
    let mut request = create_agent_req("channel-fixer", AgentChannelScope::Selected);
    request.channel_ids = vec![first, second];

    let created = service.create_agent(user_id(USER_OWNER), request).await?;
    assert_eq!(created.channel_ids, vec![first, second]);
    assert_eq!(
        active_channel_participant_count(&pool, first, created.bot.id).await?,
        1
    );
    assert_eq!(
        active_channel_participant_count(&pool, second, created.bot.id).await?,
        1
    );

    let listed = service.list_agents(user_id(USER_OWNER)).await?;
    assert_eq!(listed[0].channel_ids.len(), 2);
    assert!(listed[0].channel_ids.contains(&first));
    assert!(listed[0].channel_ids.contains(&second));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn selected_agent_rejects_channels_the_caller_cannot_access(
    pool: PgPool,
) -> anyhow::Result<()> {
    let channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;
    let service = service(&pool);
    let mut request = create_agent_req("unauthorized-fixer", AgentChannelScope::Selected);
    request.channel_ids = vec![channel_id];

    let error = service
        .create_agent(user_id(USER_OTHER), request)
        .await
        .expect_err("a non-member must not create an agent in the channel");
    assert!(matches!(error, BotError::Unauthorized));
    assert!(service.list_agents(user_id(USER_OTHER)).await?.is_empty());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_bot_stores_requested_has_agent(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let mut request = create_req("agent-bot");
    request.has_agent = Some(true);

    let bot = service.create_bot(user_id(USER_OWNER), request).await?;

    assert!(bot.has_agent);
    assert!(
        service
            .get_bot(user_id(USER_OWNER), bot.id)
            .await?
            .has_agent
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn patch_bot_toggles_has_agent_and_leaves_it_unchanged_when_omitted(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let bot = service
        .create_bot(user_id(USER_OWNER), create_req("agent-toggle"))
        .await?;
    assert!(!bot.has_agent);

    let enabled = service
        .patch_bot(
            user_id(USER_OWNER),
            bot.id,
            PatchBotRequest {
                name: None,
                handle: None,
                description: None,
                avatar_url: None,
                has_agent: Some(true),
            },
        )
        .await?;
    assert!(enabled.has_agent);

    let renamed = service
        .patch_bot(
            user_id(USER_OWNER),
            bot.id,
            PatchBotRequest {
                name: Some("Renamed".to_string()),
                handle: None,
                description: None,
                avatar_url: None,
                has_agent: None,
            },
        )
        .await?;
    assert_eq!(renamed.name, "Renamed");
    assert!(renamed.has_agent);

    let disabled = service
        .patch_bot(
            user_id(USER_OWNER),
            bot.id,
            PatchBotRequest {
                name: None,
                handle: None,
                description: None,
                avatar_url: None,
                has_agent: Some(false),
            },
        )
        .await?;
    assert!(!disabled.has_agent);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_team_owned_bot_requires_team_admin_or_owner(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_OWNER, "owner").await?;
    insert_team_user(&pool, team_id, TEAM_ADMIN, "admin").await?;
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;

    for (creator, handle) in [(TEAM_OWNER, "team-owner"), (TEAM_ADMIN, "team-admin")] {
        let mut req = create_req(handle);
        req.team_id = Some(team_id);

        let bot = service.create_bot(user_id(creator), req).await?;
        assert_eq!(bot.owner, Some(BotOwner::Team { team_id }));
    }

    let mut req = create_req("team-member");
    req.team_id = Some(team_id);
    let err = service
        .create_bot(user_id(TEAM_MEMBER), req.clone())
        .await
        .expect_err("ordinary team member must not create a team-owned bot");
    assert!(matches!(err, BotError::Unauthorized));

    let err = service
        .create_bot(user_id(TEAM_OTHER), req)
        .await
        .expect_err("non-team member must not create a team-owned bot");
    assert!(matches!(err, BotError::Unauthorized));

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_admins_can_delete_agents_but_not_other_team_bots(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_OWNER, "owner").await?;
    insert_team_user(&pool, team_id, TEAM_ADMIN, "admin").await?;
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;

    let mut admin_bot_request = create_req("admin-team-bot");
    admin_bot_request.team_id = Some(team_id);
    let admin_bot = service
        .create_bot(user_id(TEAM_ADMIN), admin_bot_request)
        .await?;

    let member_delete = service.delete_bot(user_id(TEAM_MEMBER), admin_bot.id).await;
    assert!(matches!(member_delete, Err(BotError::Unauthorized)));
    service
        .delete_bot(user_id(TEAM_OWNER), admin_bot.id)
        .await?;

    let mut owner_bot_request = create_req("owner-team-bot");
    owner_bot_request.team_id = Some(team_id);
    let owner_bot = service
        .create_bot(user_id(TEAM_OWNER), owner_bot_request)
        .await?;

    let admin_delete = service.delete_bot(user_id(TEAM_ADMIN), owner_bot.id).await;
    assert!(matches!(admin_delete, Err(BotError::Unauthorized)));

    let mut member_agent_request = create_agent_req("member-team-agent", AgentChannelScope::All);
    member_agent_request.team_id = Some(team_id);
    let member_agent = service
        .create_agent(user_id(TEAM_MEMBER), member_agent_request)
        .await?;

    service
        .delete_bot(user_id(TEAM_ADMIN), member_agent.bot.id)
        .await?;

    let mut owner_agent_request = create_agent_req("owner-team-agent", AgentChannelScope::All);
    owner_agent_request.team_id = Some(team_id);
    let owner_agent = service
        .create_agent(user_id(TEAM_OWNER), owner_agent_request)
        .await?;
    let member_delete = service
        .delete_bot(user_id(TEAM_MEMBER), owner_agent.bot.id)
        .await;
    assert!(matches!(member_delete, Err(BotError::Unauthorized)));

    let mut creator_agent_request = create_agent_req("creator-team-agent", AgentChannelScope::All);
    creator_agent_request.team_id = Some(team_id);
    let creator_agent = service
        .create_agent(user_id(TEAM_MEMBER), creator_agent_request)
        .await?;
    service
        .delete_bot(user_id(TEAM_MEMBER), creator_agent.bot.id)
        .await?;

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_team_owned_channel_scoped_bot_requires_team_admin(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let team_id = Uuid::new_v4();
    let channel_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_ADMIN, "admin").await?;
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    insert_channel(&pool, channel_id).await?;

    let mut req = create_channel_scoped_req("team-scoped-channel");
    req.team_id = Some(team_id);

    let err = service
        .create_channel_scoped_bot(user_id(TEAM_MEMBER), channel_id, req.clone())
        .await
        .expect_err("ordinary team member must not create a team-owned channel-scoped bot");
    assert!(matches!(err, BotError::Unauthorized));

    let created = service
        .create_channel_scoped_bot(user_id(TEAM_ADMIN), channel_id, req)
        .await?;
    assert_eq!(created.bot.owner, Some(BotOwner::Team { team_id }));

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn add_remove_channel_bot_requires_bot_usability_and_soft_removes(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;

    let bot = service
        .create_bot(user_id(USER_OWNER), create_req("ops-alerts"))
        .await?;

    let err = service
        .add_bot_to_channel(channel_member_receipt(USER_OTHER, channel_id), bot.id)
        .await
        .expect_err("non-owner must not add someone else's bot");
    assert!(matches!(err, BotError::Unauthorized));

    service
        .add_bot_to_channel(channel_member_receipt(USER_OWNER, channel_id), bot.id)
        .await?;

    let active_count: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*) AS "count!"
        FROM comms_channel_participants
        WHERE channel_id = $1
          AND user_id = $2
          AND left_at IS NULL
        "#,
    )
    .bind(channel_id)
    .bind(principal_id(bot.id))
    .fetch_one(&pool)
    .await?;
    assert_eq!(active_count, 1);

    let err = service
        .remove_bot_from_channel(user_id(USER_OTHER), channel_id, bot.id)
        .await
        .expect_err("non-owner must not remove someone else's bot");
    assert!(matches!(err, BotError::Unauthorized));

    service
        .remove_bot_from_channel(user_id(USER_OWNER), channel_id, bot.id)
        .await?;

    let left_at: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
        r#"
        SELECT left_at
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
    )
    .bind(channel_id)
    .bind(principal_id(bot.id))
    .fetch_one(&pool)
    .await?;

    assert!(left_at.is_some());
    assert!(service.list_channel_bots(channel_id).await?.is_empty());

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_bot_channels_requires_manageable_bot_and_returns_only_active_channels(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let active_channel_id = Uuid::new_v4();
    let removed_channel_id = Uuid::new_v4();
    insert_channel(&pool, active_channel_id).await?;
    insert_channel(&pool, removed_channel_id).await?;

    let bot = service
        .create_bot(user_id(USER_OWNER), create_req("channel-list"))
        .await?;
    let empty_bot = service
        .create_bot(user_id(USER_OWNER), create_req("empty-channel-list"))
        .await?;

    let err = service
        .list_bot_channels(BotChannelListCaller::User(user_id(USER_OTHER)), bot.id)
        .await
        .expect_err("non-owner must not list someone else's bot channels");
    assert!(matches!(err, BotError::Unauthorized));

    let empty_channels = service
        .list_bot_channels(
            BotChannelListCaller::User(user_id(USER_OWNER)),
            empty_bot.id,
        )
        .await?;
    assert!(empty_channels.is_empty());

    service
        .add_bot_to_channel(
            channel_member_receipt(USER_OWNER, removed_channel_id),
            bot.id,
        )
        .await?;
    service
        .remove_bot_from_channel(user_id(USER_OWNER), removed_channel_id, bot.id)
        .await?;
    service
        .add_bot_to_channel(
            channel_member_receipt(USER_OWNER, active_channel_id),
            bot.id,
        )
        .await?;

    let channels = service
        .list_bot_channels(BotChannelListCaller::User(user_id(USER_OWNER)), bot.id)
        .await?;

    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0].channel_id, active_channel_id);
    assert_eq!(channels[0].name.as_deref(), Some("alarms"));
    assert_eq!(channels[0].channel_type, BotChannelType::Private);
    assert!(channels[0].joined_at <= chrono::Utc::now());

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_channel_scoped_bot_creates_bot_participant_and_token(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;

    let created = service
        .create_channel_scoped_bot(
            user_id(USER_OWNER),
            channel_id,
            CreateChannelScopedBotRequest {
                has_agent: Some(true),
                ..create_channel_scoped_req("scoped-alerts")
            },
        )
        .await?;

    assert_eq!(created.bot.kind, BotKind::Owned);
    assert_eq!(created.bot.handle, "scoped-alerts");
    assert!(created.bot.has_agent);
    assert_eq!(created.bot.created_by.as_deref(), Some(USER_OWNER));
    assert_eq!(created.token.bot_id, created.bot.id);
    assert_eq!(created.token.label.as_deref(), Some("Webhook"));
    assert_eq!(
        created.token.token_prefix,
        bot_token::token_prefix(&created.bot_token)
    );
    assert_ne!(created.token.token_prefix, created.bot_token);
    assert_eq!(
        active_channel_participant_count(&pool, channel_id, created.bot.id).await?,
        1
    );

    let authenticated = service
        .authenticate_channel_token(channel_id, &created.bot_token)
        .await?;
    assert_eq!(authenticated.bot_id, created.bot.id);
    assert_eq!(authenticated.kind, BotKind::Owned);
    assert!(token_last_used_at(&pool, created.token.id).await?.is_some());

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn authenticate_channel_token_rejects_wrong_channel_without_marking_used(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let channel_id = Uuid::new_v4();
    let other_channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;
    insert_channel(&pool, other_channel_id).await?;

    let created = service
        .create_channel_scoped_bot(
            user_id(USER_OWNER),
            channel_id,
            create_channel_scoped_req("wrong-channel"),
        )
        .await?;

    let err = service
        .authenticate_channel_token(other_channel_id, &created.bot_token)
        .await
        .expect_err("channel-scoped token must not authenticate for another channel");

    assert!(matches!(err, BotError::Unauthorized));
    assert!(token_last_used_at(&pool, created.token.id).await?.is_none());

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn authenticate_channel_token_rejects_revoked_token(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;

    let created = service
        .create_channel_scoped_bot(
            user_id(USER_OWNER),
            channel_id,
            create_channel_scoped_req("revoked-scoped"),
        )
        .await?;

    service
        .revoke_token(user_id(USER_OWNER), created.bot.id, created.token.id)
        .await?;

    let err = service
        .authenticate_channel_token(channel_id, &created.bot_token)
        .await
        .expect_err("revoked channel-scoped token must not authenticate");

    assert!(matches!(err, BotError::Unauthorized));
    assert!(token_last_used_at(&pool, created.token.id).await?.is_none());

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn authenticate_channel_token_rejects_removed_channel_membership(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;

    let created = service
        .create_channel_scoped_bot(
            user_id(USER_OWNER),
            channel_id,
            create_channel_scoped_req("removed-scoped"),
        )
        .await?;

    service
        .remove_bot_from_channel(user_id(USER_OWNER), channel_id, created.bot.id)
        .await?;

    let err = service
        .authenticate_channel_token(channel_id, &created.bot_token)
        .await
        .expect_err("removed bot participant must not authenticate");

    assert!(matches!(err, BotError::Unauthorized));
    assert!(token_last_used_at(&pool, created.token.id).await?.is_none());

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn revoke_token_prevents_future_authentication(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let bot = service
        .create_bot(user_id(USER_OWNER), create_req("pagerduty"))
        .await?;

    let created = service
        .create_token(
            user_id(USER_OWNER),
            bot.id,
            CreateBotTokenRequest {
                label: Some("Datadog".to_string()),
                expires_at: None,
            },
        )
        .await?;

    assert_eq!(
        created.token.token_prefix,
        bot_token::token_prefix(&created.bearer_token)
    );
    assert_ne!(created.token.token_prefix, created.bearer_token);

    let authenticated = service.authenticate_token(&created.bearer_token).await?;
    assert_eq!(authenticated.bot_id, bot.id);
    assert_eq!(authenticated.kind, BotKind::Owned);

    service
        .revoke_token(user_id(USER_OWNER), bot.id, created.token.id)
        .await?;

    let err = service
        .authenticate_token(&created.bearer_token)
        .await
        .expect_err("revoked token must not authenticate");
    assert!(matches!(err, BotError::Unauthorized));

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_tokens_returns_prefix_not_raw_secret(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    let bot = service
        .create_bot(user_id(USER_OWNER), create_req("listed-token"))
        .await?;

    let created = service
        .create_token(
            user_id(USER_OWNER),
            bot.id,
            CreateBotTokenRequest {
                label: Some("Listable".to_string()),
                expires_at: None,
            },
        )
        .await?;

    let tokens = service.list_tokens(user_id(USER_OWNER), bot.id).await?;

    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].id, created.token.id);
    assert_eq!(tokens[0].bot_id, bot.id);
    assert_eq!(tokens[0].token_prefix, created.token.token_prefix);
    assert_ne!(tokens[0].token_prefix, created.bearer_token);
    assert_eq!(tokens[0].label.as_deref(), Some("Listable"));

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn authenticate_channel_token_accepts_migrated_uuid_token(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;

    let bot = service
        .create_bot(user_id(USER_OWNER), create_req("migrated-uuid-token"))
        .await?;
    service
        .add_bot_to_channel(channel_member_receipt(USER_OWNER, channel_id), bot.id)
        .await?;

    let token_id = Uuid::new_v4();
    let raw_token = Uuid::new_v4().to_string();
    let hashed = bot_token::HashedBotToken::from_raw(&raw_token);
    sqlx::query(
        r#"
        INSERT INTO bot_tokens (id, bot_id, token_hash, token_prefix, label)
        VALUES ($1, $2, $3, $4, $5)
        "#,
    )
    .bind(token_id)
    .bind(bot.id.as_uuid())
    .bind(&hashed.hash[..])
    .bind(&hashed.prefix)
    .bind("migrated row")
    .execute(&pool)
    .await?;

    let authenticated = service
        .authenticate_channel_token(channel_id, &raw_token)
        .await?;

    assert_eq!(authenticated.bot_id, bot.id);
    assert_eq!(authenticated.kind, BotKind::Owned);
    assert!(token_last_used_at(&pool, token_id).await?.is_some());

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rust_token_hash_matches_postgres_digest(pool: PgPool) -> anyhow::Result<()> {
    let raw = "mbot_aabbccddeeff_aabbccddeeffsecret";
    let rust_hash = bot_token::hash_token(raw);
    let postgres_hash =
        sqlx::query_scalar!(r#"SELECT digest(convert_to($1, 'UTF8'), 'sha256')"#, raw,)
            .fetch_one(&pool)
            .await?
            .expect("pgcrypto digest returns bytea");

    assert_eq!(rust_hash.as_slice(), postgres_hash.as_slice());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn lifecycle_creation_publishes_exact_sanitized_events(pool: PgPool) -> anyhow::Result<()> {
    let broker = RecordingEventBroker::default();
    let service = recording_service(&pool, broker.clone());
    let user_bot = service
        .create_bot(user_id(USER_OWNER), create_req("event-user"))
        .await?;

    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_ADMIN, "admin").await?;
    let mut team_request = create_req("event-team");
    team_request.team_id = Some(team_id);
    let team_bot = service
        .create_bot(user_id(TEAM_ADMIN), team_request)
        .await?;

    let channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;
    let channel_bot = service
        .create_channel_scoped_bot(
            user_id(USER_OWNER),
            channel_id,
            create_channel_scoped_req("event-channel"),
        )
        .await?;

    let events = broker.bot_events();
    assert_eq!(events.len(), 3);
    assert_event(
        &events[0],
        user_bot.id,
        "bot.created",
        json!({
            "bot_id": user_bot.id,
            "kind": "owned",
            "owner": { "type": "user", "user_id": USER_OWNER },
            "name": user_bot.name,
            "handle": user_bot.handle,
            "description": user_bot.description,
            "avatar_url": user_bot.avatar_url,
            "created_by_user_id": USER_OWNER,
            "channel_id": null,
            "created_at": user_bot.created_at,
        }),
    );
    assert_event(
        &events[1],
        team_bot.id,
        "bot.created",
        json!({
            "bot_id": team_bot.id,
            "kind": "owned",
            "owner": { "type": "team", "team_id": team_id },
            "name": team_bot.name,
            "handle": team_bot.handle,
            "description": team_bot.description,
            "avatar_url": team_bot.avatar_url,
            "created_by_user_id": TEAM_ADMIN,
            "channel_id": null,
            "created_at": team_bot.created_at,
        }),
    );
    assert_event(
        &events[2],
        channel_bot.bot.id,
        "bot.created",
        json!({
            "bot_id": channel_bot.bot.id,
            "kind": "owned",
            "owner": { "type": "user", "user_id": USER_OWNER },
            "name": channel_bot.bot.name,
            "handle": channel_bot.bot.handle,
            "description": channel_bot.bot.description,
            "avatar_url": channel_bot.bot.avatar_url,
            "created_by_user_id": USER_OWNER,
            "channel_id": channel_id,
            "created_at": channel_bot.bot.created_at,
        }),
    );
    for event in &events {
        assert_no_token_material(&event.payload, Some(&channel_bot.bot_token));
    }

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn patch_and_delete_publish_requested_fields_and_team_owner(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_ADMIN, "admin").await?;
    let broker = RecordingEventBroker::default();
    let service = recording_service(&pool, broker.clone());
    let mut create_request = create_req("event-mutations");
    create_request.team_id = Some(team_id);
    let bot = service
        .create_bot(user_id(TEAM_ADMIN), create_request)
        .await?;
    broker.clear();

    let patch_request = PatchBotRequest {
        name: Some("Renamed alerts".to_string()),
        handle: None,
        description: Some("Replacement description".to_string()),
        avatar_url: None,
        has_agent: None,
    };
    let patched = service
        .patch_bot(user_id(TEAM_ADMIN), bot.id, patch_request)
        .await?;

    let events = broker.events();
    assert_eq!(events.len(), 1);
    assert_event(
        &events[0],
        bot.id,
        "bot.updated",
        json!({
            "bot_id": bot.id,
            "owner": { "type": "team", "team_id": team_id },
            "actor_user_id": TEAM_ADMIN,
            "name": "Renamed alerts",
            "handle": null,
            "description": "Replacement description",
            "avatar_url": null,
            "updated_at": patched.updated_at,
        }),
    );
    assert_no_token_material(&events[0].payload, None);

    broker.clear();
    service.delete_bot(user_id(TEAM_ADMIN), bot.id).await?;
    let events = broker.events();
    assert_eq!(events.len(), 1);
    assert_event(
        &events[0],
        bot.id,
        "bot.deleted",
        json!({
            "bot_id": bot.id,
            "owner": { "type": "team", "team_id": team_id },
            "actor_user_id": TEAM_ADMIN,
        }),
    );
    assert_no_token_material(&events[0].payload, None);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn non_lifecycle_and_failed_operations_do_not_publish(pool: PgPool) -> anyhow::Result<()> {
    let broker = RecordingEventBroker::default();
    let service = recording_service(&pool, broker.clone());
    let channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;
    let bot = service
        .create_bot(user_id(USER_OWNER), create_req("event-exclusions"))
        .await?;
    broker.clear();

    service.list_bots(user_id(USER_OWNER)).await?;
    service.get_bot(user_id(USER_OWNER), bot.id).await?;
    service.list_channel_bots(channel_id).await?;
    service
        .add_bot_to_channel(channel_member_receipt(USER_OWNER, channel_id), bot.id)
        .await?;
    service
        .list_bot_channels(BotChannelListCaller::User(user_id(USER_OWNER)), bot.id)
        .await?;
    service
        .remove_bot_from_channel(user_id(USER_OWNER), channel_id, bot.id)
        .await?;
    // Adding and removing the bot announce its channel on the channel topic
    // (`channel_announcements`); nothing after them publishes anything.
    let announced = broker.events().len();
    assert_eq!(announced, 2);

    let token = service
        .create_token(
            user_id(USER_OWNER),
            bot.id,
            CreateBotTokenRequest {
                label: Some("No event".to_string()),
                expires_at: None,
            },
        )
        .await?;
    service.list_tokens(user_id(USER_OWNER), bot.id).await?;
    service.authenticate_token(&token.bearer_token).await?;
    service
        .revoke_token(user_id(USER_OWNER), bot.id, token.token.id)
        .await?;

    let unauthorized = service
        .patch_bot(
            user_id(USER_OTHER),
            bot.id,
            PatchBotRequest {
                name: Some("Forbidden".to_string()),
                handle: None,
                description: None,
                avatar_url: None,
                has_agent: None,
            },
        )
        .await;
    assert!(matches!(unauthorized, Err(BotError::Unauthorized)));

    let missing = service
        .delete_bot(user_id(USER_OWNER), BotId::new_from_uuid(Uuid::new_v4()))
        .await;
    assert!(matches!(missing, Err(BotError::NotFound(_))));

    let repository_failure = service
        .create_channel_scoped_bot(
            user_id(USER_OWNER),
            Uuid::new_v4(),
            create_channel_scoped_req("missing-channel"),
        )
        .await;
    assert!(matches!(repository_failure, Err(BotError::Repo(_))));
    assert!(broker.bot_events().is_empty());
    assert_eq!(broker.events().len(), announced);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn scheduling_failures_do_not_change_successful_mutations(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = recording_service(&pool, RecordingEventBroker::failing());
    let channel_id = Uuid::new_v4();
    insert_channel(&pool, channel_id).await?;
    let channel_bot = service
        .create_channel_scoped_bot(
            user_id(USER_OWNER),
            channel_id,
            create_channel_scoped_req("scoped-schedule-failure"),
        )
        .await?;
    assert_eq!(channel_bot.bot.handle, "scoped-schedule-failure");

    let bot = service
        .create_bot(user_id(USER_OWNER), create_req("event-schedule-failure"))
        .await?;
    let patched = service
        .patch_bot(
            user_id(USER_OWNER),
            bot.id,
            PatchBotRequest {
                name: Some("Still succeeds".to_string()),
                handle: None,
                description: None,
                avatar_url: None,
                has_agent: None,
            },
        )
        .await?;
    assert_eq!(patched.name, "Still succeeds");
    service.delete_bot(user_id(USER_OWNER), bot.id).await?;

    Ok(())
}

async fn insert_harness(
    pool: &PgPool,
    owner_user_id: Option<&str>,
    team_id: Option<Uuid>,
) -> anyhow::Result<HarnessId> {
    let owner = if let Some(owner) = owner_user_id {
        owner.to_owned()
    } else if let Some(team) = team_id {
        sqlx::query_scalar!("SELECT owner_id FROM team WHERE id = $1", team)
            .fetch_one(pool)
            .await?
    } else {
        anyhow::bail!("test harness requires an owner or team");
    };
    let harness_id = Uuid::new_v4();
    sqlx::query!(
        r#"
        INSERT INTO harnesses (id, name, owner_user_id, team_id, created_by)
        VALUES ($1, 'test harness', $2, NULL, $2)
        "#,
        harness_id,
        owner,
    )
    .execute(pool)
    .await?;
    if let Some(team) = team_id {
        sqlx::query!(
            r#"
            INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
            VALUES ($1, 'harness', $2, 'team', 'edit')
            "#,
            harness_id,
            team.to_string(),
        )
        .execute(pool)
        .await?;
    }
    Ok(HarnessId::new_from_uuid(harness_id))
}

/// A runtime owned by the team's owner and opened to the whole team.
async fn insert_team_harness(pool: &PgPool, team_id: Uuid) -> anyhow::Result<HarnessId> {
    let harness = insert_harness(pool, Some(TEAM_OWNER), None).await?;
    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'harness', $2, 'team', 'edit')
        "#,
        harness.as_uuid(),
        team_id.to_string(),
    )
    .execute(pool)
    .await?;
    Ok(harness)
}

fn macrod_agent_req(handle: &str, harness_id: Option<HarnessId>) -> CreateAgentRequest {
    CreateAgentRequest {
        harness: "macrod".to_string(),
        harness_id,
        ..create_agent_req(handle, AgentChannelScope::All)
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn macrod_agents_require_a_registered_usable_harness(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    insert_user(&pool, USER_OWNER).await?;
    insert_user(&pool, USER_OTHER).await?;

    // The slug and the binding travel together.
    let missing_id = service
        .create_agent(user_id(USER_OWNER), macrod_agent_req("macrod-agent", None))
        .await;
    assert!(matches!(missing_id, Err(BotError::BadRequest(_))));

    let mut mismatched = create_agent_req("mismatched-agent", AgentChannelScope::All);
    mismatched.harness_id = Some(HarnessId::new_from_uuid(Uuid::new_v4()));
    let mismatched = service.create_agent(user_id(USER_OWNER), mismatched).await;
    assert!(matches!(mismatched, Err(BotError::BadRequest(_))));

    // An unknown harness id is rejected.
    let unknown = service
        .create_agent(
            user_id(USER_OWNER),
            macrod_agent_req(
                "unknown-harness",
                Some(HarnessId::new_from_uuid(Uuid::new_v4())),
            ),
        )
        .await;
    assert!(matches!(unknown, Err(BotError::BadRequest(_))));

    // The owner binds their own private harness; a stranger cannot.
    let private_harness = insert_harness(&pool, Some(USER_OWNER), None).await?;
    let agent = service
        .create_agent(
            user_id(USER_OWNER),
            macrod_agent_req("my-macrod-agent", Some(private_harness)),
        )
        .await?;
    assert_eq!(agent.harness, "macrod");
    assert_eq!(agent.harness_id, Some(private_harness));

    let stranger = service
        .create_agent(
            user_id(USER_OTHER),
            macrod_agent_req("stolen-harness", Some(private_harness)),
        )
        .await;
    assert!(matches!(stranger, Err(BotError::Unauthorized)));

    Ok(())
}

/// The teammate's own coding agent is the one agent that runs on its
/// computer, and only the control plane binds it: through the API the
/// teammate is refused like anyone else.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_the_control_plane_binds_the_teammates_coder(pool: PgPool) -> anyhow::Result<()> {
    use crate::domain::ports::TeammateCoders as _;
    const AGENT: &str = "macro|agent@example.com";
    insert_user(&pool, AGENT).await?;
    let agent_computer = insert_harness(&pool, Some(AGENT), None).await?;
    let service = BotServiceImpl::new(
        PgBotsRepo::new(pool.clone()),
        NoopMacroEventBroker,
        TeamAgentHarnesses(vec![agent_computer]),
    );

    let by_api = service
        .create_agent(
            user_id(AGENT),
            macrod_agent_req("own-coder", Some(agent_computer)),
        )
        .await;
    assert!(matches!(by_api, Err(BotError::AgentTeammateComputer)));

    let coder = service
        .create_teammate_coder(
            user_id(AGENT),
            macrod_agent_req("own-coder", Some(agent_computer)),
        )
        .await?;
    assert_eq!(
        coder.bot.owner,
        Some(BotOwner::User {
            user_id: AGENT.to_owned()
        })
    );
    // Nobody else's, even through the control plane's path.
    let other = service
        .create_teammate_coder(
            user_id(USER_OWNER),
            macrod_agent_req("not-yours", Some(agent_computer)),
        )
        .await;
    assert!(other.is_err());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn no_agent_is_bound_to_an_agent_teammates_computer(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, USER_OWNER).await?;
    let agent_computer = insert_harness(&pool, Some(USER_OWNER), None).await?;
    let own_machine = insert_harness(&pool, Some(USER_OWNER), None).await?;
    let service = BotServiceImpl::new(
        PgBotsRepo::new(pool.clone()),
        NoopMacroEventBroker,
        TeamAgentHarnesses(vec![agent_computer]),
    );

    let created = service
        .create_agent(
            user_id(USER_OWNER),
            macrod_agent_req("on-ada", Some(agent_computer)),
        )
        .await;
    assert!(matches!(created, Err(BotError::AgentTeammateComputer)));

    let agent = service
        .create_agent(
            user_id(USER_OWNER),
            macrod_agent_req("on-my-machine", Some(own_machine)),
        )
        .await?;
    let moved = service
        .patch_agent(
            user_id(USER_OWNER),
            agent.bot.id,
            PatchAgentRequest {
                harness: Some(AgentHarnessSelection {
                    harness: "macrod".to_string(),
                    harness_id: Some(agent_computer),
                }),
                ..PatchAgentRequest::default()
            },
        )
        .await;
    assert!(matches!(moved, Err(BotError::AgentTeammateComputer)));
    assert_eq!(
        PgBotsRepo::new(pool.clone())
            .get_agent(agent.bot.id)
            .await?
            .expect("the agent stays")
            .harness_id,
        Some(own_machine)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn patching_settings_keeps_every_runtime(pool: PgPool) -> anyhow::Result<()> {
    let service = service(&pool);
    insert_user(&pool, USER_OWNER).await?;
    let harness = insert_harness(&pool, Some(USER_OWNER), None).await?;
    let in_memory = CreateAgentRequest {
        harness: "in-memory".to_string(),
        ..create_agent_req("in-memory-agent", AgentChannelScope::All)
    };
    let cursor = create_agent_req("cursor-agent", AgentChannelScope::All);
    let macrod = macrod_agent_req("macrod-agent", Some(harness));

    for create in [in_memory, cursor, macrod] {
        let (runtime, host) = (create.harness.clone(), create.harness_id);
        let created = service.create_agent(user_id(USER_OWNER), create).await?;

        let patched = service
            .patch_agent(
                user_id(USER_OWNER),
                created.bot.id,
                PatchAgentRequest {
                    instructions: Some("Answer in one line.".to_string()),
                    ..PatchAgentRequest::default()
                },
            )
            .await?;

        assert_eq!(patched.instructions, "Answer in one line.");
        assert_eq!(patched.harness, runtime);
        assert_eq!(patched.harness_id, host);
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_a_harness_leaves_its_agents_unbound_and_patchable(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_OWNER, "owner").await?;
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let team_harness = insert_team_harness(&pool, team_id).await?;
    let agent = service
        .create_agent(
            user_id(TEAM_MEMBER),
            macrod_agent_req("opencode", Some(team_harness)),
        )
        .await?;

    // The harnesses service deletes a harness by stamping `deleted_at`.
    sqlx::query!(
        "UPDATE harnesses SET deleted_at = now() WHERE id = $1",
        team_harness.as_uuid(),
    )
    .execute(&pool)
    .await?;

    let unbound = PgBotsRepo::new(pool.clone())
        .get_agent(agent.bot.id)
        .await?
        .expect("agent outlives its harness");
    assert_eq!(unbound.harness, "macrod");
    assert_eq!(unbound.harness_id, None);

    // Settings other than the runtime stay editable while it is unbound.
    let patched = service
        .patch_agent(
            user_id(TEAM_MEMBER),
            agent.bot.id,
            PatchAgentRequest {
                instructions: Some("Answer in one line.".to_string()),
                ..PatchAgentRequest::default()
            },
        )
        .await?;
    assert_eq!(patched.instructions, "Answer in one line.");
    assert_eq!(patched.harness_id, None);

    // Choosing the runtime still requires a live harness.
    let unbound_choice = service
        .patch_agent(
            user_id(TEAM_MEMBER),
            agent.bot.id,
            PatchAgentRequest {
                harness: Some(AgentHarnessSelection {
                    harness: "macrod".to_string(),
                    harness_id: None,
                }),
                ..PatchAgentRequest::default()
            },
        )
        .await;
    assert!(matches!(unbound_choice, Err(BotError::BadRequest(_))));

    let deleted_choice = service
        .patch_agent(
            user_id(TEAM_MEMBER),
            agent.bot.id,
            PatchAgentRequest {
                harness: Some(AgentHarnessSelection {
                    harness: "macrod".to_string(),
                    harness_id: Some(team_harness),
                }),
                ..PatchAgentRequest::default()
            },
        )
        .await;
    assert!(matches!(deleted_choice, Err(BotError::BadRequest(_))));

    let rebound_harness = insert_team_harness(&pool, team_id).await?;
    let rebound = service
        .patch_agent(
            user_id(TEAM_MEMBER),
            agent.bot.id,
            PatchAgentRequest {
                harness: Some(AgentHarnessSelection {
                    harness: "macrod".to_string(),
                    harness_id: Some(rebound_harness),
                }),
                ..PatchAgentRequest::default()
            },
        )
        .await?;
    assert_eq!(rebound.harness_id, Some(rebound_harness));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_harnesses_back_member_agents_but_not_team_agents_on_private_harnesses(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    insert_user(&pool, USER_OWNER).await?;
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_OWNER, "owner").await?;
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let team_harness = insert_harness(&pool, Some(TEAM_OWNER), None).await?;
    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'harness', $2, 'team', 'edit')
        "#,
        team_harness.as_uuid(),
        team_id.to_string(),
    )
    .execute(&pool)
    .await?;

    // A member's private agent may run on the team harness.
    let member_agent = service
        .create_agent(
            user_id(TEAM_MEMBER),
            macrod_agent_req("member-on-team-harness", Some(team_harness)),
        )
        .await?;
    assert_eq!(member_agent.harness_id, Some(team_harness));

    // A team agent may run on the team's own harness.
    let mut team_agent = macrod_agent_req("team-on-team-harness", Some(team_harness));
    team_agent.team_id = Some(team_id);
    let team_agent = service
        .create_agent(user_id(TEAM_MEMBER), team_agent)
        .await?;
    assert_eq!(team_agent.harness_id, Some(team_harness));

    // A non-member cannot use the team harness.
    insert_user(&pool, USER_OTHER).await?;
    let outsider = service
        .create_agent(
            user_id(USER_OTHER),
            macrod_agent_req("outsider-on-team-harness", Some(team_harness)),
        )
        .await;
    assert!(matches!(outsider, Err(BotError::Unauthorized)));

    // A team agent must never run on a private harness.
    let private_harness = insert_harness(&pool, Some(TEAM_MEMBER), None).await?;
    let mut team_on_private = macrod_agent_req("team-on-private-harness", Some(private_harness));
    team_on_private.team_id = Some(team_id);
    let team_on_private = service
        .create_agent(user_id(TEAM_MEMBER), team_on_private)
        .await;
    assert!(matches!(team_on_private, Err(BotError::Unauthorized)));

    // A teammate's agent runs on someone's private harness once they are given
    // access to it, and a team agent still does not: not everyone on the team was.
    let shared_harness = insert_harness(&pool, Some(TEAM_OWNER), None).await?;
    let refused = service
        .create_agent(
            user_id(TEAM_MEMBER),
            macrod_agent_req("member-on-shared-harness", Some(shared_harness)),
        )
        .await;
    assert!(matches!(refused, Err(BotError::Unauthorized)));
    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'harness', $2, 'user', 'edit')
        "#,
        shared_harness.as_uuid(),
        TEAM_MEMBER,
    )
    .execute(&pool)
    .await?;
    let on_shared = service
        .create_agent(
            user_id(TEAM_MEMBER),
            macrod_agent_req("member-on-shared-harness", Some(shared_harness)),
        )
        .await?;
    assert_eq!(on_shared.harness_id, Some(shared_harness));
    let mut team_on_shared = macrod_agent_req("team-on-shared-harness", Some(shared_harness));
    team_on_shared.team_id = Some(team_id);
    let team_on_shared = service
        .create_agent(user_id(TEAM_MEMBER), team_on_shared)
        .await;
    assert!(matches!(team_on_shared, Err(BotError::Unauthorized)));

    // Updates re-check the binding: moving the member's agent onto their own
    // private harness works, and clearing the slug clears the binding.
    let mut update = update_agent_req("member-on-team-harness", AgentChannelScope::All);
    update.harness = "macrod".to_string();
    update.harness_id = Some(private_harness);
    let updated = service
        .update_agent(user_id(TEAM_MEMBER), member_agent.bot.id, update)
        .await?;
    assert_eq!(updated.harness_id, Some(private_harness));

    let mut cleared = update_agent_req("member-on-team-harness", AgentChannelScope::All);
    cleared.harness = "in-memory".to_string();
    let cleared = service
        .update_agent(user_id(TEAM_MEMBER), member_agent.bot.id, cleared)
        .await?;
    assert_eq!(cleared.harness_id, None);

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn persona_create_and_update_cannot_bypass_a_prompt_only_harness(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, USER_OWNER).await?;
    let harness = insert_harness(&pool, Some(USER_OWNER), None).await?;
    let service = service(&pool);
    let mut request = macrod_agent_req("permission-policy", Some(harness));
    request.auto_accept_permissions = Some(true);
    assert!(matches!(
        service
            .create_agent(user_id(USER_OWNER), request.clone())
            .await,
        Err(BotError::BadRequest(_))
    ));
    request.auto_accept_permissions = Some(false);
    let agent = service.create_agent(user_id(USER_OWNER), request).await?;
    let mut update = update_agent_req("permission-policy", AgentChannelScope::All);
    update.harness = "macrod".to_owned();
    update.harness_id = Some(harness);
    update.auto_accept_permissions = Some(true);
    assert!(matches!(
        service
            .update_agent(user_id(USER_OWNER), agent.bot.id, update)
            .await,
        Err(BotError::BadRequest(_))
    ));
    assert_eq!(
        PgBotsRepo::new(pool)
            .get_agent(agent.bot.id)
            .await?
            .unwrap()
            .auto_accept_permissions,
        Some(false)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_resident_reads_stopped_once_its_owner_loses_access_to_its_runtime(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_OWNER, "owner").await?;
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let harness = insert_harness(&pool, Some(TEAM_OWNER), None).await?;
    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, 'harness', $2, 'user', 'edit')
        "#,
        harness.as_uuid(),
        TEAM_MEMBER,
    )
    .execute(&pool)
    .await?;
    let resident = service
        .create_agent(
            user_id(TEAM_MEMBER),
            CreateAgentRequest {
                is_coding: false,
                ..macrod_agent_req("resident-agent", Some(harness))
            },
        )
        .await?;
    let coder = service
        .create_agent(
            user_id(TEAM_MEMBER),
            macrod_agent_req("coding-agent", Some(harness)),
        )
        .await?;
    let stopped = |agents: &[Agent], id: BotId| {
        agents
            .iter()
            .find(|agent| agent.bot.id == id)
            .expect("listed")
            .stopped_reason
    };
    let listed = service.list_agents(user_id(TEAM_MEMBER)).await?;
    assert_eq!(stopped(&listed, resident.bot.id), None);

    // Lowered to Read: the resident stops. A coding agent is checked against
    // whoever prompts it, so it does not.
    sqlx::query!(
        r#"
        UPDATE entity_access SET access_level = 'view'
        WHERE entity_id = $1 AND source_id = $2
        "#,
        harness.as_uuid(),
        TEAM_MEMBER,
    )
    .execute(&pool)
    .await?;
    let listed = service.list_agents(user_id(TEAM_MEMBER)).await?;
    assert_eq!(
        stopped(&listed, resident.bot.id),
        Some(AgentStoppedReason::NoRuntimeAccess)
    );
    assert_eq!(stopped(&listed, coder.bot.id), None);
    assert_eq!(
        PgBotsRepo::new(pool.clone())
            .get_agent(resident.bot.id)
            .await?
            .and_then(|agent| agent.stopped_reason),
        Some(AgentStoppedReason::NoRuntimeAccess)
    );
    Ok(())
}
