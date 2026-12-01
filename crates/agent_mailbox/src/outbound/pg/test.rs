use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;

const ADA: &str = "macro|ada-1@agents.macro.invalid";

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(ADA).unwrap().into_owned()
}

async fn insert_user(pool: &PgPool, id: &str, is_agent: bool) {
    let macro_user_id = Uuid::now_v7();
    let email = id.trim_start_matches("macro|");
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, $2, $2, $3)
        "#,
        macro_user_id,
        email,
        format!("cus_{email}"),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, name, macro_user_id, "isAgent") VALUES ($1, $2, 'Ada', $3, $4)"#,
        id,
        email,
        macro_user_id,
        is_agent,
    )
    .execute(pool)
    .await
    .unwrap();
    if is_agent {
        let team_id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', $2)",
            team_id,
            id,
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query!(
            "INSERT INTO team_agents (user_id, team_id, persona_seed) VALUES ($1, $2, '{}')",
            id,
            team_id,
        )
        .execute(pool)
        .await
        .unwrap();
    }
}

fn provisioned() -> ProvisionedMailbox {
    ProvisionedMailbox {
        id: ProviderMailboxId("inbox-1".to_owned()),
        address: "ada@example.net".to_owned(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_first_reservation_wins_and_a_create_records_only_on_its_own_row(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);

    let first = repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let second = repository
        .reserve(&ada(), Uuid::from_u128(2))
        .await
        .unwrap();
    let stale = repository
        .record_created(&ada(), Uuid::from_u128(2), &provisioned())
        .await
        .unwrap();
    let recorded = repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();

    assert_eq!(first.create_key, Uuid::from_u128(1));
    assert_eq!(second, first);
    assert!(!stale);
    assert!(recorded);
    assert_eq!(
        repository.mailbox(&ada()).await.unwrap().unwrap().provider,
        Some(provisioned())
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_daily_cap_counts_each_key_once_within_24_hours(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let yesterday: DateTime<Utc> = "2026-11-29T09:00:00Z".parse().unwrap();
    let now: DateTime<Utc> = "2026-11-30T10:00:00Z".parse().unwrap();

    let old = repository
        .reserve_send(&ada(), Uuid::from_u128(10), 2, yesterday)
        .await
        .unwrap();
    let first = repository
        .reserve_send(&ada(), Uuid::from_u128(11), 2, now)
        .await
        .unwrap();
    let retry = repository
        .reserve_send(&ada(), Uuid::from_u128(11), 2, now)
        .await
        .unwrap();
    let second = repository
        .reserve_send(&ada(), Uuid::from_u128(12), 2, now)
        .await
        .unwrap();
    let third = repository
        .reserve_send(&ada(), Uuid::from_u128(13), 2, now)
        .await
        .unwrap();
    let expired = repository
        .reserve_send(&ada(), Uuid::from_u128(10), 2, now)
        .await
        .unwrap();

    assert_eq!(old, SendReservation::Proceed);
    assert_eq!(first, SendReservation::Proceed);
    assert_eq!(retry, SendReservation::Proceed);
    assert_eq!(second, SendReservation::Proceed);
    assert_eq!(
        third,
        SendReservation::LimitReached {
            retry_at: "2026-12-01T10:00:00Z".parse().unwrap()
        }
    );
    assert_eq!(
        expired,
        SendReservation::KeyExpired,
        "past the provider's replay window"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_is_deleted_only_as_it_was_read_and_takes_its_sends(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let now = Utc::now();
    repository
        .reserve_send(&ada(), Uuid::from_u128(10), 1, now)
        .await
        .unwrap();
    repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();

    // Read before the create was recorded: the row changed, so it stays.
    let stale = repository
        .delete_unchanged(&ada(), Uuid::from_u128(1), None)
        .await
        .unwrap();
    let deleted = repository
        .delete_unchanged(&ada(), Uuid::from_u128(1), Some(&provisioned().id))
        .await
        .unwrap();
    let gone = repository.mailbox(&ada()).await.unwrap();
    repository
        .reserve(&ada(), Uuid::from_u128(2))
        .await
        .unwrap();
    let after = repository
        .reserve_send(&ada(), Uuid::from_u128(11), 1, now)
        .await
        .unwrap();

    assert!(!stale);
    assert!(deleted);
    assert_eq!(gone, None);
    assert_eq!(after, SendReservation::Proceed);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_is_ready_only_once_its_mailbox_is_recorded(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();

    let early = repository
        .mark_ready(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();
    let ready = repository
        .mark_ready(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();

    assert!(!early);
    assert!(ready);
    assert!(repository.mailbox(&ada()).await.unwrap().unwrap().ready);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_seated_agent_teammates_have_a_name_in_the_directory(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    insert_user(&pool, "macro|person@example.com", false).await;
    insert_user(&pool, "macro|removed@agents.macro.invalid", false).await;
    sqlx::query!(
        r#"UPDATE "User" SET "isAgent" = TRUE WHERE id = 'macro|removed@agents.macro.invalid'"#
    )
    .execute(&pool)
    .await
    .unwrap();
    let directory = PgAgentDirectory::new(pool);

    let agent = directory.agent_name(&ada()).await.unwrap();
    let person = directory
        .agent_name(&MacroUserIdStr::parse_from_str("macro|person@example.com").unwrap())
        .await
        .unwrap();

    let removed = directory
        .agent_name(&MacroUserIdStr::parse_from_str("macro|removed@agents.macro.invalid").unwrap())
        .await
        .unwrap();

    assert_eq!(agent, Some("Ada".to_owned()));
    assert_eq!(person, None);
    assert_eq!(removed, None, "an agent without a seat was removed");
}
