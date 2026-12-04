//! Document rows for other crates' tests of an import's copies: what the
//! importer's own creator would leave, and how a test reads them back,
//! without those crates writing the documents table themselves.

use sqlx::PgPool;
use uuid::Uuid;

/// A document row as a test reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyRow {
    /// Its owner.
    pub owner: String,
    /// Whether it is in the trash.
    pub trashed: bool,
    /// Whether its content is ready (published).
    pub ready: bool,
}

/// Insert `owner`'s Pending document `id`, as an import's pending create
/// does, filed in `folder` (a stand-in folder row is made for it when the
/// test has none). A file's first version is made from `content` (its
/// bytes), as the file creator records it; a Doc has none.
pub async fn insert_pending(
    pool: &PgPool,
    id: Uuid,
    name: &str,
    owner: &str,
    file_type: &str,
    folder: Option<Uuid>,
    content: Option<&[u8]>,
) -> Result<(), sqlx::Error> {
    let folder = folder.map(|folder| folder.to_string());
    if let Some(folder) = &folder {
        sqlx::query!(
            r#"INSERT INTO "Project" (id, name, "userId") VALUES ($1, 'Imported folder', $2) ON CONFLICT (id) DO NOTHING"#,
            folder,
            owner,
        )
        .execute(pool)
        .await?;
    }
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType", "contentState", "projectId") VALUES ($1, $2, $3, $4, 'pending', $5)"#,
        id.to_string(),
        name,
        owner,
        file_type,
        folder,
    )
    .execute(pool)
    .await?;
    if let Some(content) = content {
        sqlx::query!(
            r#"INSERT INTO "DocumentInstance" ("documentId", sha) VALUES ($1, $2)"#,
            id.to_string(),
            super::content_sha(content),
        )
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Save file document `id` again with `content`, through the save path a
/// file editor uses (`save_document`): a new version under the same id.
pub async fn save_version(
    pool: &PgPool,
    id: Uuid,
    file_type: shared_types::document::FileType,
    content: &[u8],
) -> anyhow::Result<()> {
    macro_db_client::document::save_document(
        pool,
        &id.to_string(),
        file_type,
        Some(&super::content_sha(content)),
        None,
        None,
    )
    .await?;
    Ok(())
}

/// Rename document `id` and file it in `folder`, as its owner would.
pub async fn rename_and_move(
    pool: &PgPool,
    id: Uuid,
    name: &str,
    folder: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"UPDATE "Document" SET name = $2, "projectId" = $3, "updatedAt" = NOW() WHERE id = $1"#,
        id.to_string(),
        name,
        folder.map(|folder| folder.to_string()) as Option<String>,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Document `id` as it is now; `None` when no document has the id.
pub async fn read(pool: &PgPool, id: Uuid) -> Result<Option<CopyRow>, sqlx::Error> {
    Ok(sqlx::query!(
        r#"SELECT owner, "deletedAt" IS NOT NULL AS "trashed!", "contentState" AS "state?" FROM "Document" WHERE id = $1"#,
        id.to_string(),
    )
    .fetch_optional(pool)
    .await?
    .map(|row| CopyRow {
        owner: row.owner,
        trashed: row.trashed,
        ready: row.state.as_deref() == Some("ready"),
    }))
}

/// Remove document `id`'s row, as a creator's cleanup after a failed create
/// would, leaving whatever content was stored under it.
pub async fn remove_row(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(r#"DELETE FROM "Document" WHERE id = $1"#, id.to_string())
        .execute(pool)
        .await?;
    Ok(())
}

/// Mark document `id` Ready with its content in object storage, as the
/// upload finalizer does when an object lands under its ordinary key.
pub async fn finalize_upload(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"UPDATE "Document" SET uploaded = TRUE, "contentState" = 'ready', "contentLocation" = 'object_storage' WHERE id = $1"#,
        id.to_string(),
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Highlight a passage of PDF document `id` as `owner`, through the writer
/// the PDF viewer's highlight uses (an anchor and its rectangles), returning
/// the anchor's id.
pub async fn highlight(pool: &PgPool, id: Uuid, owner: &str) -> anyhow::Result<Uuid> {
    use shared_types::annotations::create::{
        CreateUnthreadedAnchorRequest, CreateUnthreadedPdfAnchorRequest, PdfHighlightAnchorRequest,
        PdfHighlightRectAnchorRequest,
    };
    let anchor = Uuid::now_v7();
    macro_db_client::annotations::create_anchor::create_unthreaded_anchor(
        pool,
        owner,
        &id.to_string(),
        CreateUnthreadedAnchorRequest::Pdf(CreateUnthreadedPdfAnchorRequest::Highlight(
            PdfHighlightAnchorRequest {
                uuid: Some(anchor),
                page: 1,
                red: 255,
                green: 230,
                blue: 0,
                alpha: 0.4,
                highlight_type: shared_types::annotations::HighlightType::Highlight,
                text: "a passage".to_owned(),
                page_viewport_width: 612.0,
                page_viewport_height: 792.0,
                highlight_rects: vec![PdfHighlightRectAnchorRequest {
                    top: 100.0,
                    left: 72.0,
                    width: 200.0,
                    height: 14.0,
                }],
            },
        )),
    )
    .await?;
    Ok(anchor)
}

/// Whether highlight `anchor` is still saved, with its rectangles.
pub async fn highlight_saved(pool: &PgPool, anchor: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (SELECT 1 FROM "PdfHighlightAnchor" WHERE uuid = $1)
           AND EXISTS (SELECT 1 FROM "PdfHighlightRect" WHERE "pdfHighlightAnchorId" = $1)
           AS "saved!"
        "#,
        anchor,
    )
    .fetch_one(pool)
    .await
}

/// Restore document `id` from its owner's trash, as their restore does.
pub async fn restore(pool: &PgPool, id: Uuid) -> anyhow::Result<()> {
    macro_db_client::document::revert_delete::revert_delete_document(pool, &id.to_string(), None)
        .await
}
