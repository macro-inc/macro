use channels_outbound::pg_channels_repo::PgChannelsRepo;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike as _;
use serde_json::json;
use team_agents_outbound::pg_activity::PgActivityStore;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use {
    team_agents_core::activity::ActivityKind, team_agents_core::activity::ActivityLine,
    team_agents_core::activity::ActivityReport, team_agents_core::activity::ActivityReports,
    team_agents_core::activity::ActivityStore,
};

use super::*;

const AGENT: &str = "macro|bot@agents.macro.invalid";
const TEAM: Uuid = Uuid::from_u128(0x33);
const WITH_ADA: Uuid = Uuid::from_u128(0xd1);

/// The agent, its seat, and a 1:1 direct message with Ada.
async fn agent_with_a_dm(pool: &PgPool) {
    let admin = Uuid::from_u128(0x11);
    let bot = Uuid::from_u128(0x22);
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, 'admin@example.com', 'admin@example.com', 'cus_admin'),
               ($2, 'bot@agents.macro.invalid', 'bot@agents.macro.invalid', 'cus_bot')
        "#,
        admin,
        bot,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ('macro|admin@example.com', 'admin@example.com', $1),
               ('macro|bot@agents.macro.invalid', 'bot@agents.macro.invalid', $2)
        "#,
        admin,
        bot,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', 'macro|admin@example.com')",
        TEAM,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO team_agents (user_id, team_id, created_by, persona_seed, purchase_key)
        VALUES ('macro|bot@agents.macro.invalid', $1, 'macro|admin@example.com',
                '{"name": "Bot", "job_description": "", "personality": ""}', 'invite-1')
        "#,
        TEAM,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO comms_channels (id, name, channel_type, owner_id, created_at, updated_at)
        VALUES ($1, NULL, 'direct_message', 'macro|ada@example.com', now(), now())
        "#,
        WITH_ADA,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, role, user_id)
        VALUES ($1, 'member', 'macro|bot@agents.macro.invalid'),
               ($1, 'member', 'macro|ada@example.com')
        "#,
        WITH_ADA,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// The team's computer bought for the agent (a reservation still
/// confirming counts), with a socket on its screen seen just now.
async fn watched_computer(pool: &PgPool) {
    let host = Uuid::from_u128(0x44);
    let computer = Uuid::from_u128(0x55);
    sqlx::query!(
        "INSERT INTO hosted_runtime_host (id, name, awake_capacity_units, sold_capacity_units)
         VALUES ($1, 'host-1', 8, 8)",
        host,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO computer_reservation (
            id, team_id, host_id, vcpus, memory_gib, disk_gib, catalog_entry, name,
            purchase_key, created_by, extra_items, expires_at, agent_user_id
        )
        VALUES ($1, $2, $3, 4, 8, 100, 'standard@2026-11', 'Bot', 'buy-bot',
                'macro|admin@example.com', '[]', now() + interval '1 hour', $4)
        "#,
        computer,
        TEAM,
        host,
        AGENT,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO computer_screen_sessions (id, harness_id, computer_id, user_id, transport, surface, mode)
         VALUES ($1, $2, $3, 'macro|admin@example.com', 'vnc', 'desktop', 'view')",
        Uuid::now_v7(),
        Uuid::now_v7(),
        computer,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_changed_line_reaches_the_people_viewing_its_dm_and_never_the_agent(pool: PgPool) {
    agent_with_a_dm(&pool).await;
    let gateway = MockServer::start().await;
    // The gateway names viewers by their Macro user id, the agent included
    // when its own process tracks the channel.
    Mock::given(method("GET"))
        .and(path(format!("/track/channel/{WITH_ADA}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!([AGENT, "macro|ada@example.com"])),
        )
        .mount(&gateway)
        .await;
    Mock::given(method("POST"))
        .and(path("/message/batch_send_unique"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"receipts": []})))
        .expect(1)
        .mount(&gateway)
        .await;
    let agent = MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned();
    let reports = ActivityReports::new(
        PgActivityStore::new(pool.clone()),
        HarnessActivityAudience::new(
            pool.clone(),
            PgChannelsRepo::new(pool.clone()),
            Arc::new(ConnectionGatewayClient::new(
                "internal".to_owned(),
                gateway.uri(),
            )),
        ),
    );

    let reported = reports
        .report(
            &agent,
            TEAM,
            ActivityReport {
                line: Some(ActivityLine::try_new("Reading the inbox").unwrap()),
                kind: ActivityKind::Working,
                listening_until: None,
            },
        )
        .await
        .unwrap();

    assert!(reported.watching.dm);
    assert!(!reported.watching.screen);
    assert_eq!(reported.pushed, 1);
    let sent = gateway
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.url.path() == "/message/batch_send_unique")
        .unwrap();
    let at = PgActivityStore::new(pool.clone())
        .read(&agent)
        .await
        .unwrap()
        .unwrap()
        .at;
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&sent.body).unwrap(),
        json!({
            "messages": [{
                "message_content": {
                    "team_agent_id": AGENT,
                    "channel_id": WITH_ADA,
                    "activity": {
                        "line": "Reading the inbox",
                        "kind": "working",
                        "at": at,
                    },
                },
                "entity": {"entity_type": "user", "entity_id": "macro|ada@example.com"},
                "message_type": "team_agent_activity",
            }],
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_dm_only_the_agent_tracks_is_unwatched_and_a_fresh_socket_watches_the_screen(
    pool: PgPool,
) {
    agent_with_a_dm(&pool).await;
    let gateway = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/track/channel/{WITH_ADA}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([AGENT])))
        .mount(&gateway)
        .await;
    let agent = MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned();
    let audience = HarnessActivityAudience::new(
        pool.clone(),
        PgChannelsRepo::new(pool.clone()),
        Arc::new(ConnectionGatewayClient::new(
            "internal".to_owned(),
            gateway.uri(),
        )),
    );
    assert!(!audience.screen_watched(TEAM, &agent).await.unwrap());
    watched_computer(&pool).await;
    let reports = ActivityReports::new(PgActivityStore::new(pool.clone()), audience);

    let reported = reports
        .report(
            &agent,
            TEAM,
            ActivityReport {
                line: None,
                kind: ActivityKind::Idle,
                listening_until: None,
            },
        )
        .await
        .unwrap();

    assert!(reported.watching.screen);
    assert!(!reported.watching.dm);
    assert_eq!(reported.dm_channels, 1);
}
