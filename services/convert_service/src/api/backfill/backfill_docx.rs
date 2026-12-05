use std::{
    collections::{HashMap, HashSet},
    io::{Cursor, Write},
};

use anyhow::Context;
use axum::{
    Json,
    body::Bytes,
    extract::{self, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use futures::StreamExt;
use s3_key::{build_docx_to_pdf_converted_document_key, build_temp_docx_key};
use serde::{Deserialize, Serialize};
use shared_types::{
    convert::ConvertQueueMessage,
    document::{BomPart, BomPartWithContent, DocumentMetadata},
    request::pagination::{Pagination, PaginationQueryParams},
    response::ErrorResponse,
};
use utoipa::ToSchema;
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use crate::api::context::{ApiContext, AuthorizationService};
use crate::docx_files::{self, MAX_DOCUMENT_IDS};

/// The documents a backfill converts when it names them, instead of paging
/// over every DOCX.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(try_from = "DocxBackfillBody")]
pub(crate) struct DocxBackfillRequest {
    /// One to 100 document ids; a repeated id counts once.
    pub(crate) document_ids: Vec<String>,
}

#[derive(Deserialize)]
struct DocxBackfillBody {
    document_ids: Vec<String>,
}

impl TryFrom<DocxBackfillBody> for DocxBackfillRequest {
    type Error = String;

    fn try_from(body: DocxBackfillBody) -> Result<Self, Self::Error> {
        let mut seen = HashSet::new();
        let document_ids: Vec<String> = body
            .document_ids
            .into_iter()
            .filter(|id| seen.insert(id.clone()))
            .collect();
        if document_ids.is_empty() {
            return Err("document_ids must name at least one document".to_string());
        }
        if document_ids.len() > MAX_DOCUMENT_IDS {
            return Err(format!(
                "document_ids takes at most {MAX_DOCUMENT_IDS} ids, got {}",
                document_ids.len()
            ));
        }
        Ok(Self { document_ids })
    }
}

/// What a backfill by document id did with each id it was given.
#[derive(Debug, Default, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct DocxBackfillSummary {
    /// Rebuilt from their stored parts and queued for conversion.
    pub(crate) enqueued: Vec<String>,
    /// Nothing queued: the converted PDF already exists, the document has no
    /// stored parts, or a part could not be read (logged).
    pub(crate) skipped: Vec<String>,
    /// Could not be checked, rebuilt or queued (logged).
    pub(crate) failed: Vec<String>,
    /// Not a live, uploaded DOCX with a bill of materials: missing, in the
    /// trash, never uploaded or unzipped, or another file type.
    pub(crate) not_found: Vec<String>,
}

/// Backfill docx all
#[utoipa::path(
        post,
        path = "/internal/backfill/docx",
        operation_id = "backfill_docx",
        security(
            ("internal" = [])
        ),
        params(
            ("limit" = i64, Query, description = "The maximum number of documents to retreive. Default 10, max 500"),
            ("offset" = i64, Query, description = "The offset to start from. Default 0."),
        ),
        request_body(
            content = Option<DocxBackfillRequest>,
            description = "Optional. With document_ids, converts only those documents and ignores limit and offset; without a body, pages over every DOCX.",
            content_type = "application/json",
        ),
        responses(
            (status = 200, description = "success: the next offset as text when paging (0 after the last page), or a summary of each id when converting named documents", content(
                (String = "text/plain"),
                (DocxBackfillSummary = "application/json"),
            )),
            (status = 400, description = "invalid document_ids", body = ErrorResponse),
            (status = 401, description = "unauthorized", body = ErrorResponse),
            (status = 500, description = "internal server error", body = ErrorResponse),
        )
    )]
