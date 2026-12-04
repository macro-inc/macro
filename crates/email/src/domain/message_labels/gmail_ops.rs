//! The queued half of optimistic Gmail message-label writes.

mod error_policy;
mod labels;
mod operations;
mod ports;
#[cfg(test)]
mod test;

pub use labels::{OperationError, modify_message_labels};
pub use ports::*;

use crate::domain::mailbox::connection::ConnectionSourceError;
use anyhow::anyhow;
use models_email::gmail::gmail_ops::{GmailOpsOperation, GmailOpsPubsubMessage};
use models_email::service::pubsub::{DetailedError, FailureReason, ProcessingError};
use std::time::Duration;
use tracing::field;

/// Why an operation goes back to the retry queue, as its span and events
/// record it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RetryReason {
    /// A newer label write on one of its messages is still on its way.
    TurnWait,
    /// Local quota policy refused the request before any Gmail call.
    LocalQuota,
    /// Gmail answered 429.
    ProviderRateLimited,
    /// Gmail answered 5xx or could not be reached.
    Unavailable,
    /// The inbox's Gmail credentials could not be read.
    CredentialsUnavailable,
}

impl RetryReason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::TurnWait => "turn_wait",
            Self::LocalQuota => "local_quota",
            Self::ProviderRateLimited => "provider_rate_limited",
            Self::Unavailable => "unavailable",
            Self::CredentialsUnavailable => "credentials_unavailable",
        }
    }

    /// Records the reason on the operation's processing span, once.
    pub(crate) fn record(self) {
        tracing::Span::current().record("retry_reason", self.as_str());
    }
}

/// The queue a delivery came from, as its span and events record it.
pub(crate) fn queue_name(retry_worker: bool) -> &'static str {
    if retry_worker { "retry" } else { "primary" }
}

/// Logging policy already decided by the domain for a terminal delivery.
#[derive(Clone, Copy)]
pub enum GmailOpsFailureLog {
    /// A new retry-queue message carries the operation forward.
    Deferred,
    /// The operation was rejected permanently.
    Permanent,
}

impl GmailOpsFailureLog {
    /// Emit the legacy event inside the listener's acknowledgement span.
    pub fn record(self, data: &GmailOpsPubsubMessage, e: &DetailedError) {
        match self {
            Self::Deferred => {
                tracing::debug!(error = ?e, payload = ?data.operation, "Deferred gmail ops message moved to the retry queue. The message will be deleted.");
            }
            Self::Permanent => {
                tracing::error!(error = ?e, payload = ?data.operation, "Non-retryable error processing gmail ops message. The message will be deleted.");
            }
        }
    }
}

/// Final action for the inbound adapter, including the original error values.
pub enum GmailOpsDisposition {
    /// Processing succeeded; delete the delivery and return its acknowledgement result.
    DoneDelete,
    /// An invalid body must be deleted best-effort; return this decoding error regardless.
    InvalidDelete(anyhow::Error),
    /// Delete a completed/rejected operation, retaining its existing failure span and event.
    FailureDelete {
        /// Original decoded operation for the existing span fields.
        data: GmailOpsPubsubMessage,
        /// Original classified failure, including its prefixed source.
        error: DetailedError,
        /// Event policy chosen by the domain.
        log: GmailOpsFailureLog,
    },
    /// Leave the delivery for redelivery and return success to the consumer loop.
    LeaveForRedelivery {
        /// Original decoded operation for the existing event.
        data: GmailOpsPubsubMessage,
        /// Original classified failure for the existing event.
        error: DetailedError,
        /// How long until the next delivery, for a write Gmail or the request
        /// gate turned away; otherwise the queue's visibility timeout decides.
        retry_in: Option<Duration>,
    },
}

/// A failed attempt: its classified error and, for a write turned away on the
/// retry queue, how long it waits before the next try.
#[derive(Debug)]
struct Failure {
    error: ProcessingError,
    retry_in: Option<Duration>,
}

