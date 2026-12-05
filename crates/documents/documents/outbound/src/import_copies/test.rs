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
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn a_pending_copy_is_published_once_and_only_for_its_owner(pool: PgPool) {
    let (owner, other) = (user(&pool, OWNER_ID).await, user(&pool, OTHER_ID).await);
    let copy = pending(&pool, &owner, false).await;
    let trashed = pending(&pool, &owner, true).await;
    // Its content failed for good after the import looked at it.
    let failed = pending(&pool, &owner, false).await;
    sqlx::query!(
        r#"UPDATE "Document" SET "contentState" = 'failed', "contentFailure" = 'damaged' WHERE id = $1"#,
        failed.to_string()
    )
    .execute(&pool)
    .await
    .unwrap();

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
    assert!(
        !publish_pending(
            &mut transaction,
            failed,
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
    let kept = sqlx::query!(
        r#"SELECT "contentState" AS state, "contentFailure" AS failure, uploaded FROM "Document" WHERE id = $1"#,
        failed.to_string()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (kept.state.as_str(), kept.failure.as_deref(), kept.uploaded),
        ("failed", Some("damaged"), false)
    );
}

/// A folder from the fixture.
const FOLDER: &str = "d0000000-0000-0000-0000-100000000002";

/// The bytes an import created its file copies from.
const IMPORTED: &[u8] = b"imported deck";

/// A Pending file copy of `owner`'s, made from [`IMPORTED`], trashed when
/// `trashed`.
async fn pending_file(pool: &PgPool, owner: &str, trashed: bool) -> Uuid {
    let id = Uuid::now_v7();
    test_support::insert_pending(pool, id, "Launch plan", owner, "pptx", None, Some(IMPORTED))
        .await
        .unwrap();
    if trashed {
        sqlx::query!(
            r#"UPDATE "Document" SET "deletedAt" = NOW() WHERE id = $1"#,
            id.to_string()
        )
        .execute(pool)
        .await
        .unwrap();
    }
    id
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn only_a_copy_as_the_import_made_it_is_trashed(pool: PgPool) {
    let (owner, other) = (user(&pool, OWNER_ID).await, user(&pool, OTHER_ID).await);
    let untouched = pending_file(&pool, &owner, false).await;
    let theirs = pending_file(&pool, &other, false).await;
    let trashed = pending_file(&pool, &owner, true).await;
    let renamed = pending_file(&pool, &owner, false).await;
    test_support::rename_and_move(&pool, renamed, "My plan", None)
        .await
        .unwrap();
    let moved = pending_file(&pool, &owner, false).await;
    test_support::rename_and_move(&pool, moved, "Launch plan", Some(FOLDER.parse().unwrap()))
        .await
        .unwrap();
    // The owner opened the deck and saved an edit: a second version.
    let saved = pending_file(&pool, &owner, false).await;
    test_support::save_version(
        &pool,
        saved,
        shared_types::document::FileType::Pptx,
        b"edited deck",
    )
    .await
    .unwrap();
    let finalized_file = pending_file(&pool, &owner, false).await;
    // Content that can never be prepared from the file: still trashed as
    // made, under the same guards.
    let failed_file = pending_file(&pool, &owner, false).await;
    sqlx::query!(
        r#"UPDATE "Document" SET "contentState" = 'failed', "contentFailure" = 'damaged' WHERE id = $1"#,
        failed_file.to_string()
    )
    .execute(&pool)
    .await
    .unwrap();
    let pending_doc = pending(&pool, &owner, false).await;
    let published_doc = pending(&pool, &owner, false).await;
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
    let imported = content_sha(IMPORTED);
    let trash = async |transaction: &mut Transaction<'static, Postgres>, copy, owner: &str| {
        trash_copy(transaction, copy, owner, "Launch plan", None, &imported)
            .await
            .unwrap()
    };
    // Kept: another owner's, trashed, renamed, moved, saved again, and any
    // Doc, Pending or Ready (its body may have been edited).
    for copy in [trashed, renamed, moved, saved, pending_doc, published_doc] {
        assert_eq!(
            trash(&mut transaction, copy, &owner).await,
            CopyRemoval::Touched
        );
    }
    assert_eq!(
        trash(&mut transaction, theirs, &owner).await,
        CopyRemoval::Touched
    );
    // Kept: a file whose only version is not made from the import's bytes.
    assert_eq!(
        trash_copy(
            &mut transaction,
            untouched,
            &owner,
            "Launch plan",
            None,
            &content_sha(b"other bytes")
        )
        .await
        .unwrap(),
        CopyRemoval::Touched
    );
    // Trashed: a Pending file as made, and one the finalizer made Ready.
    assert_eq!(
        trash(&mut transaction, untouched, &owner).await,
        CopyRemoval::Trashed
    );
    assert_eq!(
        trash(&mut transaction, finalized_file, &owner).await,
        CopyRemoval::Trashed
    );
    assert_eq!(
        trash(&mut transaction, failed_file, &owner).await,
        CopyRemoval::Trashed
    );
    assert_eq!(
        trash(&mut transaction, missing, &owner).await,
        CopyRemoval::Missing
    );
    // A copy filed in a folder is removed against that folder.
    assert_eq!(
        trash_copy(
            &mut transaction,
            moved,
            &owner,
            "Launch plan",
            Some(FOLDER.parse().unwrap()),
            &imported
        )
        .await
        .unwrap(),
        CopyRemoval::Trashed
    );
    transaction.commit().await.unwrap();
    for gone in [untouched, finalized_file, failed_file, moved] {
        let row = test_support::read(&pool, gone).await.unwrap().unwrap();
        assert!(row.trashed, "in the owner's trash, whole");
    }
    for kept in [theirs, renamed, saved, pending_doc, published_doc] {
        let row = test_support::read(&pool, kept).await.unwrap().unwrap();
        assert!(!row.trashed);
    }
    // A trashed copy is restored like any trashed document.
    test_support::restore(&pool, untouched).await.unwrap();
    assert!(
        !test_support::read(&pool, untouched)
            .await
            .unwrap()
            .unwrap()
            .trashed
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn nothing_changes_when_the_callers_transaction_rolls_back(pool: PgPool) {
    let owner = user(&pool, OWNER_ID).await;
    let copy = pending(&pool, &owner, false).await;
    let doomed = pending_file(&pool, &owner, false).await;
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
        trash_copy(
            &mut transaction,
            doomed,
            &owner,
            "Launch plan",
            None,
            &content_sha(IMPORTED)
        )
        .await
        .unwrap(),
        CopyRemoval::Trashed
    );
    transaction.rollback().await.unwrap();
    assert_eq!(
        state(&pool, copy).await.unwrap().0.as_deref(),
        Some("pending")
    );
    assert!(
        !test_support::read(&pool, doomed)
            .await
            .unwrap()
            .unwrap()
            .trashed
    );
}

/// The owner trashes a stale copy, with a pin and a history entry, while
/// the import trashes it too: neither deadlocks the other, and the copy is
/// trashed once, by the owner. The owner's delete runs `soft_delete_document`'s
/// statements in its order (pins, history, then the document), held open
/// after the history while the import's trash starts.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("documents_test_data"))
)]
async fn the_owner_and_the_import_trashing_one_copy_never_deadlock(pool: PgPool) {
    let owner = user(&pool, OWNER_ID).await;
    let copy = pending_file(&pool, &owner, false).await;
    let key = copy.to_string();
    sqlx::query!(
        r#"INSERT INTO "Pin" ("userId", "pinnedItemId", "pinnedItemType", "pinIndex") VALUES ($1, $2, 'document', 0)"#,
        owner,
        key,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "UserHistory" ("userId", "itemId", "itemType") VALUES ($1, $2, 'document')"#,
        owner,
        key,
    )
    .execute(&pool)
    .await
    .unwrap();

    let mut by_owner = begin(&pool).await;
    sqlx::query!(
        r#"DELETE FROM "Pin" WHERE "pinnedItemId" = $1 AND "pinnedItemType" = 'document'"#,
        key,
    )
    .execute(&mut *by_owner)
    .await
    .unwrap();
    sqlx::query!(
        r#"DELETE FROM "UserHistory" WHERE "itemId" = $1 AND "itemType" = 'document'"#,
        key,
    )
    .execute(&mut *by_owner)
    .await
    .unwrap();

    let import = tokio::spawn({
        let pool = pool.clone();
        let owner = owner.clone();
        async move {
            let mut transaction = pool.begin().await?;
            let outcome = trash_copy(
                &mut transaction,
                copy,
                &owner,
                "Launch plan",
                None,
                &content_sha(IMPORTED),
            )
            .await?;
            transaction.commit().await?;
            Ok::<_, ImportCopyError>(outcome)
        }
    });
    let finished = sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = NOW() WHERE id = $1"#,
        key
    )
    .execute(&mut *by_owner)
    .await;
    assert!(finished.is_ok(), "the owner's delete: {finished:?}");
    by_owner.commit().await.unwrap();

    let outcome = import.await.unwrap();
    assert!(
        matches!(outcome, Ok(CopyRemoval::Touched)),
        "the import found it trashed: {outcome:?}"
    );
    assert!(
        test_support::read(&pool, copy)
            .await
            .unwrap()
            .unwrap()
            .trashed
    );
}
