use super::{EMPTY_PUBLIC_SCHEMA, MACRO_DB_MIGRATIONS};
use sqlx::{PgPool, migrate::Migrator};
use std::borrow::Cow;

const MULTI_INBOX_FOUNDATION: i64 = 20261208123033;
const MULTI_INBOX_DROP_LEGACY_FKS: i64 = 20261208133712;
const SWAP_OUTBOX_PK: i64 = 20261208231222;
const SWAP_CONSENT_PK: i64 = 20261208231232;
const SWAP_POLICY_WORK_PK: i64 = 20261208231233;
const SWAP_POLICY_PREVIEWS_PK: i64 = 20261208231234;
const CONTACT_SOURCE_TEAM_SCOPE: i64 = 20261208231237;
const CONTACT_SOURCE_TEAM_BACKFILL: i64 = 20261208231238;
const CONTACT_SOURCE_LINK_TEAM_IDX: i64 = 20261208231241;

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

const VERIFY_FINAL_PK_SWAP_AND_INDEXES: &str = r#"
DO $$
DECLARE
    pk_cols TEXT;
    idx     TEXT;
BEGIN
    SELECT string_agg(a.attname, ',' ORDER BY u.ord)
      INTO pk_cols
      FROM pg_constraint c
      CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS u(attnum, ord)
      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = u.attnum
     WHERE c.conrelid = 'crm_email_backfill_outbox'::regclass AND c.contype = 'p';
    IF pk_cols IS DISTINCT FROM 'team_id,mailbox_link_id' THEN
        RAISE EXCEPTION 'crm_email_backfill_outbox PK expected team_id,mailbox_link_id, got %', pk_cols;
    END IF;

    SELECT string_agg(a.attname, ',' ORDER BY u.ord)
      INTO pk_cols
      FROM pg_constraint c
      CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS u(attnum, ord)
      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = u.attnum
     WHERE c.conrelid = 'crm_email_consent'::regclass AND c.contype = 'p';
    IF pk_cols IS DISTINCT FROM 'team_id,link_id' THEN
        RAISE EXCEPTION 'crm_email_consent PK expected team_id,link_id, got %', pk_cols;
    END IF;

    SELECT string_agg(a.attname, ',' ORDER BY u.ord)
      INTO pk_cols
      FROM pg_constraint c
      CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS u(attnum, ord)
      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = u.attnum
     WHERE c.conrelid = 'crm_email_policy_work'::regclass AND c.contype = 'p';
    IF pk_cols IS DISTINCT FROM 'team_id,link_id' THEN
        RAISE EXCEPTION 'crm_email_policy_work PK expected team_id,link_id, got %', pk_cols;
    END IF;

    SELECT string_agg(a.attname, ',' ORDER BY u.ord)
      INTO pk_cols
      FROM pg_constraint c
      CROSS JOIN LATERAL unnest(c.conkey) WITH ORDINALITY AS u(attnum, ord)
      JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = u.attnum
     WHERE c.conrelid = 'crm_email_policy_previews'::regclass AND c.contype = 'p';
    IF pk_cols IS DISTINCT FROM 'team_id,link_id' THEN
        RAISE EXCEPTION 'crm_email_policy_previews PK expected team_id,link_id, got %', pk_cols;
    END IF;

    FOREACH idx IN ARRAY ARRAY[
        'crm_email_consent_team_user_link_idx',
        'crm_contact_sources_team_link_idx',
        'crm_contact_sources_link_team_idx'
    ] LOOP
        IF NOT EXISTS (
            SELECT 1 FROM pg_index
            WHERE indexrelid = to_regclass(idx) AND indisvalid AND indisready
        ) THEN
            RAISE EXCEPTION 'index % is missing or invalid', idx;
        END IF;
    END LOOP;

    IF NOT EXISTS (
        SELECT 1 FROM pg_index
        WHERE indexrelid = to_regclass('crm_contact_sources_link_id_idx') AND indisvalid AND indisready
    ) THEN
        RAISE EXCEPTION 'crm_contact_sources_link_id_idx must remain valid during rollout';
    END IF;
END $$;
"#;

/// Exercises both Step 2a (#14801) and Step 2b-1 writer SQL across all four
/// tables at an arbitrary prefix of the four single-table PK swaps.
const EXERCISE_2A_AND_2B1_WRITERS: &str = r#"
DO $$
DECLARE
    t1     CONSTANT UUID := '11111111-1111-1111-1111-111111111111';
    u1     CONSTANT TEXT := 'macro|user-0001@example.com';
    u2     CONSTANT TEXT := 'macro|user-0002@example.com';
    l1_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000001';
    l2_pri CONSTANT UUID := '00000000-0000-0000-0001-000000000002';
    inc1   UUID;
    w1     CONSTANT UUID := '00000000-0000-0000-0005-000000000901';
    p1     CONSTANT UUID := '00000000-0000-0000-0006-000000000901';
    ctx1   CONSTANT UUID := '00000000-0000-0000-0006-000000000902';
