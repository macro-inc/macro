use crate::pubsub::inbox_sync::error_handlers;
use crate::pubsub::inbox_sync::worker::InboxSyncContext;
use anyhow::{Context, Result};
use email_core::mailbox::inbox_sync::InboxSyncDisposition;
use email_types::gmail::inbox_sync::InboxSyncPubsubMessage;
use sqs_worker::cleanup_message;
use tracing::Instrument as _;

#[cfg(test)]
mod test;

/// Decode one delivery and perform only the domain-selected acknowledgement.
pub(crate) async fn process_message(
    ctx: InboxSyncContext,
    message: &aws_sdk_sqs::types::Message,
) -> Result<()> {
    dispose(ctx, message)
        .instrument(delivery_span(message))
        .await
}

/// The delivery's span, in the trace that queued the notification when the
/// message carries one, or in a trace of its own linked to a bulk fan-out's
/// producer. Built by hand: its parent must be set before it is first entered.
fn delivery_span(message: &aws_sdk_sqs::types::Message) -> tracing::Span {
    let span = tracing::info_span!(
        parent: None,
        "email.inbox_sync.process",
        message_id = message.message_id(),
        receive_count = sqs_worker::receive_count(message).map(i64::from),
    );
    let attribute = |name: &str| {
        message
            .message_attributes()
            .and_then(|attributes| attributes.get(name))
            .and_then(|attribute| attribute.string_value())
    };
    sqs_client::email::trace_context::adopt(
        &span,
        attribute(sqs_client::email::trace_context::ATTRIBUTE),
    );
    sqs_client::email::trace_context::link(
        &span,
        attribute(sqs_client::email::trace_context::LINK_ATTRIBUTE),
    );
    span
}

async fn dispose(ctx: InboxSyncContext, message: &aws_sdk_sqs::types::Message) -> Result<()> {
    let disposition = ctx
        .service
        .process(extract_inbox_sync_message(message))
        .await;
    match disposition {
        InboxSyncDisposition::DoneDelete => {
            cleanup_message(&ctx.sqs_worker, message).await?;
            Ok(())
        }
        InboxSyncDisposition::InvalidDelete(e) => {
            if let Err(cleanup_err) = cleanup_message(&ctx.sqs_worker, message).await {
                tracing::error!(error = %cleanup_err, "Failed to clean up message after extraction error");
            }
            Err(e)
        }
        InboxSyncDisposition::FailureDelete { data, error, log } => {
            error_handlers::handle_non_retryable_error(&ctx, message, &data, &error, log).await
        }
        InboxSyncDisposition::LeaveForRedelivery { data, error } => {
            error_handlers::handle_retryable_error(&data, &error).await
        }
    }
}

/// Extracts backfill message from the SQS message body
#[tracing::instrument(skip(message))]
fn extract_inbox_sync_message(
    message: &aws_sdk_sqs::types::Message,
) -> anyhow::Result<InboxSyncPubsubMessage> {
    let message_body = message.body().context("message body not found")?;

    // Deserialize the JSON string into a BackfillPubsubMessage
    let backfill_message: InboxSyncPubsubMessage = serde_json::from_str(message_body)
        .context("Failed to deserialize message body to InboxSyncOperation")?;

    Ok(backfill_message)
}
