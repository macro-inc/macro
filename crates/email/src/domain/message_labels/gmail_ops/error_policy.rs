use email_api_client::domain::models::{EmailApiError, RateLimitOrigin};
use models_email::gmail::gmail_ops::GmailOpsPubsubMessage;
use models_email::service::pubsub::{DetailedError, FailureReason, ProcessingError};

use super::{GmailOpsRetryQueue, GmailOpsService, RetryReason, queue_name};
use crate::domain::mailbox::connection::ConnectionSourceError;

#[cfg(test)]
mod test;

#[derive(Debug, PartialEq, Eq)]
enum ErrorPolicy {
    RateLimited,
    Retry,
    Permanent,
}

#[derive(Debug, PartialEq, Eq)]
enum RateLimitRoute {
    EnqueueRetry,
    RetryAfterVisibilityTimeout,
}

fn error_policy(error: &EmailApiError) -> ErrorPolicy {
    // Exhaustive: a new EmailApiError variant must force a policy decision
    // here rather than silently dropping the operation as permanent.
    match error {
        EmailApiError::RateLimited { .. } => ErrorPolicy::RateLimited,
        EmailApiError::Transient { .. } | EmailApiError::CredentialsUnavailable { .. } => {
            ErrorPolicy::Retry
        }
        EmailApiError::AuthRequired
        | EmailApiError::Forbidden
        | EmailApiError::NotFound
        | EmailApiError::Conflict
        | EmailApiError::OutdatedCursor
        | EmailApiError::SendRejected { .. }
        | EmailApiError::Permanent { .. } => ErrorPolicy::Permanent,
    }
}

pub(crate) async fn handle_email_api_error<R, G, Q: GmailOpsRetryQueue>(
    ctx: &GmailOpsService<R, G, Q>,
    data: &GmailOpsPubsubMessage,
    error: EmailApiError,
) -> ProcessingError {
    match error_policy(&error) {
        // A Gmail outage can outlast the primary queue's few receives, so it
        // waits in the retry queue like a rate limit.
        ErrorPolicy::RateLimited | ErrorPolicy::Retry => handle_rate_limit(ctx, data, error).await,
        ErrorPolicy::Permanent => processing_error(error, false),
    }
}

async fn handle_rate_limit<R, G, Q: GmailOpsRetryQueue>(
    ctx: &GmailOpsService<R, G, Q>,
    data: &GmailOpsPubsubMessage,
    error: EmailApiError,
) -> ProcessingError {
    let reason = retry_reason(&error);
    reason.record();
    if rate_limit_route(ctx.retry_worker) == RateLimitRoute::RetryAfterVisibilityTimeout {
        tracing::info!(
            link_id = %data.link_id,
            error = %error,
            retry_reason = reason.as_str(),
            queue = queue_name(ctx.retry_worker),
            "Gmail API rate limited or unavailable in retry worker, message will be retried after visibility timeout"
        );
        return processing_error(error, true);
    }

    tracing::info!(
        link_id = %data.link_id,
        error = %error,
        retry_reason = reason.as_str(),
        queue = queue_name(ctx.retry_worker),
        "Gmail API rate limited or unavailable, moving message from primary queue to retry queue"
    );
    if let Err(enqueue_error) = ctx.retry_queue.enqueue(data.clone()).await {
        return ProcessingError::Retryable(DetailedError {
            reason: FailureReason::SqsEnqueueFailed,
            source: enqueue_error
                .into_original()
                .context("Failed to enqueue gmail ops retry message"),
        });
    }

    processing_error(error, false)
}

fn retry_reason(error: &EmailApiError) -> RetryReason {
    match error {
        EmailApiError::RateLimited {
            origin: RateLimitOrigin::Provider { .. },
            ..
        } => RetryReason::ProviderRateLimited,
        EmailApiError::RateLimited { .. } => RetryReason::LocalQuota,
        EmailApiError::CredentialsUnavailable { .. } => RetryReason::CredentialsUnavailable,
        // Only transient failures reach here besides the two above.
        _ => RetryReason::Unavailable,
    }
}

fn rate_limit_route(retry_worker: bool) -> RateLimitRoute {
    if retry_worker {
        RateLimitRoute::RetryAfterVisibilityTimeout
    } else {
        RateLimitRoute::EnqueueRetry
    }
}

fn processing_error(error: EmailApiError, retryable: bool) -> ProcessingError {
    let reason = match error {
        EmailApiError::RateLimited { .. } => FailureReason::GmailApiRateLimited,
        EmailApiError::Transient { .. } | EmailApiError::CredentialsUnavailable { .. } => {
            FailureReason::GmailApiUnavailable
        }
        EmailApiError::AuthRequired => FailureReason::AccessTokenFetchFailed,
        EmailApiError::OutdatedCursor => FailureReason::OutdatedHistoryId,
        EmailApiError::Forbidden
        | EmailApiError::NotFound
        | EmailApiError::Conflict
        | EmailApiError::SendRejected { .. }
        | EmailApiError::Permanent { .. } => FailureReason::GmailApiFailed,
    };
    let detail = DetailedError {
        reason,
        source: anyhow::Error::new(error),
    };

    if retryable {
        ProcessingError::Retryable(detail)
    } else {
        ProcessingError::NonRetryable(detail)
    }
}

pub(crate) fn is_permanent_mutation_error(error: &EmailApiError) -> bool {
    matches!(error_policy(error), ErrorPolicy::Permanent)
}

pub(crate) fn is_delete_label_success(error: &EmailApiError) -> bool {
    matches!(error, EmailApiError::NotFound)
}
