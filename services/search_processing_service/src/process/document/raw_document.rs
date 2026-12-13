use std::str::FromStr;

use anyhow::Context;
use chrono::Utc;
use document_sub_type::DocumentSubType;
use lexical_client::types::MarkdownParseResult;
use macro_db_client::document::get_document_version_id;
use model_owner::Owner;
use opensearch_client::{
    OpensearchClient, date_format::EpochMillis, upsert::document::UpsertDocumentArgs,
};
use properties_outbound::entity_properties_get_query::get_entity_properties_for_index;
use properties_types::EntityType;
use s3_key::{
    CONVERTED_DOCUMENT_FILE_NAME, build_cloud_storage_bucket_document_key,
    build_docx_to_pdf_converted_document_key,
};
use search_types::unified::is_searchable_file_type;
use shared_types::document::{DocumentMetadata, FileType};

#[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
use crate::parsers::pdf::parse_pdf_pages;
use crate::{
    parsers::{
        ai::parse_ai_text, fig::parse_fig_pages, markdown::parse_markdown_legacy,
        psd::parse_psd_text, text::decode_text,
    },
    process::document::document_info::{DocumentInfo, IndexableDocument, get_document_info},
    process::properties::to_indexed_properties,
};

use super::{RepairTrigger, SearchExtractorMessage};
use crate::outbound::live_word::LiveWordReader;
use documents_core::word_blocks::LiveWordBlocks;
use tracing::field::Empty;

/// The node id of the one chunk a Photoshop or Illustrator document indexes
/// as, fixed so that a new version replaces it.
const DESIGN_TEXT_NODE_ID: &str = "0";
/// The node id of the one chunk a text or code file indexes as, fixed so that
/// a new version replaces it and two reindexes running at once keep each
/// other's chunk.
const TEXT_FILE_NODE_ID: &str = "0";

/// Where a hit in a Word document points, as its chunk's `node_id`. Indexed
/// from the converted PDF, a chunk is a page (`"3"`); indexed from the live
/// copy, it starts at a block (`"block:12"`). Block ids are short decimal
/// strings too, hence the prefix. The web decodes it in one place
/// (`decodeDocxSearchNode`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DocxNodeId {
    /// A 0-based page of the converted PDF (indexed only where PDFs are read).
    #[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
    Page(usize),
    /// The id of the first paragraph of a chunk of the live document.
    Block(String),
}

impl std::fmt::Display for DocxNodeId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            #[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
            Self::Page(page) => write!(formatter, "{page}"),
            Self::Block(id) => write!(formatter, "block:{id}"),
        }
    }
}

/// About how much text one chunk of a live Word document holds: whole
/// paragraphs are added until a chunk reaches it.
const LIVE_WORD_CHUNK_CHARS: usize = 2000;

/// A live Word document's paragraphs as search chunks: consecutive
/// paragraphs, each chunk keyed by its first paragraph's block.
pub(crate) fn live_word_chunks(blocks: &LiveWordBlocks) -> Vec<(DocxNodeId, String)> {
    let mut chunks: Vec<(DocxNodeId, String)> = Vec::new();
    for block in blocks
        .blocks
        .iter()
        .filter(|block| !block.text.trim().is_empty())
    {
        match chunks.last_mut() {
            Some((_, text)) if text.chars().count() < LIVE_WORD_CHUNK_CHARS => {
                text.push('\n');
                text.push_str(&block.text);
            }
            _ => chunks.push((DocxNodeId::Block(block.id.clone()), block.text.clone())),
        }
    }
    chunks
}

async fn upsert_document(
    opensearch_client: &OpensearchClient,
    search_extractor_message: &SearchExtractorMessage,
    upserts: Vec<UpsertDocumentArgs>,
) -> anyhow::Result<()> {
    let index_override = search_extractor_message.index_override.as_deref();

    if let Err(error) = opensearch_client
        .bulk_upsert_documents(&upserts, index_override)
        .await
    {
        tracing::error!(error = %error, "bulk upsert failed");

        // delete document that failed to upsert
        if let Err(delete_error) = opensearch_client
            .delete_document(&search_extractor_message.document_id, index_override)
            .await
        {
            // The upsert's error decides how the attempt is retried.
            tracing::warn!(error = %delete_error, "failed to delete document for failed bulk upsert");
        }

        return Err(error).context("failed to upsert documents");
    }

    // Delete the existing nodes the new ones did not replace, for every file
    // type: a design's removed pages, a shortened PDF's later pages, and the
    // previous chunks of a text file, whose chunk ids change on every reindex.
    let node_ids: Vec<&str> = upserts
        .iter()
        .map(|upsert| upsert.node_id.as_str())
        .collect();
    opensearch_client
        .delete_stale_document_chunks(
            &search_extractor_message.document_id,
            &node_ids,
            index_override,
        )
        .await
        .context("unable to delete stale search results")?;

    tracing::trace!("upserted document");

    Ok(())
}

