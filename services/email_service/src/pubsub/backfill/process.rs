use super::{error_handlers, worker::BackfillContext};
use anyhow::Context;
use email_core::backfill_jobs::worker::BackfillDisposition;
use email_types::service::backfill::BackfillPubsubMessage;
use sqs_worker::cleanup_message;
use tracing::Instrument as _;

#[cfg(test)]
mod test;

/// Processes one message from the backfill queue.
pub(crate) async fn process_message(
    ctx: BackfillContext,
    message: &aws_sdk_sqs::types::Message,
) -> anyhow::Result<()> {
    in_job_span(message, process(ctx, message)).await
}

/// Runs `work` in the message's `email.backfill.process` span, parented on the
/// trace that queued the job when the message carries one. The span is built by
/// hand because its parent must be set before it is first entered.
async fn in_job_span(
    message: &aws_sdk_sqs::types::Message,
    work: impl Future<Output = anyhow::Result<()>>,
) -> anyhow::Result<()> {
    let span = tracing::info_span!(
        parent: None,
        "email.backfill.process",
        message_id = message.message_id(),
        receive_count = sqs_worker::receive_count(message).map(i64::from),
    );
    sqs_client::email::trace_context::adopt(
        &span,
        message
            .message_attributes()
            .and_then(|attributes| attributes.get(sqs_client::email::trace_context::ATTRIBUTE))
            .and_then(|attribute| attribute.string_value()),
    );
    work.instrument(span.clone()).await.inspect_err(|error| {
        span.in_scope(|| tracing::error!(error = ?error, "backfill message failed"));
    })
}

async fn process(
    ctx: BackfillContext,
    message: &aws_sdk_sqs::types::Message,
) -> anyhow::Result<()> {
    // Malformed JSON is NOT retryable.
    let data = match ctx.service.decode(extract_backfill_message(message)) {
        Ok(data) => data,
        Err(e) => {
            if let Err(cleanup_err) = cleanup_message(&ctx.sqs_worker, message).await {
                tracing::error!(error = %cleanup_err, "Failed to clean up message after extraction error");
            }
            return Err(e);
        }
    };

    let processing_result =
        crate::pubsub::util::keep_invisible(message, &ctx.sqs_worker, ctx.service.process(&data))
            .await;

    match processing_result {
        BackfillDisposition::DoneDelete => {
            cleanup_message(&ctx.sqs_worker, message).await?;
            Ok(())
        }
        BackfillDisposition::FailureDelete(e) => {
            error_handlers::handle_non_retryable_error(&ctx, message, &data, &e).await
        }
        BackfillDisposition::Defer { error, retry_after } => {
            error_handlers::defer_rate_limited_operation(&ctx, message, &data, &error, retry_after)
                .await
        }
        BackfillDisposition::LeaveForRedelivery(e) => error_handlers::retry(&data, &e).await,
    }
}

/// Extracts backfill message from the SQS message body
#[tracing::instrument(skip(message))]
fn extract_backfill_message(
    message: &aws_sdk_sqs::types::Message,
) -> anyhow::Result<BackfillPubsubMessage> {
    let message_body = message.body().context("message body not found")?;

    // Deserialize the JSON string into a BackfillPubsubMessage
    let backfill_message: BackfillPubsubMessage = serde_json::from_str(message_body)
        .context("Failed to deserialize message body to BackfillPubsubMessage")?;

    Ok(backfill_message)
}
