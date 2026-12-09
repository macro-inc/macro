use anyhow::Context;
use aws_sdk_s3::error::{ProvideErrorMetadata as _, SdkError};
use aws_sdk_s3::operation::{
    RequestId as _, get_object::GetObjectError, put_object::PutObjectError,
};
use documents_core::content::{DocumentContent, DocumentContentFailure};
use documents_core::ports::DocumentRepo as _;
use lambda_runtime::tracing::{self, Level};
use s3_key::build_docx_to_pdf_converted_document_key;
use s3_key::build_original_docx_key;
use shared_types::{
    convert::ConvertQueueMessage,
    document::{FileType, SaveBomPart},
};

use opentelemetry::trace::TraceContextExt as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

use crate::{
    context::{self},
    models::{DocumentKeyParts, StagedObject},
    service::{self, document::Route},
};

#[tracing::instrument(
    name = "docx_unzip.process_upload",
    skip_all,
    fields(
        bucket = %bucket,
        document_id = tracing::field::Empty,
        upload = tracing::field::Empty,
        route = tracing::field::Empty,
        failure = tracing::field::Empty,
        upstream_trace_id = tracing::field::Empty,
        upgrade_job_id = tracing::field::Empty,
    )
)]
/// Create a list of document bom parts from a document key parts and a bucket.
pub async fn process(ctx: context::Context, bucket: &str, key: &str) -> Result<(), anyhow::Error> {
    let process_span = tracing::Span::current();
    let document_key_parts = match DocumentKeyParts::from_s3_key(key) {
        Ok(parts) => parts,
        Err(e) => {
            tracing::error!(error=?e, "invalid key format");
            return Err(e);
        }
    };
    process_span.record("document_id", document_key_parts.document_id.as_str());
    // The upgrade's output arrives by its object-created event, which carries
    // no trace context: its key names the trace that asked for it.
    if let StagedObject::Upgraded {
        upstream_trace_id: Some(upstream_trace_id),
    } = &document_key_parts.object
    {
        process_span.record("upstream_trace_id", upstream_trace_id.as_str());
    }

    let span = tracing::span!(Level::TRACE, "process", document_id=%document_key_parts.document_id, document_bom_id=%document_key_parts.document_bom_id);
    let _guard = span.enter();

    tracing::info!("processing record");

    let document_data = match ctx
        .s3_client
        .get(bucket, &document_key_parts.to_key())
        .await
    {
        Ok(d) => d,
        Err(e) => {
            let error = s3_failure("unable to retrieve the upload", &e);
            tracing::error!(error=?error, "unable to retrieve document");
            return Err(error);
        }
    };

    tracing::trace!("document retrieved");

    let upload = service::document::read_upload(&document_data);
    process_span.record("upload", upload.kind());
    let route = service::document::route(&document_key_parts.object, upload);
    process_span.record("route", route.name());
    if route.keeps_original() {
        keep_original(&ctx, &document_key_parts, &document_data).await?;
    }
    let bom_parts = match route {
        Route::Unzip(parts) => Some(parts),
        Route::Upgrade => {
            return upgrade_legacy_word(&ctx, &process_span, bucket, &document_key_parts).await;
        }
        Route::KeepOriginal => None,
        Route::Fail(failure) => {
            process_span.record("failure", tracing::field::debug(failure));
            return fail_document(&ctx, &document_key_parts, failure).await;
        }
        Route::UpgradeFailed => {
            let failure = DocumentContentFailure::Damaged;
            process_span.record("failure", tracing::field::debug(failure));
            tracing::warn!("the legacy Word upgrade wrote no Word document");
            return fail_document(&ctx, &document_key_parts, failure).await;
        }
    };
    drop(document_data);

    // Get docx upload job for job id using document id
    tracing::trace!("getting docx upload job");
    let job = macro_db_client::docx_unzip::get_job_for_docx_upload(
        &ctx.db,
        &document_key_parts.document_id,
    )
    .await?;

    if job.is_none() {
        tracing::info!("no upload job for document, converting without job updates");
    }

    // send convert message
    tracing::trace!("queueing convert");
    if let Err(e) = ctx
        .sqs_client
        .enqueue_convert_queue_message(convert_message(
            job.map(|(job_id, _)| job_id),
            bucket,
            &document_key_parts,
            &ctx.config.document_storage_bucket,
        ))
        .await
    {
        tracing::error!(error=?e, "unable to send convert message");
        return Err(e);
    }

    if let Err(e) = macro_db_client::docx_unzip::update_uploaded_status(
        &ctx.db,
        &document_key_parts.document_id,
    )
    .await
    {
        tracing::error!(error=?e, "unable to update uploaded status");
        return Err(e);
    }
    tracing::trace!("uploaded status updated");

    let Some(bom_parts) = bom_parts else {
        tracing::info!("upload has no Word parts; its PDF conversion is all that can show it");
        return Ok(());
    };

    tracing::trace!("docx unzipped");

    let shas: Vec<String> = bom_parts.iter().map(|bp| bp.sha.clone()).collect();

    // Get a list of shas that do not exist in redis yet
    let bom_parts_to_upload: Vec<String> = ctx
        .redis_client
        .find_non_existing_shas_string(shas.clone())
        .await?;

    tracing::trace!("got bom parts to upload");

    if !bom_parts_to_upload.is_empty() {
        tracing::trace!("uploading bom parts");
        service::document::upload_bom_parts(
            ctx.s3_client.clone(),
            ctx.config.document_storage_bucket.as_str(),
            bom_parts.clone(),
            bom_parts_to_upload,
        )
        .await?
    }
    tracing::trace!("bom parts uploaded");

    let save_bom_parts: Vec<SaveBomPart> = bom_parts
        .iter()
        .map(|bp| SaveBomPart {
            sha: bp.sha.clone(),
            path: bp.path.clone(),
        })
        .collect();

    macro_db_client::docx_unzip::save_bom_parts_to_db(
        &ctx.db,
        &save_bom_parts,
        document_key_parts.document_bom_id,
    )
    .await
    .context("unable to save bom parts to db")?;

    tracing::trace!("bom parts saved to db");

    tracing::trace!("incrementing sha counts");
    ctx.redis_client.increment_counts(shas).await?;

    tracing::info!("complete");

    Ok(())
}