/// Properties are keyed under the task entity type for tasks, otherwise the
/// document entity type.
fn properties_entity_type(sub_type: Option<&str>) -> EntityType {
    sub_type
        .and_then(|s| s.parse::<DocumentSubType>().ok())
        .map(EntityType::from)
        .unwrap_or(EntityType::Document)
}

/// Fetch the entity's indexed properties and attach them to every chunk upsert
/// (parent metadata is denormalized identically across chunks).
///
/// A full index overwrites the parent doc, so an *empty* `properties` clears
/// previously-indexed values — the deliberate "omit == remove" behavior used
/// for `sub_type`. That is correct when the entity genuinely has no
/// properties, but a fetch *failure* must not be mistaken for "empty": we
/// propagate the error so the doc isn't overwritten and the message is retried
/// (mirroring the partial-update path).
async fn attach_indexed_properties(
    db: &sqlx::Pool<sqlx::Postgres>,
    document_id: &str,
    sub_type: Option<&str>,
    upserts: &mut [UpsertDocumentArgs],
) -> anyhow::Result<()> {
    if upserts.is_empty() {
        return Ok(());
    }
    let properties =
        get_entity_properties_for_index(db, document_id, properties_entity_type(sub_type))
            .await
            .context("failed to fetch properties for search index")?;
    if properties.is_empty() {
        return Ok(());
    }
    let indexed = to_indexed_properties(properties);
    for upsert in upserts.iter_mut() {
        upsert.properties = indexed.clone();
    }
    Ok(())
}

/// Builds the parent-only upsert for a file type with no indexable content.
/// Returns `None` when the document has no file type.
fn generate_parent_only_upsert(
    document_info: DocumentMetadata,
    is_email_attachment: bool,
) -> anyhow::Result<Option<UpsertDocumentArgs>> {
    let Some(file_type) = document_info.file_type else {
        return Ok(None);
    };
    Ok(Some(UpsertDocumentArgs {
        document_id: document_info.document_id,
        node_id: String::new(),
        raw_content: None,
        document_name: document_info.document_name,
        content: String::new(),
        owner_id: document_info.owner.to_string(),
        file_type,
        updated_at_millis: EpochMillis::new(Utc::now().timestamp_millis())?,
        sub_type: document_info.sub_type.map(|st| st.to_string()),
        properties: vec![],
        is_email_attachment,
    }))
}

/// Writes a document's chunks, or, when its content holds no text to index,
/// drops its old chunks and indexes it by name only, like a canvas: it stays
/// findable by name, and its next edit finds a parent instead of repairing it
/// again.
async fn upsert_document_or_name(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    search_extractor_message: &SearchExtractorMessage,
    upserts: Vec<UpsertDocumentArgs>,
) -> anyhow::Result<()> {
    let nothing_to_index = upserts.is_empty();
    upsert_document(opensearch_client, search_extractor_message, upserts).await?;
    if nothing_to_index {
        tracing::debug!("no text to index, indexing by name only");
        update_search_with_parent_only_document(opensearch_client, db, search_extractor_message)
            .await?;
    }
    Ok(())
}

