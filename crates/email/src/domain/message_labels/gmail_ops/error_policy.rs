use std::time::Duration;

use email_api_client::domain::models::{EmailApiError, RateLimitOrigin};
use models_email::gmail::gmail_ops::GmailOpsPubsubMessage;
use models_email::service::pubsub::{DetailedError, FailureReason, ProcessingError};

use super::{Failure, GmailOpsRetryQueue, GmailOpsService, RetryReason, queue_name};
use crate::domain::mailbox::connection::ConnectionSourceError;

/// The backoff of a write's first retry; each later one doubles it.
const FIRST_RETRY: Duration = Duration::from_secs(1);
/// No retry waits longer than this.
const MAX_RETRY: Duration = Duration::from_secs(60);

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
    RedeliverAfterDelay,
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
        | EmailApiError::ContentTooLarge
        | EmailApiError::Permanent { .. } => ErrorPolicy::Permanent,
    }
}

pub(super) async fn handle_email_api_error<R, G, Q: GmailOpsRetryQueue>(
    ctx: &GmailOpsService<R, G, Q>,
    data: &GmailOpsPubsubMessage,
    error: EmailApiError,
    receives: u32,
) -> Failure {
    match error_policy(&error) {
        // A Gmail outage can outlast the primary queue's few receives, so it
        // waits in the retry queue like a rate limit.
        ErrorPolicy::RateLimited | ErrorPolicy::Retry => {
            handle_rate_limit(ctx, data, error, receives).await
        }
        ErrorPolicy::Permanent => processing_error(error, false).into(),
    }
}

/// How long a write turned away for the `attempt`th time waits before it is
/// tried again: at least what the refusal asked (`retry_after`), and a backoff
/// that doubles from a second up to a minute. `jitter` (0 to 1) spreads half
/// of the backoff, so writes refused together don't come back together.
pub(super) fn retry_delay(retry_after: Option<Duration>, attempt: u32, jitter: f64) -> Duration {
    let doublings = attempt.saturating_sub(1).min(16);
    let backoff = FIRST_RETRY.saturating_mul(1 << doublings).min(MAX_RETRY);
    let spread = (backoff / 2).mul_f64(jitter.clamp(0.0, 1.0));
    retry_after
        .unwrap_or_default()
        .min(MAX_RETRY)
        .max(backoff / 2)
        .saturating_add(spread)
        .min(MAX_RETRY)
}

async fn handle_rate_limit<R, G, Q: GmailOpsRetryQueue>(
    ctx: &GmailOpsService<R, G, Q>,
    data: &GmailOpsPubsubMessage,
    error: EmailApiError,
    receives: u32,
) -> Failure {
    let reason = retry_reason(&error);
    reason.record();
    let retry_after = match &error {
        EmailApiError::RateLimited { retry_after, .. } => *retry_after,
        _ => None,
    };
    // A refusal on the primary queue is the write's first; on the retry
    // queue, each earlier delivery there was one more.
    let attempt = if ctx.retry_worker {
        receives.saturating_add(1)
    } else {
        1
    };
    let delay = retry_delay(retry_after, attempt, rand::random());
    let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
    tracing::Span::current()
        .record("retry.attempt", attempt)
        .record("retry.delay_ms", delay_ms);

    if rate_limit_route(ctx.retry_worker) == RateLimitRoute::RedeliverAfterDelay {
        tracing::info!(
            link_id = %data.link_id,
            error = %error,
            attempt,
            delay_ms,
            retry_reason = reason.as_str(),
            queue = queue_name(ctx.retry_worker),
            "Gmail API rate limited or unavailable in retry worker, message will be retried after its backoff"
        );
        return Failure {
            error: processing_error(error, true),
            retry_in: Some(delay),
        };
    }

    tracing::info!(
        link_id = %data.link_id,
        error = %error,
        delay_ms,
        retry_reason = reason.as_str(),
        queue = queue_name(ctx.retry_worker),
        "Gmail API rate limited or unavailable, moving message from primary queue to retry queue"
    );
    if let Err(enqueue_error) = ctx.retry_queue.enqueue(data.clone(), delay).await {
        return ProcessingError::Retryable(DetailedError {
            reason: FailureReason::SqsEnqueueFailed,
            source: enqueue_error
                .into_original()
                .context("Failed to enqueue gmail ops retry message"),
        })
        .into();
    }

    processing_error(error, false).into()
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
        RateLimitRoute::RedeliverAfterDelay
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
        | EmailApiError::ContentTooLarge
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