#[tracing::instrument(skip(ctx, _internal_authorization, body))]
pub async fn handler(
    State(ctx): State<ApiContext>,
    _internal_authorization: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    extract::Query(pagination): extract::Query<PaginationQueryParams>,
    body: Bytes,
) -> Result<Response, Response> {
    // Callers that page send no body (some with a JSON content type), so an
    // empty body keeps paging.
    if !body.is_empty() {
        let request: DocxBackfillRequest = serde_json::from_slice(&body).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    message: e.to_string().into(),
                }),
            )
                .into_response()
        })?;
        let summary = backfill_document_ids(
            &ctx.db,
            &ctx.s3_client,
            &ctx.sqs_client,
            &ctx.config.document_storage_bucket,
            &request,
        )
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "unable to backfill documents by id");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    message: "unable to get documents".into(),
                }),
            )
                .into_response()
        })?;
        return Ok((StatusCode::OK, Json(summary)).into_response());
    }

    let pagination = Pagination::from_query_params(pagination);
    let (documents, total_count) =
        docx_files::get_docx_files(&ctx.db, pagination.limit, pagination.offset)
            .await
            .map_err(|e| {
                tracing::error!(error=?e, "unable to get documents");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorResponse {
                        message: "unable to get documents".into(),
                    }),
                )
                    .into_response()
            })?;

    process_documents(
        &ctx.s3_client,
        &ctx.sqs_client,
        &ctx.config.document_storage_bucket,
        &documents,
    )
    .await;

    // Only include the next offset if there are more documents to fetch
    let next_offset = if pagination.offset + pagination.limit < total_count {
        Some(pagination.offset + pagination.limit)
    } else {
        None
    };

    Ok((StatusCode::OK, next_offset.unwrap_or(0).to_string()).into_response())
}

/// Converts the named documents that are live, uploaded DOCX files, each
/// through [`process_docx`] as a paged backfill does, and says what happened
/// to every id.
#[tracing::instrument(skip_all, fields(requested = request.document_ids.len()), err)]
pub(crate) async fn backfill_document_ids(
    db: &sqlx::PgPool,
    s3_client: &s3_client::S3,
    sqs_client: &sqs_client::SQS,
    document_storage_bucket: &str,
    request: &DocxBackfillRequest,
) -> anyhow::Result<DocxBackfillSummary> {
    let documents = docx_files::get_docx_files_by_ids(db, &request.document_ids).await?;
    let found: HashSet<&str> = documents
        .iter()
        .map(|document| document.document_id.as_str())
        .collect();

    let mut summary =
        process_documents(s3_client, sqs_client, document_storage_bucket, &documents).await;
    summary.not_found = request
        .document_ids
        .iter()
        .filter(|id| !found.contains(id.as_str()))
        .cloned()
        .collect();
    Ok(summary)
}

/// Rebuilds each document's DOCX from its stored parts and queues it for
/// conversion, 25 at a time.
async fn process_documents(
    s3_client: &s3_client::S3,
    sqs_client: &sqs_client::SQS,
    document_storage_bucket: &str,
    documents: &[DocumentMetadata],
) -> DocxBackfillSummary {
    let mut summary = DocxBackfillSummary::default();
    let total_chunks = documents.len() / 25;
    for (processed_chunks, chunk) in documents.chunks(25).enumerate() {
        tracing::info!("processing chunk {}/{}", processed_chunks, total_chunks);
        let chunk_result = futures::stream::iter(chunk.iter())
            .then(|doc| async move {
                (
                    doc.document_id.clone(),
                    process_docx(s3_client, document_storage_bucket, doc).await,
                )
            })
            .collect::<Vec<(
                String,
                Result<Option<ConvertQueueMessage>, (String, anyhow::Error)>,
            )>>()
            .await;
        tracing::trace!("chunk processed");

        for (document_id, result) in chunk_result {
            match result {
                Ok(Some(convert_queue_message)) => {
                    if let Err(e) = sqs_client
                        .enqueue_convert_queue_message(convert_queue_message)
                        .await
                    {
                        tracing::error!(error=?e, "unable to enqueue message");
                        summary.failed.push(document_id);
                    } else {
                        summary.enqueued.push(document_id);
                    }
                }
                Ok(None) => summary.skipped.push(document_id),
                Err((document_id, e)) => {
                    tracing::error!(error=?e, document_id=%document_id, "unable to process document");
                    summary.failed.push(document_id);
                }
            }
        }
    }
    summary
}