/// Indexes a name-only parent doc (no content chunks) for file types whose
/// content isn't searchable, and for documents with no text to index, so the document stays findable by name and
/// filterable by its indexed properties.
async fn update_search_with_parent_only_document(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    search_extractor_message: &SearchExtractorMessage,
) -> anyhow::Result<()> {
    let IndexableDocument {
        metadata: document_info,
        is_email_attachment,
    } = match get_document_info(db, search_extractor_message)
        .await
        .context("failed to get document info")?
    {
        DocumentInfo::Active(info) => *info,
        DocumentInfo::Removable => {
            tracing::trace!("document is deleted or missing, removing from search index");
            opensearch_client
                .delete_document(
                    &search_extractor_message.document_id,
                    search_extractor_message.index_override.as_deref(),
                )
                .await
                .context("failed to delete document from search index")?;
            return Ok(());
        }
        DocumentInfo::Skip => {
            tracing::trace!("no document info returned");
            return Ok(());
        }
    };

    let Some(args) = generate_parent_only_upsert(document_info, is_email_attachment)? else {
        tracing::debug!("file type is none");
        return Ok(());
    };

    let sub_type = args.sub_type.clone();
    let mut upserts = vec![args];
    attach_indexed_properties(
        db,
        &search_extractor_message.document_id,
        sub_type.as_deref(),
        &mut upserts,
    )
    .await?;

    opensearch_client
        .upsert_parent_document(
            &upserts[0],
            search_extractor_message.index_override.as_deref(),
        )
        .await
        .context("unable to upsert parent-only document in opensearch")?;

    Ok(())
}

fn should_index_parent_only(file_type: &FileType) -> bool {
    matches!(file_type, FileType::Canvas) || !is_searchable_file_type(file_type)
}

/// The searchable text of a Photoshop or Illustrator document. Decoding is
/// CPU work, so it runs off the async workers; the engine failing on a
/// damaged file is a read error like any other.
async fn read_design_text(file_type: FileType, content: Vec<u8>) -> anyhow::Result<String> {
    let parse: fn(&[u8]) -> anyhow::Result<String> = match file_type {
        FileType::Ai => parse_ai_text,
        FileType::Psd | FileType::Psb => parse_psd_text,
        other => anyhow::bail!("{other} files are not read as designs"),
    };
    tokio::task::spawn_blocking(move || parse(&content))
        .await
        .unwrap_or_else(|e| Err(anyhow::anyhow!("the design engine failed: {e}")))
}

#[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
static PDFIUM_GATE: std::sync::LazyLock<std::sync::Arc<tokio::sync::Semaphore>> =
    std::sync::LazyLock::new(|| std::sync::Arc::new(tokio::sync::Semaphore::new(1)));

/// Parses a PDF on Tokio's blocking pool behind a single-permit async gate.
///
/// `pdfium-render` serializes calls behind an internal blocking mutex; gating
/// entry asynchronously ensures at most one blocking thread enters PDFium at a
/// time so queued parses cancel cleanly at shutdown or timeout instead of
/// piling up behind the mutex.
#[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
async fn parse_pdf_pages_offloaded(content: Vec<u8>) -> anyhow::Result<Option<Vec<String>>> {
    let permit = std::sync::Arc::clone(&PDFIUM_GATE)
        .acquire_owned()
        .await
        .context("pdf parser gate closed")?;
    let span = tracing::Span::current();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        span.in_scope(|| parse_pdf_pages(content))
    })
    .await
    .context("the pdf parser failed")?
    .context("unable to parse pdf")
}

/// Indexes a file its parser cannot read (a password-protected or damaged
/// PDF, a design that is old, damaged, or too large to decode here, or a
/// text file whose bytes are binary or in an unrecognized encoding) by
/// name only, dropping the text an earlier version left, so it stays
/// findable. Reading it again would fail the same way, so this is not an
/// error to retry.
async fn update_search_with_unreadable_file(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    search_extractor_message: &SearchExtractorMessage,
) -> anyhow::Result<()> {
    opensearch_client
        .delete_document(
            &search_extractor_message.document_id,
            search_extractor_message.index_override.as_deref(),
        )
        .await
        .context("unable to delete existing search results")?;
    update_search_with_parent_only_document(opensearch_client, db, search_extractor_message).await
}

/// The version whose stored content search indexes. A PDF is served from its
/// first version, and a save adds a version without rewriting that file, so
/// text read from any other version (a message delivered out of order, or the
/// bytes of an API save) is not what the document shows. A DOCX is indexed
/// from its converted PDF, which each conversion overwrites in place. Every
/// other file is indexed at its latest version.
async fn indexed_version_id(
    db: &sqlx::Pool<sqlx::Postgres>,
    search_extractor_message: &SearchExtractorMessage,
    latest_version_id: i64,
) -> anyhow::Result<String> {
    if !matches!(
        search_extractor_message.file_type,
        FileType::Pdf | FileType::Docx
    ) {
        return Ok(latest_version_id.to_string());
    }
    let message_version_id = search_extractor_message
        .document_version_id
        .as_deref()
        .context("expected document version id to be provided for pdf/docx")?;
    if message_version_id == CONVERTED_DOCUMENT_FILE_NAME {
        return Ok(CONVERTED_DOCUMENT_FILE_NAME.to_string());
    }
    let (served_version_id, _) = get_document_version_id(db, &search_extractor_message.document_id)
        .await
        .context("failed to get the served document version")?;
    Ok(served_version_id.to_string())
}