BEGIN
    -- 1. Step 2a writer SQL: per-link ON CONFLICT upserts across all four tables
    -- (u2 = legacy SetConsent writer; u1 = policy-managed EnableAll + work/preview/outbox writers).
    INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled)
    VALUES (t1, u2, l2_pri, TRUE)
    ON CONFLICT (team_id, link_id) DO UPDATE
        SET enabled = EXCLUDED.enabled, updated_at = now()
    WHERE crm_email_consent.user_id = EXCLUDED.user_id;

    INSERT INTO crm_email_consent (team_id, user_id, link_id, consent_incarnation)
    VALUES (t1, u1, l1_pri, '00000000-0000-0000-0004-000000000901'::uuid)
    ON CONFLICT DO NOTHING;

    UPDATE crm_email_consent
       SET consent_incarnation = '00000000-0000-0000-0004-000000000901'::uuid
     WHERE team_id = t1 AND link_id = l1_pri AND user_id = u1 AND consent_incarnation IS NULL;

    UPDATE crm_email_consent
       SET mode = 'all',
           enabled = TRUE,
           selected_enabled = FALSE,
           active_rule_revision = NULL,
           updated_at = now()
     WHERE team_id = t1 AND link_id = l1_pri AND user_id = u1
    RETURNING consent_incarnation INTO inc1;

    DELETE FROM crm_email_policy_work
     WHERE team_id = t1 AND member_user_id = u1 AND user_id = u1 AND link_id <> l1_pri;
    INSERT INTO crm_email_policy_work (team_id, user_id, work_id, link_id, consent_incarnation, policy_version)
    VALUES (t1, u1, w1, l1_pri, inc1, 1)
    ON CONFLICT (team_id, link_id) DO UPDATE
        SET work_id = EXCLUDED.work_id,
            consent_incarnation = EXCLUDED.consent_incarnation,
            policy_version = EXCLUDED.policy_version;

    DELETE FROM crm_email_policy_previews
     WHERE team_id = t1 AND member_user_id = u1 AND user_id = u1 AND link_id <> l1_pri;
    INSERT INTO crm_email_policy_previews
        (team_id, user_id, preview_id, link_id, consent_incarnation, policy_version, context_id, definition, expires_at)
    VALUES (t1, u1, p1, l1_pri, inc1, 1, ctx1, '{"schema_version":1,"include":[]}'::jsonb, now() + interval '5 minutes')
    ON CONFLICT (team_id, link_id) DO UPDATE
        SET preview_id = EXCLUDED.preview_id,
            context_id = EXCLUDED.context_id,
            expires_at = EXCLUDED.expires_at;

    DELETE FROM crm_email_backfill_outbox
     WHERE team_id = t1 AND member_user_id = u1 AND user_id = u1 AND mailbox_link_id <> l1_pri;
    INSERT INTO crm_email_backfill_outbox
        (team_id, user_id, mailbox_link_id, link_id, consent_incarnation, policy_version, work_id)
    VALUES (t1, u1, l1_pri, l1_pri, inc1, 1, w1)
    ON CONFLICT (team_id, mailbox_link_id) DO UPDATE
        SET work_id = EXCLUDED.work_id, requested_at = now();

    -- 2. Step 2b-1 writer SQL: disabled superseded-slot cleanup + per-link upsert + stop_sharing deletes.
    UPDATE crm_email_consent SET enabled = FALSE, selected_enabled = FALSE
     WHERE team_id = t1 AND link_id = l2_pri AND user_id = u2;
    DELETE FROM crm_email_backfill_outbox WHERE team_id = t1 AND mailbox_link_id = l2_pri;
    DELETE FROM crm_email_policy_work WHERE team_id = t1 AND link_id = l2_pri;

    INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled)
    VALUES (t1, u2, l2_pri, TRUE)
    ON CONFLICT (team_id, link_id) DO UPDATE
        SET enabled = EXCLUDED.enabled, updated_at = now()
    WHERE crm_email_consent.user_id = EXCLUDED.user_id;
