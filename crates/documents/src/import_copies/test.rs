use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::*;

/// The fixture's users, by their macro user ids.
const OWNER_ID: &str = "a2222222-2222-2222-2222-222222222222";
const OTHER_ID: &str = "a3333333-3333-3333-3333-333333333333";

async fn user(pool: &PgPool, macro_user_id: &str) -> String {
    sqlx::query_scalar!(
        r#"SELECT id FROM "User" WHERE macro_user_id::text = $1"#,
        macro_user_id
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A Pending markdown copy of `owner`'s, trashed when `trashed`.
async fn pending(pool: &PgPool, owner: &str, trashed: bool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO "Document" (id, name, owner, "fileType", "contentState", "deletedAt")
        VALUES ($1, 'Launch plan', $2, 'md', 'pending', CASE WHEN $3 THEN NOW() END)
        "#,
        id.to_string(),
        owner,
        trashed,
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn state(pool: &PgPool, id: Uuid) -> Option<(Option<String>, Option<String>, bool)> {
    sqlx::query!(
        r#"SELECT "contentState" AS "state?", "contentLocation" AS "location?", uploaded FROM "Document" WHERE id = $1"#,
        id.to_string()
    )
    .fetch_optional(pool)
    .await
    .unwrap()
    .map(|row| (row.state, row.location, row.uploaded))
}

async fn begin(pool: &PgPool) -> Transaction<'static, Postgres> {
    pool.begin().await.unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("documents_test_data"))
)]
async fn a_pending_copy_is_published_once_and_only_for_its_owner(pool: PgPool) {
    let (owner, other) = (user(&pool, OWNER_ID).await, user(&pool, OTHER_ID).await);
    let copy = pending(&pool, &owner, false).await;
    let trashed = pending(&pool, &owner, true).await;

    let mut transaction = begin(&pool).await;
    assert!(
        !publish_pending(
            &mut transaction,
            copy,
            &other,
            DocumentContentLocation::SyncService
        )
        .await
        .unwrap()
    );
    assert!(
        !publish_pending(
            &mut transaction,
            trashed,
            &owner,
            DocumentContentLocation::SyncService
        )
        .await
        .unwrap()
    );
    assert!(!hold_ready(&mut transaction, copy, &owner).await.unwrap());
    assert!(
        publish_pending(
            &mut transaction,
            copy,
            &owner,
            DocumentContentLocation::SyncService
        )
        .await
        .unwrap()
    );
    // Published once: a second publish changes nothing.
    assert!(
        !publish_pending(
            &mut transaction,
            copy,
            &owner,
            DocumentContentLocation::SyncService
        )
        .await
        .unwrap()
    );
    assert!(hold_ready(&mut transaction, copy, &owner).await.unwrap());
    assert!(!hold_ready(&mut transaction, copy, &other).await.unwrap());
    transaction.commit().await.unwrap();

    assert_eq!(
        state(&pool, copy).await,
        Some((Some("ready".into()), Some("sync_service".into()), true))
    );
    assert_eq!(
        state(&pool, trashed).await.unwrap().0.as_deref(),
        Some("pending")
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("documents_test_data"))
)]
async fn only_the_owners_untrashed_copy_is_deleted_ready_or_not(pool: PgPool) {
    let (owner, other) = (user(&pool, OWNER_ID).await, user(&pool, OTHER_ID).await);
    let unfinished = pending(&pool, &owner, false).await;
    let trashed = pending(&pool, &owner, true).await;
    let ready = pending(&pool, &owner, false).await;
    let mut transaction = begin(&pool).await;
    assert!(
        publish_pending(
            &mut transaction,
            ready,
            &owner,
            DocumentContentLocation::SyncService
        )
        .await
        .unwrap()
    );
    assert!(
        !delete_copy(&mut transaction, unfinished, &other)
            .await
            .unwrap()
    );
    assert!(
        !delete_copy(&mut transaction, trashed, &owner)
            .await
            .unwrap()
    );
    assert!(
        delete_copy(&mut transaction, unfinished, &owner)
            .await
            .unwrap()
    );
    // A copy the upload finalizer made Ready goes the same way.
    assert!(delete_copy(&mut transaction, ready, &owner).await.unwrap());
    assert!(!exists(&mut transaction, unfinished).await.unwrap());
    assert!(!exists(&mut transaction, ready).await.unwrap());
    assert!(exists(&mut transaction, trashed).await.unwrap());
    transaction.commit().await.unwrap();
    assert_eq!(state(&pool, unfinished).await, None);
    assert_eq!(state(&pool, ready).await, None);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("documents_test_data"))
)]
async fn nothing_changes_when_the_callers_transaction_rolls_back(pool: PgPool) {
    let owner = user(&pool, OWNER_ID).await;
    let copy = pending(&pool, &owner, false).await;
    let doomed = pending(&pool, &owner, false).await;
    let mut transaction = begin(&pool).await;
    assert!(
        publish_pending(
            &mut transaction,
            copy,
            &owner,
            DocumentContentLocation::ObjectStorage
        )
        .await
        .unwrap()
    );
    assert!(delete_copy(&mut transaction, doomed, &owner).await.unwrap());
    transaction.rollback().await.unwrap();
    assert_eq!(
        state(&pool, copy).await.unwrap().0.as_deref(),
        Some("pending")
    );
    assert!(state(&pool, doomed).await.is_some());
}
