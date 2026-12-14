use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};

/// `document-one` has versions 1 (older) and 2 (latest).
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("basic_versioned_document"))
)]
async fn saves_on_top_of_the_latest_version(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let saved = save_document_if_latest(&pool, "document-one", 2).await?;
    let ConditionalSave::Saved {
        document_version_id,
        owner,
    } = saved
    else {
        panic!("expected a save, got {saved:?}");
    };
    let document = crate::document::get_basic_document(&pool, "document-one").await?;
    assert_eq!(owner, document.owner);
    let (latest, _) =
        crate::document::get_latest_document_version_id(&pool, "document-one").await?;
    assert_eq!(latest, document_version_id);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("basic_versioned_document"))
)]
async fn refuses_a_save_based_on_an_older_version(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let saved = save_document_if_latest(&pool, "document-one", 1).await?;
    assert_eq!(saved, ConditionalSave::Conflict { latest: 2 });
    let versions: i64 = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM "DocumentInstance" WHERE "documentId" = 'document-one'"#
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(versions, 2, "nothing was recorded");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("basic_versioned_document"))
)]
async fn of_two_saves_based_on_one_version_only_one_is_stored(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let (first, second) = futures::join!(
        save_document_if_latest(&pool, "document-one", 2),
        save_document_if_latest(&pool, "document-one", 2),
    );
    let outcomes = [first?, second?];
    let saved: Vec<i64> = outcomes
        .iter()
        .filter_map(|outcome| match outcome {
            ConditionalSave::Saved {
                document_version_id,
                ..
            } => Some(*document_version_id),
            ConditionalSave::Conflict { .. } => None,
        })
        .collect();
    assert_eq!(saved.len(), 1, "{outcomes:?}");
    assert!(
        outcomes.contains(&ConditionalSave::Conflict { latest: saved[0] }),
        "{outcomes:?}"
    );
    Ok(())
}

/// A save that waited for the lock still becomes the latest version, as
/// readers order versions by `createdAt`.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("basic_versioned_document"))
)]
async fn the_saved_version_is_the_one_readers_find_latest(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // A head version stamped in the future, as a version committed while a
    // save waited can be relative to that save's transaction start.
    sqlx::query!(
        r#"UPDATE "DocumentInstance" SET "createdAt" = NOW() + interval '1 hour' WHERE id = 2"#
    )
    .execute(&pool)
    .await?;
    let saved = save_document_if_latest(&pool, "document-one", 2).await?;
    let ConditionalSave::Saved {
        document_version_id,
        ..
    } = saved
    else {
        panic!("expected a save, got {saved:?}");
    };
    let (latest, _) =
        crate::document::get_latest_document_version_id(&pool, "document-one").await?;
    assert_eq!(latest, document_version_id);
    Ok(())
}