/// The S3 key of the content to index, or `None` when the message names a
/// version other than the indexed one. Content is stored under the
/// document's owner; sync messages carry no `user_id`.
fn raw_document_key(
    owner: &Owner,
    search_extractor_message: &SearchExtractorMessage,
    document_version_id: &str,
) -> Option<String> {
    let document_id = &search_extractor_message.document_id;
    if document_version_id == CONVERTED_DOCUMENT_FILE_NAME {
        return Some(build_docx_to_pdf_converted_document_key(owner, document_id));
    }
    match search_extractor_message.document_version_id.as_deref() {
        Some(msg_version_id) if msg_version_id != document_version_id => None,
        _ => Some(build_cloud_storage_bucket_document_key(
            owner,
            document_id,
            document_version_id,
        )),
    }
}

/// A PDF's new version names a version search does not index. When the PDF
/// has no parent in the index its first index never landed, and this event is
/// the last that would add it, so the version it is served from is indexed in
/// its place. A failed repair is logged, never the event's failure: the event
/// itself changes nothing, and the missing-documents backfill finds the rest.
#[tracing::instrument(
    name = "search.document_repair",
    skip_all,
    fields(
        document_id = %search_extractor_message.document_id,
        trigger = <&'static str>::from(RepairTrigger::NewPdfVersion),
        outcome = Empty,
    )
)]
async fn repair_unindexed_pdf(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    s3_client: &s3_client::S3,
    document_storage_bucket: &str,
    live_word: &LiveWordReader,
    search_extractor_message: &SearchExtractorMessage,
    served_version_id: &str,
) {
    let span = tracing::Span::current();
    let document_id = &search_extractor_message.document_id;
    match opensearch_client
        .indexed_document_ids(std::slice::from_ref(document_id))
        .await
    {
        Ok(indexed) if indexed.contains(document_id) => {
            span.record("outcome", "already_indexed");
            return;
        }
        Ok(_) => {}
        Err(error) => {
            span.record("outcome", "presence_read_failed");
            tracing::warn!(?error, "could not read whether the PDF is indexed");
            return;
        }
    }
    let served = SearchExtractorMessage {
        user_id: search_extractor_message.user_id.clone(),
        document_id: document_id.clone(),
        file_type: search_extractor_message.file_type,
        document_version_id: Some(served_version_id.to_owned()),
        index_override: search_extractor_message.index_override.clone(),
    };
    let indexed = Box::pin(update_search_with_raw_document(
        opensearch_client,
        db,
        s3_client,
        document_storage_bucket,
        live_word,
        &served,
    ))
    .await;
    match indexed {
        Ok(()) => {
            span.record("outcome", "indexed_served_version");
        }
        Err(error) => {
            span.record("outcome", "index_failed");
            tracing::warn!(?error, "could not index the PDF's served version");
        }
    }
}

/// Processes a message for a standard document and reads the updated contents from s3 and updates
/// the document in opensearch.
pub async fn update_search_with_raw_document(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    s3_client: &s3_client::S3,
    document_storage_bucket: &str,
    live_word: &LiveWordReader,
    search_extractor_message: &SearchExtractorMessage,
) -> anyhow::Result<()> {
    index_stored_document(
        opensearch_client,
        db,
        s3_client,
        document_storage_bucket,
        live_word,
        search_extractor_message,
        MissingFile::IndexByName,
    )
    .await
}

/// What a full index does when the document's stored file is gone.
enum MissingFile {
    /// Index the document by name.
    IndexByName,
    /// Fail with this error: the stored file was only a fallback after it.
    Fail(anyhow::Error),
}

