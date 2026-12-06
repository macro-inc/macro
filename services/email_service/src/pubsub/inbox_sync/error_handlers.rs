use crate::pubsub::inbox_sync::worker::InboxSyncContext;
use email_types::gmail::inbox_sync::InboxSyncPubsubMessage;
use email_types::service::pubsub::DetailedError;
use sqs_worker::cleanup_message;
use {
    email_core::mailbox::inbox_sync::InboxSyncFailureLog,
    email_core::mailbox::inbox_sync::record_retryable_error,
};

#[cfg(test)]
mod test;

/// Log the domain-selected failure and perform its terminal acknowledgement.
#[tracing::instrument(
    skip(ctx, message, log),
    fields(db.response.status_code = crate::pubsub::util::sqlstate(&e.source).as_deref())
)]
pub(crate) async fn handle_non_retryable_error(
    ctx: &InboxSyncContext,
    message: &aws_sdk_sqs::types::Message,
    data: &InboxSyncPubsubMessage,
    e: &DetailedError,
    log: InboxSyncFailureLog,
) -> anyhow::Result<()> {
    log.record(data, e);
    cleanup_message(&ctx.sqs_worker, message).await?;
    Ok(())
}

/// Retain a retryable delivery after recording its existing error event.
#[tracing::instrument(fields(
    db.response.status_code = crate::pubsub::util::sqlstate(&e.source).as_deref()
))]
pub(crate) async fn handle_retryable_error(
    data: &InboxSyncPubsubMessage,
    e: &DetailedError,
) -> anyhow::Result<()> {
    record_retryable_error(data, e);
    Ok(())
}
