//! Adapters for the missing document repair, also used by the live path to
//! queue the full index of a document it finds missing: the live documents,
//! the documents index, and the search event queue.

use std::{collections::HashSet, str::FromStr, sync::Arc};

use opensearch_client::OpensearchClient;
use rootcause::{Report, report};
use shared_types::document::{BackfillSearchDocumentInformation, FileType};
use sqlx::PgPool;

use crate::domain::{
    email_attachment_status::PageSize,
    missing_document_repair::{
        DocumentIndex, FullIndexQueue, LiveDocument, LiveDocuments, QueuedFullIndexes,
    },
};
use crate::outbound::source::full_index_message;

#[cfg(test)]
mod test;

/// Live documents with content, read in id order.
pub struct PgLiveDocuments {
    db: PgPool,
}

impl PgLiveDocuments {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
}

impl LiveDocuments for PgLiveDocuments {
    #[tracing::instrument(skip_all, fields(page_size = limit.get()), err(Debug))]
    async fn page_after(
        &self,
        after_document_id: Option<&str>,
        limit: PageSize,
    ) -> Result<Vec<LiveDocument>, Report> {
        let mut transaction = self.db.begin().await?;
        // A page walks the live documents' id index from the cursor; give up
        // well before a slow page holds the job.
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *transaction)
            .await?;
        // A document changed in the last few minutes may still be on its way
        // to the index; the next run looks at it again.
        let rows = sqlx::query!(
            r#"
            SELECT d.id, d."fileType" AS "file_type!"
            FROM "Document" d
            WHERE d."deletedAt" IS NULL
              AND d.id > $1
              AND d."fileType" IS NOT NULL
              AND d."contentState" = 'ready'
              AND d."updatedAt" < (now() AT TIME ZONE 'UTC') - interval '15 minutes'
            ORDER BY d.id
            LIMIT $2
            "#,
            after_document_id.unwrap_or_default(),
            i64::from(limit.get()),
        )
        .fetch_all(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(rows
            .into_iter()
            .map(|row| LiveDocument {
                id: row.id,
                file_type: row.file_type,
            })
            .collect())
    }
}

/// The documents index's parents.
pub struct OpenSearchDocumentIndex(pub Arc<OpensearchClient>);

impl DocumentIndex for OpenSearchDocumentIndex {
    async fn indexed(&self, document_ids: &[String]) -> Result<HashSet<String>, Report> {
        self.0
            .indexed_document_ids(document_ids)
            .await
            .map_err(|error| Report::new(error).into_dynamic())
    }
}

/// Queues full indexes on the search event queue as the documents backfill
/// does, so their work passes the backfill cap with every other backfill and
/// the replays of live events, never the live lanes.
pub struct SqsFullIndexQueue {
    db: PgPool,
    sqs: Arc<sqs_client::SQS>,
}

impl SqsFullIndexQueue {
    pub fn new(db: PgPool, sqs: Arc<sqs_client::SQS>) -> Self {
        Self { db, sqs }
    }
}

/// What a full index of each live document among `document_ids` reads:
/// its owner, file type and the version it is indexed from. A PDF is
/// indexed from the version it is served from, its first. A document
/// created in the last few minutes is left out: its first index may still
/// be on its way, and an edit that lands first finds it missing.
async fn documents_to_index(
    db: &PgPool,
    document_ids: &[String],
) -> Result<Vec<BackfillSearchDocumentInformation>, Report> {
    let mut transaction = db.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '10s'")
        .execute(&mut *transaction)
        .await?;
    let rows = sqlx::query!(
        r#"
        SELECT
            d.id AS document_id,
            d.owner,
            d."fileType" AS "file_type!",
            COALESCE(served.id, bom.id, latest.id) AS document_version_id
        FROM "Document" d
        LEFT JOIN LATERAL (
            SELECT i.id FROM "DocumentInstance" i
            WHERE i."documentId" = d.id AND d."fileType" = 'pdf'
            ORDER BY i."createdAt" ASC
            LIMIT 1
        ) served ON true
        LEFT JOIN LATERAL (
            SELECT b.id FROM "DocumentBom" b
            WHERE b."documentId" = d.id AND d."fileType" = 'docx'
            ORDER BY b."createdAt" DESC
            LIMIT 1
        ) bom ON true
        LEFT JOIN LATERAL (
            SELECT i.id FROM "DocumentInstance" i
            WHERE i."documentId" = d.id
              AND d."fileType" NOT IN ('pdf', 'docx')
            ORDER BY i."createdAt" DESC
            LIMIT 1
        ) latest ON true
        WHERE d.id = ANY($1)
          AND d."deletedAt" IS NULL
          AND d."fileType" IS NOT NULL
          AND d."createdAt" < (now() AT TIME ZONE 'UTC') - interval '15 minutes'
        "#,
        document_ids,
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            Some(BackfillSearchDocumentInformation {
                document_id: row.document_id,
                document_version_id: row.document_version_id?,
                owner: row.owner,
                file_type: FileType::from_str(&row.file_type).ok()?,
                updated_at: None,
            })
        })
        .collect())
}

impl FullIndexQueue for SqsFullIndexQueue {
    #[tracing::instrument(skip_all, fields(document_count = document_ids.len()), err(Debug))]
    async fn queue(&self, document_ids: &[String]) -> Result<QueuedFullIndexes, Report> {
        let documents = documents_to_index(&self.db, document_ids).await?;
        let skipped = document_ids.len() - documents.len();
        if documents.is_empty() {
            return Ok(QueuedFullIndexes {
                skipped,
                ..QueuedFullIndexes::default()
            });
        }
        let messages = documents
            .iter()
            .map(|document| full_index_message(document, None))
            .collect::<Vec<_>>();
        let sent = messages.len();
        let unqueued = self
            .sqs
            .bulk_send_message_to_search_event_queue(messages)
            .await
            .map_err(|error| report!("failed queueing full indexes: {error:#}"))?;
        Ok(QueuedFullIndexes {
            queued: sent - unqueued.len(),
            not_queued: unqueued.len(),
            skipped,
        })
    }
}