#[tracing::instrument(name = "update_search_with_raw_document", skip(opensearch_client, db, s3_client, document_storage_bucket, live_word, search_extractor_message, missing_file), fields(document_id=search_extractor_message.document_id, file_type=?search_extractor_message.file_type, outcome = Empty))]
async fn index_stored_document(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    s3_client: &s3_client::S3,
    document_storage_bucket: &str,
    live_word: &LiveWordReader,
    search_extractor_message: &SearchExtractorMessage,
    missing_file: MissingFile,
) -> anyhow::Result<()> {
    if should_index_parent_only(&search_extractor_message.file_type) {
        return update_search_with_parent_only_document(
            opensearch_client,
            db,
            search_extractor_message,
        )
        .await;
    }

    // This ensures we only process the latest version
    let IndexableDocument {
        metadata: document_info,
        is_email_attachment,
    } = match get_document_info(db, search_extractor_message)
        .await
        .context("failed to get document info")?
    {
        DocumentInfo::Active(info) => *info,
        DocumentInfo::Removable => {
            tracing::trace!("document is deleted or missing, removing from search index");
            opensearch_client
                .delete_document(
                    &search_extractor_message.document_id,
                    search_extractor_message.index_override.as_deref(),
                )
                .await
                .context("failed to delete document from search index")?;
            return Ok(());
        }
        DocumentInfo::Skip => {
            tracing::trace!("no document info returned");
            return Ok(());
        }
    };

    // A Word document edited in Macro is indexed from its live copy, whatever
    // the message: a late conversion must not put the upload's pages back.
    // DSS answers via `office_runtime` whenever the document has a live room.
    if search_extractor_message.file_type == FileType::Docx
        && let Some(blocks) = live_word
            .blocks(&search_extractor_message.document_id)
            .await?
    {
        return upsert_live_word(
            opensearch_client,
            db,
            search_extractor_message,
            document_info,
            is_email_attachment,
            &blocks,
        )
        .await;
    }

    let document_name = document_info.document_name;
    let owner_id = document_info.owner.to_string();
    let sub_type = document_info.sub_type.map(|st| st.to_string());

    // TODO: this is hacky, update the search event message to use the correctly serialized
    // document key parts from the s3_key crate
    let document_version_id = indexed_version_id(
        db,
        search_extractor_message,
        document_info.document_version_id,
    )
    .await?;

    if document_info.file_type.is_none() {
        tracing::debug!("file type is none");
        return Ok(());
    }

    let file_type = FileType::from_str(
        document_info
            .file_type
            .context("expected a file type")?
            .as_str(),
    )?;

    let Some(key) = raw_document_key(
        &document_info.owner,
        search_extractor_message,
        &document_version_id,
    ) else {
        tracing::debug!(
            msg_version_id = ?search_extractor_message.document_version_id,
            document_version_id,
            "message names a version search does not index, skipping"
        );
        if file_type == FileType::Pdf {
            repair_unindexed_pdf(
                opensearch_client,
                db,
                s3_client,
                document_storage_bucket,
                live_word,
                search_extractor_message,
                &document_version_id,
            )
            .await;
        }
        return Ok(());
    };

    // A document whose stored file is gone (a Word document whose conversion
    // never wrote its PDF) is indexed by name, as the app lists it: a retry
    // cannot bring the file back, so failing would only dead-letter it. Its
    // chunks stay, as for an empty file.
    let Some(content) = s3_client
        .get_if_present(document_storage_bucket, &key)
        .await
        .context("unable to get file")?
    else {
        tracing::Span::current().record("outcome", "file_missing");
        if let MissingFile::Fail(error) = missing_file {
            return Err(error);
        }
        tracing::warn!(
            document_id = %search_extractor_message.document_id,
            "the stored file is missing, indexing the document by name only"
        );
        return update_search_with_parent_only_document(
            opensearch_client,
            db,
            search_extractor_message,
        )
        .await;
    };

    // Handle empty content for things like new markdown/canvas files: index
    // the document by name only, so it is findable and its next edit finds a
    // parent. Its chunks stay: the body of a document edited in the app lives
    // in the sync service, not in this file.
    if content.is_empty() {
        tracing::debug!("empty content, indexing by name only");
        return update_search_with_parent_only_document(
            opensearch_client,
            db,
            search_extractor_message,
        )
        .await;
    }

    tracing::trace!("got raw file content");

    let updated_at_millis = EpochMillis::new(Utc::now().timestamp_millis())?;

    let mut upserts: Vec<UpsertDocumentArgs> = match file_type {
        FileType::Pdf | FileType::Docx => {
            #[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
            {
                let Some(pages_content) = parse_pdf_pages_offloaded(content).await? else {
                    return update_search_with_unreadable_file(
                        opensearch_client,
                        db,
                        search_extractor_message,
                    )
                    .await;
                };
                pages_content
                    .iter()
                    .enumerate()
                    .map(|(i, page_content)| UpsertDocumentArgs {
                        document_id: search_extractor_message.document_id.clone(),
                        // A page; a Word hit's node id reads the same.
                        node_id: DocxNodeId::Page(i).to_string(),
                        raw_content: None,
                        document_name: document_name.clone(),
                        content: page_content.clone(),
                        owner_id: owner_id.clone(),
                        file_type: file_type.to_string(),
                        updated_at_millis,
                        sub_type: sub_type.clone(),
                        properties: vec![],
                        is_email_attachment,
                    })
                    .collect()
            }
            #[cfg(not(all(feature = "pdf", not(feature = "no_pdf"))))]
            {
                let _ = content;
                tracing::debug!("pdf/docx indexing skipped: pdf feature disabled");
                // Writing nothing here would make the stale-chunk cleanup
                // delete the chunks a build that parses PDFs wrote.
                return Ok(());
            }
        }
        FileType::Fig => {
            // Decoding a design is CPU work.
            let pages = tokio::task::spawn_blocking(move || parse_fig_pages(&content))
                .await
                .context("decoding the design")?
                .context("unable to parse the design")?;
            pages
                .into_iter()
                .map(|page| UpsertDocumentArgs {
                    document_id: search_extractor_message.document_id.clone(),
                    // The page's node id, so a page keeps its chunk.
                    node_id: page.node_id,
                    raw_content: None,
                    document_name: document_name.clone(),
                    content: page.content,
                    owner_id: owner_id.clone(),
                    file_type: file_type.to_string(),
                    updated_at_millis,
                    sub_type: sub_type.clone(),
                    properties: vec![],
                    is_email_attachment,
                })
                .collect()
        }
        FileType::Psd | FileType::Psb | FileType::Ai => {
            match read_design_text(file_type, content).await {
                Ok(text) if !text.trim().is_empty() => vec![UpsertDocumentArgs {
                    document_id: search_extractor_message.document_id.clone(),
                    node_id: DESIGN_TEXT_NODE_ID.to_string(),
                    raw_content: None,
                    document_name,
                    content: text,
                    owner_id,
                    file_type: file_type.to_string(),
                    updated_at_millis,
                    sub_type: sub_type.clone(),
                    properties: vec![],
                    is_email_attachment,
                }],
                read => {
                    if let Err(error) = &read {
                        tracing::warn!(error = ?error, "indexing an unreadable design by name only");
                    }
                    return update_search_with_unreadable_file(
                        opensearch_client,
                        db,
                        search_extractor_message,
                    )
                    .await;
                }
            }
        }
        FileType::Md => {
            // NOTE: this is legacy now. MD parsing mainly happens through sync service via
            // LexicalClient
            tracing::trace!("markdown parsing from DSS is deprecated");
            let Some(content) = decode_text(content, file_type) else {
                tracing::warn!("indexing markdown that is not text by name only");
                return update_search_with_unreadable_file(
                    opensearch_client,
                    db,
                    search_extractor_message,
                )
                .await;
            };
            let result = parse_markdown_legacy(&content).context("unable to parse markdown")?;
            result
                .into_iter()
                .map(|result| UpsertDocumentArgs {
                    document_id: search_extractor_message.document_id.clone(),
                    node_id: result.node_id,
                    raw_content: Some(result.raw_content),
                    document_name: document_name.clone(),
                    content: result.content,
                    owner_id: owner_id.clone(),
                    file_type: file_type.to_string(),
                    updated_at_millis,
                    sub_type: sub_type.clone(),
                    properties: vec![],
                    is_email_attachment,
                })
                .collect::<Vec<UpsertDocumentArgs>>()
        }
        file_type => {
            let Some(content) = decode_text(content, file_type) else {
                tracing::warn!("indexing a file that is not text by name only");
                return update_search_with_unreadable_file(
                    opensearch_client,
                    db,
                    search_extractor_message,
                )
                .await;
            };
            if content.is_empty() {
                vec![]
            } else {
                vec![UpsertDocumentArgs {
                    document_id: search_extractor_message.document_id.clone(),
                    node_id: TEXT_FILE_NODE_ID.to_string(),
                    raw_content: None,
                    document_name,
                    content: content.clone(),
                    owner_id,
                    file_type: file_type.to_string(),
                    updated_at_millis,
                    sub_type: sub_type.clone(),
                    properties: vec![],
                    is_email_attachment,
                }]
            }
        }
    };

    attach_indexed_properties(
        db,
        &search_extractor_message.document_id,
        sub_type.as_deref(),
        &mut upserts,
    )
    .await?;

    upsert_document_or_name(opensearch_client, db, search_extractor_message, upserts).await
}

