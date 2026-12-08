use super::{EMPTY_PUBLIC_SCHEMA, MACRO_DB_MIGRATIONS};
use sqlx::{PgPool, migrate::Migrator};
use std::borrow::Cow;

const MULTI_INBOX_FOUNDATION: i64 = 20261208123033;
const MULTI_INBOX_DROP_LEGACY_FKS: i64 = 20261208133712;
const MULTI_INBOX_PK_SWAP: i64 = 20261208145921;
const CONTACT_SOURCE_TEAM_SCOPE: i64 = 20261208174029;
const CONTACT_SOURCE_TEAM_BACKFILL: i64 = 20261208174046;
const CONTACT_SOURCE_TEAM_INDEX: i64 = 20261208174124;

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

#[sqlx::test(migrations = false)]
async fn contact_source_team_backfill_retries_committed_pages_and_preserves_legacy_writes(
    pool: PgPool,
) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE crm_contacts (id UUID PRIMARY KEY, team_id UUID NOT NULL);
         CREATE TABLE email_links (id UUID PRIMARY KEY);
         CREATE TABLE crm_contact_sources (
             id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
             contact_id UUID NOT NULL REFERENCES crm_contacts(id) ON DELETE CASCADE,
             link_id UUID NOT NULL REFERENCES email_links(id) ON DELETE CASCADE,
             created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
             UNIQUE (contact_id, link_id)
         );
         INSERT INTO email_links (id) VALUES
             ('aaaaaaaa-aaaa-aaaa-aaaa-000000000001'),
             ('aaaaaaaa-aaaa-aaaa-aaaa-000000000002');
         INSERT INTO crm_contacts (id, team_id)
         SELECT lpad(to_hex(n), 32, '0')::uuid,
                CASE WHEN n <= 1250 THEN '11111111-1111-1111-1111-111111111111'::uuid
                     ELSE '22222222-2222-2222-2222-222222222222'::uuid END
         FROM generate_series(1, 2501) n;
         INSERT INTO crm_contact_sources (contact_id, link_id, created_at)
         SELECT lpad(to_hex(n), 32, '0')::uuid,
                'aaaaaaaa-aaaa-aaaa-aaaa-000000000001'::uuid,
                '2020-01-01T00:00:00Z'
         FROM generate_series(1, 2501) n;",
    )
    .execute(&pool)
    .await
    .unwrap();

    let mut bridge = Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version == CONTACT_SOURCE_TEAM_SCOPE)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    bridge.run(&pool).await.unwrap();

    // Legacy writers omit team_id; merge updates reassign contact_id across contacts.
    sqlx::raw_sql(
        "INSERT INTO crm_contact_sources (contact_id, link_id)
         VALUES ('00000000-0000-0000-0000-000000000001', 'aaaaaaaa-aaaa-aaaa-aaaa-000000000002');
         UPDATE crm_contact_sources
         SET contact_id = '00000000-0000-0000-0000-0000000009c5'
         WHERE contact_id = '00000000-0000-0000-0000-000000000001'
           AND link_id = 'aaaaaaaa-aaaa-aaaa-aaaa-000000000002';",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Lock a row on page 2 (n = 1500 = 0x5dc) so page 1 commits and page 2 hits lock_timeout.
    let mut writer = pool.begin().await.unwrap();
    sqlx::raw_sql(
        "SELECT 1 FROM crm_contact_sources
         WHERE contact_id = '00000000-0000-0000-0000-0000000005dc' FOR UPDATE",
    )
    .execute(&mut *writer)
    .await
    .unwrap();
    bridge.migrations.to_mut().extend(
        MACRO_DB_MIGRATIONS
            .iter()
            .filter(|migration| migration.version == CONTACT_SOURCE_TEAM_BACKFILL)
            .cloned(),
    );
    let mut connection = pool.acquire().await.unwrap();
    let error = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        bridge.run(&mut *connection),
    )
    .await
    .expect("a blocked page must honor its lock timeout")
    .expect_err("page 2 is held by writer");
    assert!(error.to_string().contains("lock timeout"), "{error}");
    connection.close().await.unwrap();

    // Page 1 must already be committed; page 2 remains NULL until retry.
    let filled_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM crm_contact_sources WHERE team_id IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        filled_count >= 1000 && filled_count < 2500,
        "expected partial page-1 commit, got {filled_count}"
    );
    writer.rollback().await.unwrap();

    // Complete backfill, validation, ANALYZE, and concurrent index, then verify idempotent re-run.
    let completed = Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| {
                    (CONTACT_SOURCE_TEAM_SCOPE..=CONTACT_SOURCE_TEAM_INDEX)
                        .contains(&migration.version)
                })
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    completed.run(&pool).await.unwrap();
    completed.run(&pool).await.unwrap();

    sqlx::raw_sql(
        "DO $$ BEGIN
            IF EXISTS (
                SELECT 1 FROM crm_contact_sources s
                JOIN crm_contacts c ON c.id = s.contact_id
                WHERE s.team_id IS DISTINCT FROM c.team_id
            ) THEN
                RAISE EXCEPTION 'a contact source has missing or incorrect team scope';
            END IF;
            IF NOT EXISTS (
                SELECT 1 FROM pg_constraint
                WHERE conrelid = 'crm_contact_sources'::regclass
                  AND conname = 'crm_contact_sources_team_id_not_null'
                  AND convalidated
            ) THEN
                RAISE EXCEPTION 'crm_contact_sources_team_id_not_null was not validated';
            END IF;
            IF NOT EXISTS (
                SELECT 1 FROM pg_index
                WHERE indexrelid = 'crm_contact_sources_team_link_idx'::regclass
                  AND indisvalid AND indisready
            ) THEN
                RAISE EXCEPTION 'crm_contact_sources_team_link_idx is not valid and ready';
            END IF;
            IF EXISTS (
                SELECT 1 FROM pg_proc WHERE proname = 'crm_backfill_contact_source_teams'
            ) THEN
                RAISE EXCEPTION 'crm_backfill_contact_source_teams procedure was not dropped';
            END IF;
        END $$;",
    )
    .execute(&pool)
    .await
    .unwrap();
}