/// Processes a single document, storing the zipped docx file in s3 to be converted by the convert service
#[tracing::instrument(skip(s3_client, document_storage_bucket, document), fields(document_id=%document.document_id))]
async fn process_docx(
    s3_client: &s3_client::S3,
    document_storage_bucket: &str,
    document: &DocumentMetadata,
) -> Result<Option<ConvertQueueMessage>, (String, anyhow::Error)> {
    let result: anyhow::Result<Option<ConvertQueueMessage>> = async {
        if let Some(bom_parts) = document.document_bom.clone() {
            let bom_parts: Vec<BomPart> =
                serde_json::from_value(bom_parts).context("unable to serialize bom parts")?;

            // check if the converted item exists in s3
            let key =
                build_docx_to_pdf_converted_document_key(&document.owner, &document.document_id);

            let exists = s3_client
                .exists(document_storage_bucket, &key)
                .await
                .context("unable to check if converted file exists")?;

            if exists {
                tracing::info!("converted file already exists");
                return Ok(None);
            }

            let shas: Vec<String> = bom_parts
                .iter()
                .map(|part| part.sha.clone())
                .collect::<Vec<_>>();

            let result = futures::stream::iter(shas.iter())
                .then(|sha| {
                    let s3_client = s3_client.clone();
                    async move {
                        let content = s3_client.get(document_storage_bucket, sha).await?;

                        Ok((sha.clone(), content))
                    }
                })
                .collect::<Vec<anyhow::Result<(String, Vec<u8>)>>>()
                .await;

            if result.iter().any(|r| r.is_err()) {
                tracing::error!("unable to get all shas");
                return Ok(None);
            }

            let sha_hashmap: HashMap<String, Vec<u8>> =
                result.into_iter().map(|r| r.unwrap()).collect();

            let bom_parts_with_content: Vec<BomPartWithContent> = bom_parts
                .into_iter()
                .map(|part| BomPartWithContent {
                    id: part.id,
                    path: part.path,
                    content: sha_hashmap.get(&part.sha).unwrap().to_vec(),
                    sha: part.sha,
                })
                .collect();

            let zipped_docx = zip_bom_parts(bom_parts_with_content).await?;

            let from_key = build_temp_docx_key(&document.document_id);
            let to_key =
                build_docx_to_pdf_converted_document_key(&document.owner, &document.document_id);

            s3_client
                .put(document_storage_bucket, &from_key, &zipped_docx)
                .await
                .context("unable to put converted file")?;

            return Ok(Some(ConvertQueueMessage {
                job_id: macro_uuid::generate_uuid_v7().to_string(),
                from_bucket: document_storage_bucket.to_string(),
                to_bucket: document_storage_bucket.to_string(),
                from_key: from_key.clone(),
                to_key: to_key.clone(),
                from_file_type: None,
                to_file_type: None,
                notify_job: false,
            }));
        }

        tracing::warn!("unable to get bom parts for document");
        Ok(None)
    }
    .await;

    match result {
        Ok(Some(convert_queue_message)) => {
            tracing::info!("converted file created");
            Ok(Some(convert_queue_message))
        }
        Ok(None) => Ok(None),
        Err(e) => {
            tracing::error!(error=?e, "unable to process document");
            Err((document.document_id.clone(), e))
        }
    }
}

/// Creates the zipped docx file from the provided parts
async fn zip_bom_parts(parts: Vec<BomPartWithContent>) -> anyhow::Result<Vec<u8>> {
    let writer = Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(writer);

    for part in parts {
        zip.start_file::<_, ()>(part.path, zip::write::FileOptions::default())?;
        zip.write_all(&part.content)?;
    }

    // Finish the ZIP archive
    let writer = zip.finish()?;
    let data = writer.into_inner();

    Ok(data)
}

#[cfg(test)]
mod test;