/// Index a Word document from its live copy when DSS serves one; otherwise
/// leave its index as it is.
async fn update_search_with_live_word(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    live_word: &LiveWordReader,
    search_extractor_message: &SearchExtractorMessage,
) -> anyhow::Result<()> {
    let IndexableDocument {
        metadata: document_info,
        is_email_attachment,
    } = match get_document_info(db, search_extractor_message)
        .await
        .context("failed to get document info")?
    {
        DocumentInfo::Active(info) => *info,
        DocumentInfo::Removable => {
            opensearch_client
                .delete_document(
                    &search_extractor_message.document_id,
                    search_extractor_message.index_override.as_deref(),
                )
                .await
                .context("failed to delete document from search index")?;
            return Ok(());
        }
        DocumentInfo::Skip => return Ok(()),
    };
    let Some(blocks) = live_word
        .blocks(&search_extractor_message.document_id)
        .await?
    else {
        tracing::debug!("no live Word copy to index; the converted PDF stays indexed");
        return Ok(());
    };
    upsert_live_word(
        opensearch_client,
        db,
        search_extractor_message,
        document_info,
        is_email_attachment,
        &blocks,
    )
    .await
}

/// Index a Word document's live paragraphs. The stale-chunk cleanup removes
/// the converted PDF's page chunks it replaces.
#[tracing::instrument(
    name = "search.docx_live",
    skip_all,
    fields(document_id = %search_extractor_message.document_id, paragraphs = blocks.blocks.len(), chunks),
    err
)]
async fn upsert_live_word(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    search_extractor_message: &SearchExtractorMessage,
    document_info: DocumentMetadata,
    is_email_attachment: bool,
    blocks: &LiveWordBlocks,
) -> anyhow::Result<()> {
    let updated_at_millis = EpochMillis::new(Utc::now().timestamp_millis())?;
    let owner_id = document_info.owner.to_string();
    let sub_type = document_info.sub_type.map(|st| st.to_string());
    let chunks = live_word_chunks(blocks);
    tracing::Span::current().record("chunks", chunks.len());
    let upserts = chunks
        .into_iter()
        .map(|(node_id, content)| UpsertDocumentArgs {
            document_id: search_extractor_message.document_id.clone(),
            node_id: node_id.to_string(),
            raw_content: None,
            document_name: document_info.document_name.clone(),
            content,
            owner_id: owner_id.clone(),
            file_type: FileType::Docx.to_string(),
            updated_at_millis,
            sub_type: sub_type.clone(),
            properties: vec![],
            is_email_attachment,
        })
        .collect::<Vec<_>>();
    // Every upsert rewrites the parent, properties included.
    let mut upserts = upserts;
    attach_indexed_properties(
        db,
        &search_extractor_message.document_id,
        sub_type.as_deref(),
        &mut upserts,
    )
    .await?;
    upsert_document_or_name(opensearch_client, db, search_extractor_message, upserts).await
}

