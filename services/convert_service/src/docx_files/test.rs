use shared_types::document::BomPart;
use sqlx::{Pool, Postgres};

use super::*;

fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("docx_files"))
)]
async fn a_read_by_id_returns_only_the_named_live_uploaded_docx_files(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let documents = get_docx_files_by_ids(
        &pool,
        &ids(&[
            "docx-b",
            "docx-a",
            "docx-trashed",
            "docx-not-uploaded",
            "pdf-named",
            "docx-no-bom",
            "missing",
        ]),
    )
    .await?;

    let found: Vec<&str> = documents
        .iter()
        .map(|document| document.document_id.as_str())
        .collect();
    assert_eq!(found, ["docx-a", "docx-b"]);

    let docx_a = &documents[0];
    assert_eq!(
        docx_a.document_version_id, 2,
        "the latest bill of materials"
    );
    let parts: Vec<BomPart> = serde_json::from_value(
        docx_a
            .document_bom
            .clone()
            .expect("docx-a has stored parts"),
    )?;
    let mut shas: Vec<&str> = parts.iter().map(|part| part.sha.as_str()).collect();
    shas.sort_unstable();
    assert_eq!(shas, ["sha-a-document", "sha-a-styles"]);
    Ok(())
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("docx_files"))
)]
async fn a_read_by_id_refuses_more_ids_than_the_limit(pool: Pool<Postgres>) {
    let too_many: Vec<String> = (0..=MAX_DOCUMENT_IDS).map(|i| format!("doc-{i}")).collect();

    assert!(get_docx_files_by_ids(&pool, &too_many).await.is_err());
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("docx_files"))
)]
async fn marking_a_pending_docx_damaged_sets_failed_state_and_clears_uploaded(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE "Document"
        SET "contentState" = 'pending',
            "contentLocation" = 'converted_pdf',
            "contentFailure" = NULL,
            "uploaded" = true
        WHERE id = 'docx-a'
        "#
    )
    .execute(&pool)
    .await?;

    let marked = mark_pending_docx_damaged(&pool, "docx-a").await?;
    assert!(marked);

    let row = sqlx::query!(
        r#"
        SELECT "uploaded", "contentState", "contentLocation", "contentFailure"
        FROM "Document"
        WHERE id = 'docx-a'
        "#
    )
    .fetch_one(&pool)
    .await?;
    assert!(!row.uploaded);
    assert_eq!(row.contentState, "failed");
    assert_eq!(row.contentLocation, None);
    assert_eq!(row.contentFailure.as_deref(), Some("damaged"));

    // Repeating on the now-failed document is a no-op.
    assert!(!mark_pending_docx_damaged(&pool, "docx-a").await?);

    // Pre-unzip pending state (e.g., renamed .doc during pass-1 upgrade):
    // `uploaded = false`, `contentLocation = NULL`.
    sqlx::query!(
        r#"
        UPDATE "Document"
        SET "contentState" = 'pending',
            "contentLocation" = NULL,
            "contentFailure" = NULL,
            "uploaded" = false
        WHERE id = 'docx-b'
        "#
    )
    .execute(&pool)
    .await?;

    assert!(mark_pending_docx_damaged(&pool, "docx-b").await?);
    let pre_unzip = sqlx::query!(
        r#"
        SELECT "uploaded", "contentState", "contentLocation", "contentFailure"
        FROM "Document"
        WHERE id = 'docx-b'
        "#
    )
    .fetch_one(&pool)
    .await?;
    assert!(!pre_unzip.uploaded);
    assert_eq!(pre_unzip.contentState, "failed");
    assert_eq!(pre_unzip.contentLocation, None);
    assert_eq!(pre_unzip.contentFailure.as_deref(), Some("damaged"));
    Ok(())
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("docx_files"))
)]
async fn marking_a_non_pending_or_non_docx_document_damaged_leaves_it_unchanged(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO "Document" ("id", "name", "fileType", "owner", "uploaded", "contentState", "contentLocation", "contentFailure", "createdAt", "updatedAt")
        VALUES
            ('docx-ready', 'r', 'docx', 'macro|owner@example.com', true, 'ready', 'converted_pdf', NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
            ('docx-locked', 'l', 'docx', 'macro|owner@example.com', false, 'failed', NULL, 'password_protected', '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
            ('docx-unknown', 'u', 'docx', 'macro|owner@example.com', false, 'unknown', NULL, NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
            ('legacy-doc-pending', 'd1', 'doc', 'macro|owner@example.com', false, 'pending', 'object_storage', NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
            ('legacy-doc-ready', 'd2', 'doc', 'macro|owner@example.com', true, 'ready', 'object_storage', NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00'),
            ('untyped-pending', 'u2', NULL, 'macro|owner@example.com', false, 'pending', NULL, NULL, '2026-11-01 00:00:00', '2026-11-01 00:00:00')
        "#
    )
    .execute(&pool)
    .await?;

    for id in [
        "docx-ready",
        "docx-locked",
        "docx-unknown",
        "legacy-doc-pending",
        "legacy-doc-ready",
        "untyped-pending",
        "missing-document",
    ] {
        assert!(
            !mark_pending_docx_damaged(&pool, id).await?,
            "{id} must not be marked damaged"
        );
    }

    let ready = sqlx::query!(
        r#"SELECT "uploaded", "contentState", "contentLocation", "contentFailure" FROM "Document" WHERE id = 'docx-ready'"#
    )
    .fetch_one(&pool)
    .await?;
    assert!(ready.uploaded);
    assert_eq!(ready.contentState, "ready");
    assert_eq!(ready.contentLocation.as_deref(), Some("converted_pdf"));
    assert_eq!(ready.contentFailure, None);

    let locked = sqlx::query!(
        r#"SELECT "contentState", "contentFailure" FROM "Document" WHERE id = 'docx-locked'"#
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(locked.contentState, "failed");
    assert_eq!(locked.contentFailure.as_deref(), Some("password_protected"));

    let legacy = sqlx::query!(
        r#"SELECT "contentState", "contentFailure" FROM "Document" WHERE id = 'legacy-doc-pending'"#
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(legacy.contentState, "pending");
    assert_eq!(legacy.contentFailure, None);

    Ok(())
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("docx_files"))
)]
async fn marking_a_locked_document_times_out_instead_of_stalling(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        UPDATE "Document"
        SET "contentState" = 'pending',
            "contentLocation" = 'converted_pdf',
            "contentFailure" = NULL
        WHERE id = 'docx-a'
        "#
    )
    .execute(&pool)
    .await?;

    let mut holder = pool.begin().await?;
    sqlx::query!(r#"SELECT id FROM "Document" WHERE id = 'docx-a' FOR UPDATE"#)
        .fetch_one(&mut *holder)
        .await?;

    let err = mark_pending_docx_damaged(&pool, "docx-a")
        .await
        .expect_err("contended row must fail at lock_timeout");
    let sqlx_err = err
        .downcast_ref::<sqlx::Error>()
        .and_then(sqlx::Error::as_database_error);
    assert_eq!(
        sqlx_err.and_then(|db_err| db_err.code()).as_deref(),
        Some("55P03"),
        "expected lock_not_available (55P03), got {err:?}"
    );

    holder.rollback().await?;
    Ok(())
}