impl From<ProcessingError> for Failure {
    fn from(error: ProcessingError) -> Self {
        Self {
            error,
            retry_in: None,
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

/// Processes a delivered Gmail operation through persistence, provider, and retry ports.
pub struct GmailOpsService<R, G, Q> {
    /// Inbox facts and pending-label settlements.
    pub repository: R,
    /// Provider calls with their existing token lookup and admission gate.
    pub gmail: G,
    /// The existing Gmail operations retry queue.
    pub retry_queue: Q,
    /// Whether the delivered message is already on the retry queue.
    pub retry_worker: bool,
}

impl<R, G, Q> GmailOpsService<R, G, Q>
where
    R: GmailOpsLinks + GmailLabelWrites,
    G: GmailMailboxOperations,
    Q: GmailOpsRetryQueue,
{
    /// Decide the delivery's outcome, including malformed bodies and retry
    /// routing. `receives` counts the queue's deliveries of this message, this
    /// one included.
    pub async fn process(
        &self,
        extracted: anyhow::Result<GmailOpsPubsubMessage>,
        receives: u32,
    ) -> GmailOpsDisposition {
        let data = match extracted {
            Ok(data) => data,
            Err(e) => {
                tracing::error!(error = %e, "Failed to extract gmail ops message, this is non-retryable.");
                return GmailOpsDisposition::InvalidDelete(e);
            }
        };
        match inner_process_message(self, &data, receives).await {
            Ok(()) => GmailOpsDisposition::DoneDelete,
            Err(Failure {
                error: ProcessingError::NonRetryable(error),
                ..
            }) => {
                let log = if matches!(
                    error.reason,
                    FailureReason::GmailApiRateLimited
                        | FailureReason::GmailApiUnavailable
                        | FailureReason::NewerLabelWritePending
                ) {
                    GmailOpsFailureLog::Deferred
                } else {
                    GmailOpsFailureLog::Permanent
                };
                GmailOpsDisposition::FailureDelete { data, error, log }
            }
            Err(Failure {
                error: ProcessingError::Retryable(error),
                retry_in,
            }) => GmailOpsDisposition::LeaveForRedelivery {
                data,
                error,
                retry_in,
            },
        }
    }
}

#[tracing::instrument(
    skip(ctx, data, receives),
    fields(
        link_id = %data.link_id,
        queue = queue_name(ctx.retry_worker),
        retry_reason = tracing::field::Empty,
        retry.attempt = field::Empty,
        retry.delay_ms = field::Empty,
    ),
    err
)]
async fn inner_process_message<R, G, Q>(
    ctx: &GmailOpsService<R, G, Q>,
    data: &GmailOpsPubsubMessage,
    receives: u32,
) -> Result<(), Failure>
where
    R: GmailOpsLinks + GmailLabelWrites,
    G: GmailMailboxOperations,
    Q: GmailOpsRetryQueue,
{
    let link = ctx
        .repository
        .link(data.link_id)
        .await
        .map_err(|e| {
            ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source: e
                    .into_original()
                    .context("Failed to fetch link from database"),
            })
        })?
        .ok_or_else(|| {
            ProcessingError::NonRetryable(DetailedError {
                reason: FailureReason::LinkNotFound,
                source: anyhow!("No link found for id {}", data.link_id),
            })
        })?;

    let (operation_name, operation_result) = match &data.operation {
        GmailOpsOperation::ModifyMessageLabels(payload) => (
            "modify_message_labels",
            labels::modify_message_labels(ctx, &link, &payload.clone().into()).await,
        ),
        GmailOpsOperation::ModifyMessageLabelsBatch(payload) => (
            "modify_message_labels",
            labels::modify_message_labels(ctx, &link, payload).await,
        ),
        GmailOpsOperation::DeleteLabel(payload) => (
            "delete_label",
            operations::delete_label(ctx, &link, payload)
                .await
                .map_err(Into::into),
        ),
        GmailOpsOperation::BlockSender(payload) => (
            "block_sender",
            operations::block_sender(ctx, &link, payload)
                .await
                .map_err(Into::into),
        ),
        GmailOpsOperation::UnblockSender(payload) => (
            "unblock_sender",
            operations::unblock_sender(ctx, &link, payload)
                .await
                .map_err(Into::into),
        ),
    };
    if let Err(error) = operation_result {
        let failure = match error {
            labels::OperationError::Gmail(error) => {
                error_policy::handle_email_api_error(ctx, data, error, receives).await
            }
            labels::OperationError::Database(source) => ProcessingError::Retryable(DetailedError {
                reason: FailureReason::DatabaseQueryFailed,
                source,
            })
            .into(),
            labels::OperationError::WaitingForNewerWrite => {
                wait_in_retry_queue(ctx, data).await.into()
            }
        };
        return Err(Failure {
            error: prefix_error_source(failure.error, operation_name),
            retry_in: failure.retry_in,
        });
    }
    tracing::debug!(operation_name, "Successfully processed Gmail operation");
    Ok(())
}

async fn wait_in_retry_queue<R, G, Q: GmailOpsRetryQueue>(
    ctx: &GmailOpsService<R, G, Q>,
    data: &GmailOpsPubsubMessage,
) -> ProcessingError {
    RetryReason::TurnWait.record();
    let waiting = || DetailedError {
        reason: FailureReason::NewerLabelWritePending,
        source: anyhow!("a newer label write on its messages is still on its way"),
    };
    if ctx.retry_worker {
        return ProcessingError::Retryable(waiting());
    }
    if let Err(enqueue_error) = ctx.retry_queue.enqueue(data.clone(), Duration::ZERO).await {
        return ProcessingError::Retryable(DetailedError {
            reason: FailureReason::SqsEnqueueFailed,
            source: enqueue_error
                .into_original()
                .context("Failed to enqueue gmail ops retry message"),
        });
    }
    ProcessingError::NonRetryable(waiting())
}

fn prefix_error_source(error: ProcessingError, operation_name: &'static str) -> ProcessingError {
    match error {
        ProcessingError::Retryable(DetailedError { reason, source }) => {
            ProcessingError::Retryable(DetailedError {
                reason,
                source: source.context(operation_name),
            })
        }
        ProcessingError::NonRetryable(DetailedError { reason, source }) => {
            ProcessingError::NonRetryable(DetailedError {
                reason,
                source: source.context(operation_name),
            })
        }
    }
}

/// Emit the retry event under the listener's unchanged retryable-error span.
pub fn record_retryable_error(data: &GmailOpsPubsubMessage, e: &DetailedError) {
    tracing::debug!(error = ?e, payload = ?data.operation, "Retryable error processing gmail ops message.");
}