fn generate_upserts(
    document_info: DocumentMetadata,
    markdown_result: Vec<MarkdownParseResult>,
    is_email_attachment: bool,
) -> anyhow::Result<Vec<UpsertDocumentArgs>> {
    let result = markdown_result;
    let updated_at_millis = EpochMillis::new(Utc::now().timestamp_millis())?;
    let file_type = FileType::from_str(
        document_info
            .file_type
            .context("expected a file type")?
            .as_str(),
    )?;
    let document_name = document_info.document_name;
    let sub_type = document_info.sub_type.map(|st| st.to_string());

    let upserts = result
        .into_iter()
        .map(|result| UpsertDocumentArgs {
            document_id: document_info.document_id.clone(),
            node_id: result.node_id,
            raw_content: Some(result.raw_content),
            document_name: document_name.clone(),
            content: result.content,
            owner_id: document_info.owner.to_string(),
            file_type: file_type.to_string(),
            updated_at_millis,
            sub_type: sub_type.clone(),
            properties: vec![],
            is_email_attachment,
        })
        .collect::<Vec<UpsertDocumentArgs>>();

    Ok(upserts)
}

/// Processes a message for a standard document and reads the updated contents from sync service and updates
/// the document in opensearch.
#[tracing::instrument(skip(opensearch_client, search_extractor_message, db, s3_client, document_storage_bucket, lexical_client, live_word), fields(document_id=search_extractor_message.document_id, file_type=?search_extractor_message.file_type))]
pub async fn update_search_with_sync_document(
    opensearch_client: &OpensearchClient,
    db: &sqlx::Pool<sqlx::Postgres>,
    s3_client: &s3_client::S3,
    document_storage_bucket: &str,
    lexical_client: &lexical_client::LexicalClient,
    live_word: &LiveWordReader,
    search_extractor_message: &SearchExtractorMessage,
) -> anyhow::Result<()> {
    match search_extractor_message.file_type.macro_app_path() {
        model_file_type::FileAssociation::Md(_) => {}
        // A Word document's room changed: index its live copy when DSS
        // serves one. Otherwise (flag off, room never seeded) the converted
        // PDF stays indexed, as before; turning the flag off takes effect
        // at the document's next reindex.
        model_file_type::FileAssociation::Write(_) => {
            return update_search_with_live_word(
                opensearch_client,
                db,
                live_word,
                search_extractor_message,
            )
            .await;
        }
        _ => {
            tracing::warn!("unsupported file type");
            return Ok(());
        }
    }

    let IndexableDocument {
        metadata: document_info,
        is_email_attachment,
    } = match get_document_info(db, search_extractor_message)
        .await
        .context("failed to get document info")?
    {
        DocumentInfo::Active(info) => *info,
        DocumentInfo::Removable => {
            tracing::trace!("document is deleted or missing, removing from search index");
            opensearch_client
                .delete_document(
                    &search_extractor_message.document_id,
                    search_extractor_message.index_override.as_deref(),
                )
                .await
                .context("failed to delete document from search index")?;
            return Ok(());
        }
        DocumentInfo::Skip => {
            tracing::trace!("no document info returned");
            return Ok(());
        }
    };

    let document_id = &search_extractor_message.document_id;
    let result = match lexical_client.parse_markdown(document_id).await {
        Ok(result) => result,
        Err(e) => {
            let missing_file = if sync_holds_no_copy(&e) {
                tracing::info!(
                    "the sync service holds no copy of the document; indexing its stored content"
                );
                MissingFile::IndexByName
            } else if search_extractor_message.index_override.is_some() {
                // A rebuild into a new index would leave the document out of
                // it, which is worse than content that may be older.
                tracing::warn!(error=?e, "failed to parse markdown with lexical; indexing the stored content into the rebuild");
                // Without a stored file the parse is retried, not written
                // into the rebuild by name.
                MissingFile::Fail(e.context("failed to parse markdown with lexical"))
            } else {
                // The stored content can be older than the edit being
                // indexed, so a failed parse fails the event instead.
                return Err(e.context("failed to parse markdown with lexical"));
            };
            // call DSS as fallback if lexical/sync service fails
            index_stored_document(
                opensearch_client,
                db,
                s3_client,
                document_storage_bucket,
                live_word,
                search_extractor_message,
                missing_file,
            )
            .await?;
            return Ok(());
        }
    };

    let sub_type = document_info.sub_type.as_ref().map(|st| st.to_string());
    let mut upserts = generate_upserts(document_info, result, is_email_attachment)
        .context("unable to generate upserts")?;

    attach_indexed_properties(db, document_id, sub_type.as_deref(), &mut upserts).await?;

    let chunk_count = upserts.len();
    upsert_document_or_name(opensearch_client, db, search_extractor_message, upserts).await?;
    tracing::info!(document_id = %document_id, chunk_count, "sync document indexed");

    Ok(())
}

/// Whether lexical answered that the sync service holds no copy of the
/// document.
fn sync_holds_no_copy(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<lexical_client::parse_markdown::UnexpectedResponse>()
        .is_some_and(lexical_client::parse_markdown::UnexpectedResponse::is_document_not_found)
}

#[cfg(test)]
mod test;
