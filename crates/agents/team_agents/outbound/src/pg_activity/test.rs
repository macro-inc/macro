use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike as _;
use uuid::Uuid;

use super::*;
use crate::pg_team_agents_repo::PgTeamAgentsRepo;
use team_agents_core::activity::ActivityKind;
use team_agents_core::ports::TeamAgentRepository as _;

const TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);

async fn insert_agent(pool: &PgPool) {
    let admin = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0011);
    let agent = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0022);
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, 'admin@example.com', 'admin@example.com', 'cus_admin'),
               ($2, 'bot@agents.macro.invalid', 'bot@agents.macro.invalid', 'cus_bot')
        "#,
        admin,
        agent,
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
        agent,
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
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_line_is_written_and_announced_only_when_it_changed(pool: PgPool) {
    insert_agent(&pool).await;
    let bot = MacroUserIdStr::parse_from_str("macro|bot@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let changes = PgActivityChanges::listen(pool.clone(), &tasks, shutdown.clone()).await;
    let mut heard = changes.subscribe();
    let store = PgActivityStore::new(pool.clone());
    let reading = ActivityLine::try_new("Reading the inbox").unwrap();

    let first = store
        .write(&bot, &reading, ActivityKind::Working, None)
        .await
        .unwrap()
        .unwrap();
    let same = store
        .write(&bot, &reading, ActivityKind::Working, None)
        .await
        .unwrap();
    let idle = store
        .write(&bot, &reading, ActivityKind::Idle, None)
        .await
        .unwrap()
        .unwrap();

    let until = DateTime::parse_from_rfc3339("2026-12-04T10:10:00Z")
        .unwrap()
        .to_utc();
    let listening = store
        .write(&bot, &reading, ActivityKind::Idle, Some(until))
        .await
        .unwrap()
        .unwrap();
    let still_listening = store
        .write(&bot, &reading, ActivityKind::Idle, Some(until))
        .await
        .unwrap();

    assert_eq!(listening.listening_until, Some(until));
    assert_eq!(still_listening, None);
    assert_eq!(first.line, reading);
    assert_eq!(first.kind, ActivityKind::Working);
    assert_eq!(same, None);
    assert_eq!(idle.kind, ActivityKind::Idle);
    assert_eq!(store.read(&bot).await.unwrap(), Some(listening.clone()));
    // Notifications arrive in commit order: the unchanged write sent none.
    assert_eq!(
        heard.recv().await.unwrap(),
        ActivityEvent::Changed(ActivityChange {
            user_id: bot.clone(),
            activity: first,
            traceparent: None,
        })
    );
    assert_eq!(
        heard.recv().await.unwrap(),
        ActivityEvent::Changed(ActivityChange {
            user_id: bot.clone(),
            activity: idle,
            traceparent: None,
        })
    );
    assert_eq!(
        heard.recv().await.unwrap(),
        ActivityEvent::Changed(ActivityChange {
            user_id: bot.clone(),
            activity: listening,
            traceparent: None,
        })
    );

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_team_agent_carries_its_last_line_until_its_seat_is_removed(pool: PgPool) {
    insert_agent(&pool).await;
    let bot = MacroUserIdStr::parse_from_str("macro|bot@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let store = PgActivityStore::new(pool.clone());
    let agents = PgTeamAgentsRepo::new(pool.clone());
    assert_eq!(agents.get(&bot).await.unwrap().unwrap().activity, None);

    let written = store
        .write(
            &bot,
            &ActivityLine::try_new("Solving a CAPTCHA").unwrap(),
            ActivityKind::Working,
            None,
        )
        .await
        .unwrap();

    assert_eq!(agents.get(&bot).await.unwrap().unwrap().activity, written);
    assert_eq!(
        agents.list_for_team(TEAM).await.unwrap()[0].activity,
        written
    );
    agents.remove_seat(&bot).await.unwrap();
    assert_eq!(store.read(&bot).await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_listener_that_loses_its_connection_says_to_resync_and_hears_changes_again(pool: PgPool) {
    insert_agent(&pool).await;
    let bot = MacroUserIdStr::parse_from_str("macro|bot@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let changes = PgActivityChanges::listen(pool.clone(), &tasks, shutdown.clone()).await;
    let mut heard = changes.subscribe();

    let terminated = sqlx::query_scalar!(
        r#"
        SELECT pg_terminate_backend(pid) AS "terminated!"
        FROM pg_stat_activity
        WHERE datname = current_database()
          AND query LIKE 'LISTEN %team_agent_activity_changed%'
          AND pid <> pg_backend_pid()
        "#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(terminated, vec![true]);

    assert_eq!(heard.recv().await.unwrap(), ActivityEvent::Resync);
    // The reconnected listener hears what is written next.
    let written = PgActivityStore::new(pool.clone())
        .write(
            &bot,
            &ActivityLine::try_new("Back at it").unwrap(),
            ActivityKind::Working,
            None,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        heard.recv().await.unwrap(),
        ActivityEvent::Changed(ActivityChange {
            user_id: bot.clone(),
            activity: written,
            traceparent: None,
        })
    );

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}
