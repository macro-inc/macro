use anyhow::Context;
use opensearch_client::{OpensearchClient, upsert::document::NameUpdate};
use sqs_client::search::document::SearchExtractorMessage;
use tracing::field::Empty;

use crate::domain::missing_document_repair::FullIndexQueue;

mod document_info;
mod raw_document;

pub async fn process_remove_message(
    opensearch_client: &OpensearchClient,
    document_id: &str,
) -> anyhow::Result<()> {
    opensearch_client.delete_document(document_id, None).await?;

    Ok(())
}

/// Why a document the index holds no record of is indexed whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum RepairTrigger {
    /// A rename found no parent to rename.
    Rename,
    /// A property edit found no parent to write the properties to.
    PropertyEdit,
    /// A PDF's new version, which search does not index, arrived for a PDF
    /// whose served version never reached the index.
    NewPdfVersion,
}

/// Queue a full index of a document an update found missing from the index,
/// on the search event queue the documents backfill uses. Its first index
/// never landed, and no later event would add it. A failed repair is logged,
/// never the failure of the event it rides on: that event's own work is done,
/// and the missing-documents backfill finds what the repair could not queue.
#[tracing::instrument(
    name = "search.document_repair",
    skip(queue),
    fields(trigger = <&'static str>::from(trigger), outcome = Empty)
)]
pub async fn queue_missing_document(
    queue: &impl FullIndexQueue,
    document_id: &str,
    trigger: RepairTrigger,
) {
    let span = tracing::Span::current();
    match queue.queue(&[document_id.to_owned()]).await {
        Ok(queued) if queued.not_queued > 0 => {
            span.record("outcome", "not_queued");
            tracing::warn!("the search event queue refused the full index of a missing document");
        }
        Ok(queued) if queued.queued > 0 => {
            span.record("outcome", "queued");
        }
        Ok(_) => {
            span.record("outcome", "skipped");
        }
        Err(error) => {
            span.record("outcome", "failed");
            tracing::warn!(
                ?error,
                "could not queue the full index of a missing document"
            );
        }
    }
}

/// Refresh the denormalized `document_name` on the parent doc after a rename.
/// The DB is the source of truth for the name, so it is fetched here rather
/// than carried on the message — this converges to the latest name even if
/// renames are processed out of order. A missing or soft-deleted document is a
/// no-op: the remove path owns deletions. A live document the index holds no
/// parent for is queued for a full index, which carries its name.
pub async fn process_update_name_message(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    full_index: &impl FullIndexQueue,
    document_id: &str,
) -> anyhow::Result<()> {
    let document = match macro_db_client::document::get_basic_document(db, document_id).await {
        Ok(document) => document,
        Err(sqlx::Error::RowNotFound) => {
            tracing::debug!(
                document_id,
                "document not found; skipping search name update"
            );
            return Ok(());
        }
        Err(e) => return Err(e).context("unable to get basic document for search name update"),
    };

    if document.deleted_at.is_some() {
        tracing::debug!(
            document_id,
            "document is deleted; skipping search name update"
        );
        return Ok(());
    }

    let update = opensearch_client
        .update_document_metadata(document_id, &document.document_name)
        .await
        .context("failed to update document name in search index")?;
    if update == NameUpdate::NotIndexed {
        queue_missing_document(full_index, document_id, RepairTrigger::Rename).await;
    }

    Ok(())
}

pub async fn process_extract_text_message(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    s3_client: &s3_client::S3,
    document_storage_bucket: &str,
    live_word: &crate::outbound::live_word::LiveWordReader,
    search_extractor_message: &SearchExtractorMessage,
) -> anyhow::Result<()> {
    raw_document::update_search_with_raw_document(
        opensearch_client,
        db,
        s3_client,
        document_storage_bucket,
        live_word,
        search_extractor_message,
    )
    .await
    .context(format!(
        "{} {:?} unable to update search with raw document",
        search_extractor_message.document_id, search_extractor_message.file_type
    ))?;

    Ok(())
}

pub async fn process_extract_sync_message(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    s3_client: &s3_client::S3,
    document_storage_bucket: &str,
    lexical_client: &lexical_client::LexicalClient,
    live_word: &crate::outbound::live_word::LiveWordReader,
    search_extractor_message: &SearchExtractorMessage,
) -> anyhow::Result<()> {
    raw_document::update_search_with_sync_document(
        opensearch_client,
        db,
        s3_client,
        document_storage_bucket,
        lexical_client,
        live_word,
        search_extractor_message,
    )
    .await
    .context(format!(
        "{} {:?} unable to update search with sync document",
        search_extractor_message.document_id, search_extractor_message.file_type
    ))?;

    Ok(())
}

/// Mark released documents as no longer email attachments. A refusal or a
/// failed item fails the attempt, so the event is retried like any other
/// action; the update is idempotent.
pub async fn process_release_email_attachments(
    opensearch_client: &OpensearchClient,
    document_ids: &[String],
) -> anyhow::Result<()> {
    let result = opensearch_client
        .bulk_update_email_attachment(document_ids, false)
        .await?;
    if !result.failed.is_empty() {
        anyhow::bail!(
            "{} of {} released documents failed to update",
            result.failed.len(),
            document_ids.len()
        );
    }
    Ok(())
}
