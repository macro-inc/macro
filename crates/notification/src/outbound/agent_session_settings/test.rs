use super::*;
use crate::domain::agent_session_settings::AgentSessionNotificationKind::{
    Ping, TurnEnded, WaitingForInput,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;

const WORKER: Uuid = Uuid::from_u128(0x62000000_0000_0000_0000_000000000001);
const MANAGER: Uuid = Uuid::from_u128(0x62000000_0000_0000_0000_000000000002);

fn user(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(&format!("macro|{name}@example.com"))
        .unwrap()
        .into_owned()
}

fn enabled(kinds: &[AgentSessionNotificationKind]) -> AgentSessionNotificationSettings {
    AgentSessionNotificationSettings {
        enabled: kinds.iter().copied().collect(),
    }
}

async fn rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM user_agent_session_notification_setting"#
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("agent_session_notification_settings")
    )
)]
async fn stores_the_kinds_turned_off_and_drops_a_row_with_everything_on(pool: PgPool) {
    let repo = PgAgentSessionNotificationSettingsRepository(pool.clone());

    let updated = repo
        .set(user("alice"), WORKER, &enabled(&[WaitingForInput, Ping]))
        .await
        .unwrap();
    assert_eq!(updated, enabled(&[WaitingForInput, Ping]));

    // The table keeps the kinds turned off, so kinds added later are on.
    let stored = sqlx::query_scalar!(
        "SELECT disabled_event_types FROM user_agent_session_notification_setting"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, vec!["agent_session_settled".to_owned()]);

    // A new choice replaces the old one whole.
    repo.set(user("alice"), WORKER, &enabled(&[TurnEnded]))
        .await
        .unwrap();
    let listed = repo.list(user("alice")).await.unwrap();
    assert_eq!(listed, BTreeMap::from([(WORKER, enabled(&[TurnEnded]))]));

    // Everything on is the default, which keeps no row.
    repo.set(
        user("alice"),
        WORKER,
        &AgentSessionNotificationSettings::default(),
    )
    .await
    .unwrap();
    assert_eq!(rows(&pool).await, 0);
    assert!(repo.list(user("alice")).await.unwrap().is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("agent_session_notification_settings")
    )
)]
async fn settings_belong_to_one_user_and_one_session(pool: PgPool) {
    let repo = PgAgentSessionNotificationSettingsRepository(pool.clone());

    repo.set(user("alice"), WORKER, &enabled(&[]))
        .await
        .unwrap();
    repo.set(user("bob"), MANAGER, &enabled(&[Ping]))
        .await
        .unwrap();

    assert_eq!(
        repo.list(user("alice")).await.unwrap(),
        BTreeMap::from([(WORKER, enabled(&[]))])
    );
    let for_worker = settings_for_recipients(&pool, WORKER, &[user("alice"), user("bob")])
        .await
        .unwrap();
    assert_eq!(for_worker, HashMap::from([(user("alice"), enabled(&[]))]));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("agent_session_notification_settings")
    )
)]
async fn an_unknown_session_is_refused(pool: PgPool) {
    let repo = PgAgentSessionNotificationSettingsRepository(pool.clone());

    for settings in [
        enabled(&[Ping]),
        AgentSessionNotificationSettings::default(),
    ] {
        let result = repo.set(user("alice"), Uuid::now_v7(), &settings).await;

        assert!(matches!(
            result,
            Err(AgentSessionSettingsWriteError::UnknownSession)
        ));
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("agent_session_notification_settings")
    )
)]
async fn a_row_with_only_unknown_kinds_off_is_not_listed(pool: PgPool) {
    // A newer build may have turned off a kind this one doesn't know.
    let alice = user("alice");
    sqlx::query!(
        r#"INSERT INTO user_agent_session_notification_setting
               (user_id, session_id, disabled_event_types)
           VALUES ($1, $2, ARRAY['agent_session_future_kind'])"#,
        alice.as_ref(),
        WORKER
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgAgentSessionNotificationSettingsRepository(pool.clone());

    assert!(repo.list(user("alice")).await.unwrap().is_empty());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("agent_session_notification_settings")
    )
)]
async fn an_unknown_user_is_an_error_not_an_unknown_session(pool: PgPool) {
    let repo = PgAgentSessionNotificationSettingsRepository(pool.clone());

    let result = repo.set(user("nobody"), WORKER, &enabled(&[Ping])).await;

    assert!(matches!(
        result,
        Err(AgentSessionSettingsWriteError::Repository(_))
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("agent_session_notification_settings")
    )
)]
async fn deleting_a_session_deletes_its_settings(pool: PgPool) {
    let repo = PgAgentSessionNotificationSettingsRepository(pool.clone());
    repo.set(user("alice"), WORKER, &enabled(&[Ping]))
        .await
        .unwrap();

    sqlx::query!("DELETE FROM agent_session WHERE id = $1", WORKER)
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(rows(&pool).await, 0);
}
