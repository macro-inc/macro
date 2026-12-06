//! Acknowledgement boundaries retain the original spans around domain-selected outcomes.

use crate::pubsub::gmail_ops::worker::GmailOpsContext;
use email_types::gmail::gmail_ops::GmailOpsPubsubMessage;
use email_types::service::pubsub::DetailedError;
use sqs_worker::cleanup_message;
use {
    email_core::message_labels::gmail_ops::GmailOpsFailureLog,
    email_core::message_labels::gmail_ops::record_retryable_error,
};

/// Perform the domain's delete disposition under the existing failure span.
#[tracing::instrument(
    skip(ctx, message, log),
    fields(db.response.status_code = crate::pubsub::util::sqlstate(&e.source).as_deref()),
    err
)]
pub(crate) async fn handle_non_retryable_error(
    ctx: &GmailOpsContext,
    message: &aws_sdk_sqs::types::Message,
    data: &GmailOpsPubsubMessage,
    e: &DetailedError,
    log: GmailOpsFailureLog,
) -> anyhow::Result<()> {
    log.record(data, e);
    cleanup_message(&ctx.sqs_worker, message).await?;
    Ok(())
}

/// Acknowledge completion of this attempt without deleting a retryable delivery.
#[tracing::instrument(
    skip(data, e),
    fields(db.response.status_code = crate::pubsub::util::sqlstate(&e.source).as_deref()),
    err
)]
pub(crate) async fn handle_retryable_error(
    data: &GmailOpsPubsubMessage,
    e: &DetailedError,
) -> anyhow::Result<()> {
    record_retryable_error(data, e);
    Ok(())
}
