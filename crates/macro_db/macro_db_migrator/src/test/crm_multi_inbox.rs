use super::{EMPTY_PUBLIC_SCHEMA, MACRO_DB_MIGRATIONS};
use sqlx::{PgPool, migrate::Migrator};
use std::borrow::Cow;

const MULTI_INBOX_FOUNDATION: i64 = 20261208123033;
const MULTI_INBOX_DROP_LEGACY_FKS: i64 = 20261208133712;
const MULTI_INBOX_PK_SWAP: i64 = 20261208145921;

fn migrator_before(version: i64) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version < version)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    }
}

fn migrator_through(version: i64) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version <= version)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    }
}

#[sqlx::test(migrations = false)]
async fn crm_multi_inbox_maps_existing_rows_one_to_one_and_preserves_legacy_writes(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    migrator_before(MULTI_INBOX_FOUNDATION)
        .run(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("crm_multi_inbox_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    // Apply foundation (generated columns, outbox backfill/trigger, indexes)
    // and verify currently deployed writers keep succeeding before FK swap.
    migrator_through(MULTI_INBOX_FOUNDATION)
        .run(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("crm_multi_inbox_legacy.sql"))
        .execute(&pool)
        .await
        .unwrap();

    // Complete Step 1 FK swap migrations and verify idempotent re-run before
    // the Step 2b PK swap drops (team_id, user_id) primary keys.
    migrator_through(MULTI_INBOX_DROP_LEGACY_FKS)
        .run(&pool)
        .await
        .unwrap();
    migrator_through(MULTI_INBOX_DROP_LEGACY_FKS)
        .run(&pool)
        .await
        .unwrap();

    sqlx::raw_sql(include_str!("crm_multi_inbox_after.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn crm_multi_inbox_pk_swap_enables_multi_inbox_and_shared_inboxes(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    migrator_before(MULTI_INBOX_FOUNDATION)
        .run(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("crm_multi_inbox_before.sql"))
        .execute(&pool)
        .await
        .unwrap();
    migrator_before(MULTI_INBOX_PK_SWAP)
        .run(&pool)
        .await
        .unwrap();

    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();

    sqlx::raw_sql(include_str!("crm_multi_inbox_pk_swap_after.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn crm_multi_inbox_foundation_lock_timeout_rolls_back_and_retries(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    migrator_before(MULTI_INBOX_FOUNDATION)
        .run(&pool)
        .await
        .unwrap();

    let mut writer = pool.begin().await.unwrap();
    sqlx::raw_sql("LOCK TABLE crm_email_consent IN ROW EXCLUSIVE MODE")
        .execute(&mut *writer)
        .await
        .unwrap();
    let mut connection = pool.acquire().await.unwrap();
    let error = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        migrator_through(MULTI_INBOX_FOUNDATION).run(&mut *connection),
    )
    .await
    .expect("foundation migration must honor lock_timeout")
    .expect_err("writer lock must block foundation DDL");
    assert!(error.to_string().contains("lock timeout"), "{error}");
    connection.close().await.unwrap();

    sqlx::raw_sql(
        "DO $$ BEGIN
            IF EXISTS (
                SELECT 1 FROM information_schema.columns
                WHERE table_schema = 'public'
                  AND table_name = 'crm_email_consent'
                  AND column_name = 'owner_kind'
            ) THEN
                RAISE EXCEPTION 'foundation DDL did not roll back atomically';
            END IF;
        END $$;",
    )
    .execute(&pool)
    .await
    .unwrap();

    writer.rollback().await.unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
}
