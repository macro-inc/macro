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

/// A folder from the fixture.
const FOLDER: &str = "d0000000-0000-0000-0000-100000000002";

async fn set(pool: &PgPool, id: Uuid, change: &str) {
    let id = id.to_string();
    match change {
        "rename" => sqlx::query!(
            r#"UPDATE "Document" SET name = 'My plan' WHERE id = $1"#,
            id
        ),
        "move" => sqlx::query!(
            r#"UPDATE "Document" SET "projectId" = $2 WHERE id = $1"#,
            id,
            FOLDER
        ),
        "pdf" => sqlx::query!(
            r#"UPDATE "Document" SET "fileType" = 'pdf' WHERE id = $1"#,
            id
        ),
        _ => unreachable!("{change}"),
    }
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("documents_test_data"))
)]
async fn only_a_copy_as_the_import_made_it_is_deleted(pool: PgPool) {
    let (owner, other) = (user(&pool, OWNER_ID).await, user(&pool, OTHER_ID).await);
    let untouched = pending(&pool, &owner, false).await;
    let theirs = pending(&pool, &other, false).await;
    let trashed = pending(&pool, &owner, true).await;
    let renamed = pending(&pool, &owner, false).await;
    set(&pool, renamed, "rename").await;
    let moved = pending(&pool, &owner, false).await;
    set(&pool, moved, "move").await;
    let published_doc = pending(&pool, &owner, false).await;
    let finalized_file = pending(&pool, &owner, false).await;
    set(&pool, finalized_file, "pdf").await;
    let missing = Uuid::now_v7();
    let mut transaction = begin(&pool).await;
    for (copy, location) in [
        (published_doc, DocumentContentLocation::SyncService),
        (finalized_file, DocumentContentLocation::ObjectStorage),
    ] {
        assert!(
            publish_pending(&mut transaction, copy, &owner, location)
                .await
                .unwrap()
        );
    }
    let delete = async |transaction: &mut Transaction<'static, Postgres>, copy, owner: &str| {
        delete_copy(transaction, copy, owner, "Launch plan", None)
            .await
            .unwrap()
    };
    // Kept: another owner's, trashed, renamed, moved, and a Doc made Ready.
    for copy in [trashed, renamed, moved, published_doc] {
        assert_eq!(
            delete(&mut transaction, copy, &owner).await,
            CopyRemoval::Touched
        );
    }
    assert_eq!(
        delete(&mut transaction, theirs, &owner).await,
        CopyRemoval::Touched
    );
    // Removed: a Pending Doc as made, and a file the finalizer made Ready.
    assert_eq!(
        delete(&mut transaction, untouched, &owner).await,
        CopyRemoval::Deleted
    );
    assert_eq!(
        delete(&mut transaction, finalized_file, &owner).await,
        CopyRemoval::Deleted
    );
    assert_eq!(
        delete(&mut transaction, missing, &owner).await,
        CopyRemoval::Missing
    );
    // A copy filed in a folder is removed against that folder.
    assert_eq!(
        delete_copy(
            &mut transaction,
            moved,
            &owner,
            "Launch plan",
            Some(FOLDER.parse().unwrap())
        )
        .await
        .unwrap(),
        CopyRemoval::Deleted
    );
    transaction.commit().await.unwrap();
    for gone in [untouched, finalized_file, moved] {
        assert_eq!(state(&pool, gone).await, None);
    }
    for kept in [theirs, trashed, renamed, published_doc] {
        assert!(state(&pool, kept).await.is_some());
    }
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
    assert_eq!(
        delete_copy(&mut transaction, doomed, &owner, "Launch plan", None)
            .await
            .unwrap(),
        CopyRemoval::Deleted
    );
    transaction.rollback().await.unwrap();
    assert_eq!(
        state(&pool, copy).await.unwrap().0.as_deref(),
        Some("pending")
    );
    assert!(state(&pool, doomed).await.is_some());
}
