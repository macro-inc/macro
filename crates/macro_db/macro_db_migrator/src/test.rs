mod crm_multi_inbox;
mod integration_catalog;
mod legacy_product_rekey;
mod task_dependencies;
use super::MACRO_DB_MIGRATIONS;
use sqlx::{PgPool, migrate::Migrator};
use std::borrow::Cow;

/// CI clones every test database from a `template1` that already holds the macrodb
/// schema (`just setup_test_template`). These tests build their own schema, so they
/// start from an empty `public` schema.
const EMPTY_PUBLIC_SCHEMA: &str = "DROP SCHEMA public CASCADE; CREATE SCHEMA public;";

const SCHEMA_DROP_VERSION: i64 = 20261002150422;
const EMAIL_DELIVERY_VERSION: i64 = 20261015141405;

#[sqlx::test(migrations = false)]
async fn contact_email_team_backfill_retries_committed_pages_and_preserves_legacy_writes(
    pool: PgPool,
) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    // This historical fixture deliberately predates the alias team column.
    // Use the deployed alias DDL and primary-address trigger, not a test copy.
    sqlx::raw_sql(
        "CREATE TABLE crm_contacts (id UUID PRIMARY KEY, team_id UUID NOT NULL, email TEXT);",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../macro_db_client/migrations/20261110150962_crm_contact_emails.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("test/contact_email_team_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let mut bridge = Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version == 20261208072135)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    bridge.run(&pool).await.unwrap();
    // Old writers omit team_id, including the primary-email trigger. Alias
    // reassignment must take the destination contact's team, not its old one.
    sqlx::raw_sql(include_str!("test/contact_email_team_legacy.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let mut writer = pool.begin().await.unwrap();
    sqlx::raw_sql(
        "SELECT 1 FROM crm_contact_emails WHERE email='person-1500@example.com' FOR UPDATE",
    )
    .execute(&mut *writer)
    .await
    .unwrap();
    bridge.migrations.to_mut().extend(
        MACRO_DB_MIGRATIONS
            .iter()
            .filter(|migration| migration.version == 20261208072232)
            .cloned(),
    );
    let mut connection = pool.acquire().await.unwrap();
    let error = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        bridge.run(&mut *connection),
    )
    .await
    .expect("a blocked page must honor its lock timeout")
    .expect_err("the second page is held by the writer");
    assert!(error.to_string().contains("lock timeout"), "{error}");
    connection.close().await.unwrap();
    sqlx::raw_sql(include_str!("test/contact_email_team_partial.sql"))
        .execute(&pool)
        .await
        .unwrap();
    writer.rollback().await.unwrap();

    let completed = Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| (20261208072135..=20261208072311).contains(&migration.version))
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    completed.run(&pool).await.unwrap();
    completed.run(&pool).await.unwrap();
    // The assertions span the upgrade boundary, so these are runtime fixture
    // statements rather than macros compiled against only the final schema.
    sqlx::raw_sql(include_str!("test/contact_email_team_after.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn email_delivery_upgrade_preserves_existing_schedules_and_attachments(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    let before_delivery = Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version < EMAIL_DELIVERY_VERSION)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before_delivery.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!(
        "../../../email/email_db_client/fixtures/get_process_scheduled_messages.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("test/before_email_delivery.sql"))
        .execute(&pool)
        .await
        .unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("test/after_email_delivery.sql"))
        .execute(&pool)
        .await
        .unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
}
const OUTLOOK_RUNTIME_VERSION: i64 = 20261004022345;

async fn before_drop(pool: &PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(pool)
        .await
        .unwrap();
    let migrator = Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version < SCHEMA_DROP_VERSION)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    migrator.run(pool).await.unwrap();
    // These fixture queries intentionally target the historical schema, which
    // cannot be checked against the current compile-time database.
    sqlx::raw_sql(include_str!("test/before_schema_drop.sql"))
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn schema_drop_preserves_imported_rows_and_parent_cascades(pool: PgPool) {
    before_drop(&pool).await;
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("test/after_schema_drop.sql"))
        .execute(&pool)
        .await
        .unwrap();
    // The SQLx migration ledger must also make subsequent runs no-ops.
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn schema_drop_rejects_rootless_placeables_atomically(pool: PgPool) {
    before_drop(&pool).await;
    sqlx::raw_sql(r#"UPDATE "PdfPlaceableCommentAnchor" SET root_id = NULL"#)
        .execute(&pool)
        .await
        .unwrap();
    assert!(MACRO_DB_MIGRATIONS.run(&pool).await.is_err());
    // PostgreSQL rolls back the preceding function/column changes as well.
    sqlx::raw_sql(
        r#"SELECT channel_id FROM comms_messages;
           SELECT "threadId" FROM "PdfPlaceableCommentAnchor";
           SELECT * FROM "Comment";
           SELECT 'sync_comms_message_parent()'::regprocedure;"#,
    )
    .execute(&pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn outlook_schema_lock_timeout_rolls_back_and_can_be_retried(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    let mut migrator = Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version < OUTLOOK_RUNTIME_VERSION)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    migrator.run(&pool).await.unwrap();

    // A normal email writer holds this lock until it commits. The migration
    // must give up promptly and roll back the earlier schema changes too.
    let mut writer = pool.begin().await.unwrap();
    sqlx::raw_sql("LOCK TABLE email_messages IN ROW EXCLUSIVE MODE")
        .execute(&mut *writer)
        .await
        .unwrap();
    migrator.migrations.to_mut().push(
        MACRO_DB_MIGRATIONS
            .iter()
            .find(|migration| {
                migration.version == OUTLOOK_RUNTIME_VERSION
                    && !migration.migration_type.is_down_migration()
            })
            .unwrap()
            .clone(),
    );
    let mut migration_connection = pool.acquire().await.unwrap();
    let error = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        migrator.run(&mut *migration_connection),
    )
    .await
    .expect("schema migration must not wait indefinitely for a writer")
    .expect_err("the writer must prevent the schema lock");
    assert!(error.to_string().contains("lock timeout"), "{error}");
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM information_schema.columns
             WHERE table_schema = 'public' AND table_name = 'email_links'
               AND column_name = 'sync_generation'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(0)
    );
    // A failed CLI migration exits its session, releasing SQLx's advisory lock.
    migration_connection.close().await.unwrap();
    writer.rollback().await.unwrap();
    migrator.run(&pool).await.unwrap();
    migrator.run(&pool).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn outlook_online_migrations_preserve_existing_mail_and_reminders(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    let before_outlook = Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version < OUTLOOK_RUNTIME_VERSION)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before_outlook.run(&pool).await.unwrap();
    // This fixture intentionally targets the historical schema, before the
    // provider columns and reminder methods exist.
    sqlx::raw_sql(include_str!("test/before_outlook.sql"))
        .execute(&pool)
        .await
        .unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("test/after_outlook.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn generic_call_entities_preserve_native_identity_and_optional_resources(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    let before_calls = Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version < 20261006214256)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before_calls.run(&pool).await.unwrap();
    // Multi-statement migration fixtures intentionally exercise both historical
    // and current schemas, including constraint failures inside savepoints.
    sqlx::raw_sql(include_str!("test/call_entities_before.sql"))
        .execute(&pool)
        .await
        .unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("test/call_entities_after.sql"))
        .execute(&pool)
        .await
        .unwrap();
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
}
