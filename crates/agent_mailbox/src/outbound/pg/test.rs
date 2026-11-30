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
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_the_mailbox_deletes_its_sends_and_a_new_one_starts_fresh(pool: PgPool) {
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

    repository.delete(&ada()).await.unwrap();
    let gone = repository.mailbox(&ada()).await.unwrap();
    repository
        .reserve(&ada(), Uuid::from_u128(2))
        .await
        .unwrap();
    let after = repository
        .reserve_send(&ada(), Uuid::from_u128(11), 1, now)
        .await
        .unwrap();

    assert_eq!(gone, None);
    assert_eq!(after, SendReservation::Proceed);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_agent_accounts_have_a_name_in_the_directory(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    insert_user(&pool, "macro|person@example.com", false).await;
    let directory = PgAgentDirectory::new(pool);

    let agent = directory.agent_name(&ada()).await.unwrap();
    let person = directory
        .agent_name(&MacroUserIdStr::parse_from_str("macro|person@example.com").unwrap())
        .await
        .unwrap();

    assert_eq!(agent, Some("Ada".to_owned()));
    assert_eq!(person, None);
}