END $$;
"#;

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
    // the PK swap drops (team_id, user_id) primary keys.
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

    // Finish all remaining migrations and verify final PKs and indexes.
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    sqlx::raw_sql(VERIFY_FINAL_PK_SWAP_AND_INDEXES)
        .execute(&pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn crm_multi_inbox_pk_swap_any_prefix_supports_2a_and_2b1_writers_and_resumes_to_completion(
    pool: PgPool,
) {
    // Test every prefix of the four single-table PK swaps:
    // 0 = before any PK swap, 1 = outbox swapped, 2 = +consent, 3 = +policy_work, 4 = +policy_previews.
    let prefix_stops = [
        None,
        Some(SWAP_OUTBOX_PK),
        Some(SWAP_CONSENT_PK),
        Some(SWAP_POLICY_WORK_PK),
        Some(SWAP_POLICY_PREVIEWS_PK),
    ];

    for stop in prefix_stops {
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

        match stop {
            None => {
                migrator_before(SWAP_OUTBOX_PK).run(&pool).await.unwrap();
            }
            Some(version) => {
                migrator_through(version).run(&pool).await.unwrap();
            }
        }

        // Both Step 2a and Step 2b-1 writers must succeed with only this prefix applied.
        sqlx::raw_sql(EXERCISE_2A_AND_2B1_WRITERS)
            .execute(&pool)
            .await
            .unwrap();

        // Re-running the deploy from this prefix must finish all remaining migrations cleanly.
        MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
        sqlx::raw_sql(EXERCISE_2A_AND_2B1_WRITERS)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::raw_sql(VERIFY_FINAL_PK_SWAP_AND_INDEXES)
            .execute(&pool)
            .await
            .unwrap();
    }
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
async fn crm_contact_sources_team_scope_backfills_in_pages_and_resumes_after_lock_timeout(
    pool: PgPool,
) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    migrator_before(CONTACT_SOURCE_TEAM_SCOPE)
        .run(&pool)
        .await
        .unwrap();

    // Seed 2,501 contact sources across 2 teams (>2 committed 1,000-row pages).
    sqlx::raw_sql(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
               ('aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', 'src-owner@example.com', 'src-owner@example.com', 'cus_src'),
               ('bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb', 'src-owner2@example.com', 'src-owner2@example.com', 'cus_src2');
           INSERT INTO "User" (id, email, macro_user_id) VALUES
               ('macro|src-owner@example.com', 'src-owner@example.com', 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa'),
               ('macro|src-owner2@example.com', 'src-owner2@example.com', 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb');
           INSERT INTO team (id, name, owner_id) VALUES
               ('11111111-1111-1111-1111-111111111111', 'Team One', 'macro|src-owner@example.com'),
               ('22222222-2222-2222-2222-222222222222', 'Team Two', 'macro|src-owner2@example.com');
           INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider) VALUES
               ('aaaaaaaa-aaaa-aaaa-aaaa-000000000001', 'macro|src-owner@example.com', 'fa_src_1', 'src-owner@example.com', 'GMAIL'),
               ('aaaaaaaa-aaaa-aaaa-aaaa-000000000002', 'macro|src-owner@example.com', 'fa_src_2', 'src-alt@example.com', 'GMAIL');
           INSERT INTO crm_contacts (id, team_id, first_interaction, last_interaction)
           SELECT lpad(to_hex(n), 32, '0')::uuid,
                  CASE WHEN n <= 1250 THEN '11111111-1111-1111-1111-111111111111'::uuid
                       ELSE '22222222-2222-2222-2222-222222222222'::uuid END,
                  now(), now()
           FROM generate_series(1, 2501) n;
           INSERT INTO crm_contact_sources (contact_id, link_id, created_at)
           SELECT lpad(to_hex(n), 32, '0')::uuid,
                  'aaaaaaaa-aaaa-aaaa-aaaa-000000000001'::uuid,
                  '2020-01-01T00:00:00Z'
           FROM generate_series(1, 2501) n;"#,
    )
    .execute(&pool)
    .await
    .unwrap();

    migrator_through(CONTACT_SOURCE_TEAM_SCOPE)
        .run(&pool)
        .await
        .unwrap();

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
    let mut connection = pool.acquire().await.unwrap();
    let error = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        migrator_through(CONTACT_SOURCE_TEAM_BACKFILL).run(&mut *connection),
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
        (1000..2500).contains(&filled_count),
        "expected partial page-1 commit, got {filled_count}"
    );
    writer.rollback().await.unwrap();

    // Complete backfill, validation, and concurrent indexes.
    let completed = migrator_through(CONTACT_SOURCE_LINK_TEAM_IDX);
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
            IF NOT EXISTS (
                SELECT 1 FROM pg_index
                WHERE indexrelid = 'crm_contact_sources_link_team_idx'::regclass
                  AND indisvalid AND indisready
            ) THEN
                RAISE EXCEPTION 'crm_contact_sources_link_team_idx is not valid and ready';
            END IF;
            IF EXISTS (
                SELECT 1 FROM pg_proc WHERE proname = 'crm_backfill_contact_source_teams'
            ) THEN
                RAISE EXCEPTION 'crm_backfill_contact_source_teams procedure was not dropped';
            END IF;
            IF NOT EXISTS (
                SELECT 1 FROM pg_stats
                WHERE schemaname = 'public'
                  AND tablename = 'crm_contact_sources'
                  AND attname = 'team_id'
            ) THEN
                RAISE EXCEPTION 'crm_contact_sources.team_id was not analyzed during validation';
            END IF;
        END $$;",
    )
    .execute(&pool)
    .await
    .unwrap();
}