/// Keeps an upload without Word parts in document storage, where Download
/// serves it: the upload bucket expires its objects after a day.
async fn keep_original(
    ctx: &context::Context,
    document_key_parts: &DocumentKeyParts,
    document_data: &[u8],
) -> Result<(), anyhow::Error> {
    ctx.s3_client
        .put(
            &ctx.config.document_storage_bucket,
            &build_original_docx_key(&document_key_parts.owner, &document_key_parts.document_id),
            document_data,
        )
        .await
        .map_err(|e| s3_failure("unable to keep the original upload", &e))
}

/// A failed S3 call as its error code and request id only: the client's
/// error names the key, and S3's message can quote the object's ARN, and the
/// key's owner segment is an email address.
pub(super) fn s3_failure(what: &str, error: &anyhow::Error) -> anyhow::Error {
    let (code, request_id) = error
        .downcast_ref::<SdkError<GetObjectError>>()
        .map(|e| (e.code(), e.request_id()))
        .or_else(|| {
            error
                .downcast_ref::<SdkError<PutObjectError>>()
                .map(|e| (e.code(), e.request_id()))
        })
        .unwrap_or_default();
    anyhow::anyhow!(
        "{what}: S3 error {}, request {}",
        code.unwrap_or("unknown"),
        request_id.unwrap_or("unknown")
    )
}

/// Asks for the `.doc` upgrade's conversion of a legacy Word upload, written
/// beside the upload, whose object-created event brings it back here as a
/// Word document. The document stays pending until then.
async fn upgrade_legacy_word(
    ctx: &context::Context,
    process_span: &tracing::Span,
    bucket: &str,
    document_key_parts: &DocumentKeyParts,
) -> Result<(), anyhow::Error> {
    let message = upgrade_message(bucket, document_key_parts, trace_id_of(process_span));
    process_span.record("upgrade_job_id", message.job_id.as_str());
    ctx.sqs_client
        .enqueue_convert_queue_message(message)
        .await
        .context("unable to request the legacy Word upgrade")?;
    tracing::info!("requested the legacy Word upgrade");
    Ok(())
}

/// The message converting a legacy Word upload to a Word document beside it,
/// at a key that names the trace asking for it. Its upload job hears from the
/// upgraded document's own PDF conversion.
pub(super) fn upgrade_message(
    bucket: &str,
    document_key_parts: &DocumentKeyParts,
    trace_id: Option<String>,
) -> ConvertQueueMessage {
    ConvertQueueMessage {
        job_id: macro_uuid::generate_uuid_v7().to_string(),
        from_bucket: bucket.to_string(),
        from_key: document_key_parts.to_key(),
        to_bucket: bucket.to_string(),
        to_key: document_key_parts.upgraded(trace_id).to_key(),
        from_file_type: Some(FileType::Doc),
        to_file_type: Some(FileType::Docx),
        notify_job: false,
    }
}

/// The trace id of `span`, when it is in a trace.
fn trace_id_of(span: &tracing::Span) -> Option<String> {
    let context = span.context();
    let span = context.span();
    let span_context = span.span_context();
    span_context
        .is_valid()
        .then(|| span_context.trace_id().to_string())
}

/// Marks a document failed with the reason and tells its upload job. Nothing
/// is converted: the conversion could only fail too.
async fn fail_document(
    ctx: &context::Context,
    document_key_parts: &DocumentKeyParts,
    failure: DocumentContentFailure,
) -> Result<(), anyhow::Error> {
    tracing::info!(?failure, "document can't be read");
    ctx.documents
        .set_document_content(
            &document_key_parts.document_id,
            DocumentContent::failed(failure),
        )
        .await
        .map_err(Into::<anyhow::Error>::into)
        .context("unable to mark the document failed")?;
    let _ = service::document::handle_docx_unzip_failure(
        ctx.db.clone(),
        ctx.lambda_client.clone(),
        ctx.config.web_socket_response_lambda.as_str(),
        &document_key_parts.document_id,
    )
    .await
    .inspect_err(|error| tracing::error!(error=?error, "error handling docx unzip notification"));
    Ok(())
}

/// The message converting an uploaded DOCX to PDF. Only a conversion with an
/// upload job reports its outcome; one without a job gets a fresh id for
/// logs and folder names.
pub(super) fn convert_message(
    upload_job_id: Option<String>,
    bucket: &str,
    document_key_parts: &DocumentKeyParts,
    document_storage_bucket: &str,
) -> ConvertQueueMessage {
    let notify_job = upload_job_id.is_some();
    let job_id = upload_job_id.unwrap_or_else(|| macro_uuid::generate_uuid_v7().to_string());

    ConvertQueueMessage {
        job_id,
        from_bucket: bucket.to_string(),
        from_key: document_key_parts.to_key(),
        // The key for storing a converted version of a file is
        // "{owner}/{document_id}/converted.{file_extension}"
        to_key: build_docx_to_pdf_converted_document_key(
            &document_key_parts.owner,
            &document_key_parts.document_id,
        ),
        to_bucket: document_storage_bucket.to_string(),
        from_file_type: None,
        to_file_type: None,
        notify_job,
    }
}

#[cfg(test)]
mod tests;
