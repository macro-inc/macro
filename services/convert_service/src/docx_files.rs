//! The Word documents the docx backfill converts: every live uploaded DOCX a
//! page at a time, or the ones a caller names.

use model_owner::Owner;
use shared_types::document::DocumentMetadata;
use sqlx::types::chrono::{DateTime, Utc};

/// The most document ids one by-id read takes.
pub(crate) const MAX_DOCUMENT_IDS: usize = 100;

/// A DOCX with its latest bill of materials (the parts its upload was unzipped
/// into), as both reads select it.
struct DocxFileRow {
    document_id: String,
    appearance: Option<serde_json::Value>,
    owner: String,
    document_name: String,
    document_version_id: i64,
    file_type: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
    document_bom: Option<serde_json::Value>,
    project_id: Option<String>,
    project_name: Option<String>,
}

impl TryFrom<DocxFileRow> for DocumentMetadata {
    type Error = sqlx::Error;

    fn try_from(row: DocxFileRow) -> Result<Self, Self::Error> {
        Ok(DocumentMetadata {
            appearance: row
                .appearance
                .map(serde_json::from_value)
                .transpose()
                .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
            document_id: row.document_id,
            document_version_id: row.document_version_id,
            owner: Owner::from_principal_str(&row.owner)
                .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
            document_name: row.document_name,
            file_type: row.file_type,
            created_at: row.created_at,
            updated_at: row.updated_at,
            document_bom: row.document_bom,
            project_id: row.project_id,
            project_name: row.project_name,
            sha: None,
            branched_from_id: None,
            branched_from_version_id: None,
            document_family_id: None,
            modification_data: None,
            sub_type: None,
            deleted_at: None,
        })
    }
}

/// Gets all docx files
#[tracing::instrument(skip(db))]
pub(crate) async fn get_docx_files(
    db: &sqlx::PgPool,
    limit: i64,
    offset: i64,
) -> anyhow::Result<(Vec<DocumentMetadata>, i64)> {
    let count = sqlx::query!(
        r#"
        SELECT COUNT(*) as "count"
        FROM "Document" d
        WHERE d."fileType" = 'docx' AND d."deletedAt" IS NULL AND d.uploaded = true
        "#
    )
    .map(|row| row.count.unwrap_or(0))
    .fetch_one(db)
    .await?;

    if count == 0 {
        return Ok((vec![], 0));
    }

    let documents = sqlx::query_as!(
        DocxFileRow,
        r#"
        SELECT
            d.id as document_id,
                d.appearance,
            d.owner as owner,
            d.name as document_name,
            db.id as "document_version_id!",
            d."fileType" as "file_type?",
            d."createdAt"::timestamptz as created_at,
            d."updatedAt"::timestamptz as updated_at,
            db.bom_parts as "document_bom?",
            d."projectId" as "project_id?",
            p.name as "project_name?"
        FROM
            "Document" d
        LEFT JOIN LATERAL (
            SELECT
                b.id,
                (
                    SELECT
                        json_agg(
                            json_build_object(
                                'id', bp.id,
                                'sha', bp.sha,
                                'path', bp.path
                            )
                        )
                    FROM
                        "BomPart" bp
                    WHERE
                        bp."documentBomId" = b.id
                ) as bom_parts
            FROM
                "DocumentBom" b
            WHERE
                b."documentId" = d.id
            ORDER BY
                b."createdAt" DESC
            LIMIT 1

        ) db ON true
        LEFT JOIN LATERAL (
            SELECT
                p.name
            FROM "Project" p
            WHERE p.id = d."projectId"
        ) p ON d."projectId" IS NOT NULL
        WHERE d."fileType" = 'docx' AND d."deletedAt" IS NULL AND d.uploaded = true
        ORDER BY d."updatedAt" DESC
        LIMIT $1 OFFSET $2
    "#,
        limit,
        offset
    )
    .try_map(DocumentMetadata::try_from)
    .fetch_all(db)
    .await?;

    Ok((documents, count))
}

/// The named documents that are live, uploaded DOCX files with a bill of
/// materials, by id; the others are left out. Takes at most
/// [`MAX_DOCUMENT_IDS`] ids.
#[tracing::instrument(skip_all, fields(requested = document_ids.len()), err)]
pub(crate) async fn get_docx_files_by_ids(
    db: &sqlx::PgPool,
    document_ids: &[String],
) -> anyhow::Result<Vec<DocumentMetadata>> {
    anyhow::ensure!(
        document_ids.len() <= MAX_DOCUMENT_IDS,
        "at most {MAX_DOCUMENT_IDS} document ids, got {}",
        document_ids.len()
    );

    let documents = sqlx::query_as!(
        DocxFileRow,
        r#"
        SELECT
            d.id as document_id,
            d.appearance,
            d.owner as owner,
            d.name as document_name,
            db.id as "document_version_id!",
            d."fileType" as "file_type?",
            d."createdAt"::timestamptz as created_at,
            d."updatedAt"::timestamptz as updated_at,
            db.bom_parts as "document_bom?",
            d."projectId" as "project_id?",
            p.name as "project_name?"
        FROM
            "Document" d
        CROSS JOIN LATERAL (
            SELECT
                b.id,
                (
                    SELECT
                        json_agg(
                            json_build_object(
                                'id', bp.id,
                                'sha', bp.sha,
                                'path', bp.path
                            )
                        )
                    FROM
                        "BomPart" bp
                    WHERE
                        bp."documentBomId" = b.id
                ) as bom_parts
            FROM
                "DocumentBom" b
            WHERE
                b."documentId" = d.id
            ORDER BY
                b."createdAt" DESC
            LIMIT 1
        ) db
        LEFT JOIN LATERAL (
            SELECT
                p.name
            FROM "Project" p
            WHERE p.id = d."projectId"
        ) p ON d."projectId" IS NOT NULL
        WHERE d.id = ANY($1)
          AND d."fileType" = 'docx' AND d."deletedAt" IS NULL AND d.uploaded = true
        ORDER BY d.id
    "#,
        document_ids
    )
    .try_map(DocumentMetadata::try_from)
    .fetch_all(db)
    .await?;

    Ok(documents)
}

/// Marks a pending Word document as failed with `damaged` after its final
/// conversion attempt fails. Returns `true` when the row transitioned from
/// `pending` to `failed`, and `false` when it was already `ready`, already
/// `failed`, not a `.docx` document, or missing.
#[tracing::instrument(
    skip(db),
    fields(document_id = %document_id, marked = tracing::field::Empty),
    err
)]
pub(crate) async fn mark_pending_docx_damaged(
    db: &sqlx::PgPool,
    document_id: &str,
) -> anyhow::Result<bool> {
    // Bound lock and statement waits so a contended document row cannot stall
    // the worker past the queue's visibility timeout or skip the failure job
    // update.
    let mut tx = db.begin().await?;
    sqlx::query!("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *tx)
        .await?;
    sqlx::query!("SET LOCAL statement_timeout = '10s'")
        .execute(&mut *tx)
        .await?;

    let result = sqlx::query!(
        r#"
        UPDATE "Document"
        SET "uploaded" = false,
            "contentState" = 'failed',
            "contentLocation" = NULL,
            "contentFailure" = 'damaged',
            "updatedAt" = NOW()
        WHERE id = $1
          AND "contentState" = 'pending'
          AND "fileType" = 'docx'
        "#,
        document_id,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let marked = result.rows_affected() > 0;
    tracing::Span::current().record("marked", marked);
    Ok(marked)
}

#[cfg(test)]
mod test;
