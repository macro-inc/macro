//! Durable review-thread invalidations and serialized live reconciliation.

use super::*;
use crate::domain::models::{
    ClaimedReviewThreadRefresh, REVIEW_THREAD_MAX_ATTEMPTS, REVIEW_THREAD_TIMEOUT,
    ReviewThreadRefreshRequest, ReviewThreadRetry,
};
use std::time::Duration;

#[derive(Clone, Copy)]
enum RefreshOutcome {
    Refreshed,
    Missing,
    NoSources,
}

#[derive(Debug, thiserror::Error)]
#[error("review-thread claim expired or its installation is paused")]
struct ClaimUnavailable;

/// Bounded exponential retries, starting at five seconds.
pub(super) fn transient_retry_delay(attempt: u32) -> Duration {
    Duration::from_secs(
        5_u64
            .saturating_mul(1_u64 << attempt.saturating_sub(1).min(6))
            .min(300),
    )
}

impl<
    D: DocumentService,
    R: GithubSyncRepo,
    C: GithubSyncClient,
    G: GithubPullRequestService,
    N: NotificationIngress,
    P: GithubSyncRealtime,
> GithubSyncServiceImpl<D, R, C, G, N, P>
{
    #[tracing::instrument(name = "github.review_threads.invalidate", skip_all,
        fields(repository_id = tracing::field::Empty, number = tracing::field::Empty), err)]
    pub(super) async fn register_review_thread_event(
        &self,
        event: &ValidatedGithubWebhookEvent,
    ) -> Result<(), GithubError> {
        if !matches!(event.action(), Some("resolved" | "unresolved"))
            || !event.is_associated_with_pull_request()
        {
            return Ok(());
        }
        let Some(repository_id) = event
            .payload
            .pointer("/repository/id")
            .and_then(serde_json::Value::as_u64)
            .and_then(|id| i64::try_from(id).ok())
            .filter(|id| *id > 0)
        else {
            return Ok(());
        };
        let (Some(number), Some(installation_id), Some(owner), Some(repo)) = (
            event
                .pull_number()
                .and_then(|n| i64::try_from(n).ok())
                .filter(|n| *n > 0),
            event.installation_id().filter(|id| *id > 0),
            event.repo_owner(),
            event.repo_name(),
        ) else {
            return Ok(());
        };
        tracing::Span::current().record("repository_id", repository_id);
        tracing::Span::current().record("number", number);
        self.repo
            .request_review_thread_refresh(&ReviewThreadRefreshRequest {
                repository_id,
                pull_number: number,
                installation_id,
                owner: owner.to_owned(),
                repo: repo.to_owned(),
                trace_id: macro_tower_layers::current_trace_id(),
                delay: Duration::ZERO,
            })
            .await
            .map_err(|error| GithubError::Internal(error.into()))
    }

    pub(super) fn review_thread_refresh_request(
        pull_request: &EnrichedGithubPullRequest,
        installation_id: u64,
        delay: Duration,
    ) -> Option<ReviewThreadRefreshRequest> {
        let repository_id = pull_request
            .repository_id
            .and_then(|id| i64::try_from(id).ok())
            .filter(|id| *id > 0)?;
        let pull_number = i64::try_from(pull_request.number).ok().filter(|n| *n > 0)?;
        Some(ReviewThreadRefreshRequest {
            repository_id,
            pull_number,
            installation_id,
            owner: pull_request.owner.clone(),
            repo: pull_request.repo.clone(),
            trace_id: macro_tower_layers::current_trace_id(),
            delay,
        })
    }

    pub(super) async fn request_review_thread_refresh_for(
        &self,
        pull_request: &EnrichedGithubPullRequest,
        installation_id: u64,
    ) -> Result<(), GithubError> {
        let Some(request) =
            Self::review_thread_refresh_request(pull_request, installation_id, Duration::ZERO)
        else {
            return Ok(());
        };
        self.repo
            .request_review_thread_refresh(&request)
            .await
            .map_err(|error| GithubError::Internal(error.into()))
    }

    #[tracing::instrument(name = "github.review_threads.refresh", skip_all,
        fields(repository_id = claim.request.repository_id, number = claim.request.pull_number,
            coalesced_event_count = claim.event_count, generation = claim.generation,
            attempt = claim.attempts as i64, requesting_trace_id = claim.request.trace_id.as_deref(),
            thread_count = tracing::field::Empty, comment_count = tracing::field::Empty,
            error_kind = tracing::field::Empty, outcome = tracing::field::Empty))]
    async fn process_review_thread_refresh(&self, claim: ClaimedReviewThreadRefresh) {
        let result = tokio::time::timeout(REVIEW_THREAD_TIMEOUT, async {
            let request = &claim.request;
            let number = u64::try_from(request.pull_number)
                .map_err(|error| GithubError::Internal(error.into()))?;
            let _guard = self
                .pull_request_service
                .lock_review_thread_sync(request.repository_id, request.pull_number)
                .await
                .map_err(|error| GithubError::Internal(error.into()))?;
            if !self
                .repo
                .review_thread_refresh_lease_valid(&claim)
                .await
                .map_err(|error| GithubError::Internal(error.into()))?
            {
                return Err(GithubError::Internal(ClaimUnavailable.into()));
            }
            let sources = self
                .repo
                .get_installation_sources(&request.installation_id.to_string())
                .await
                .map_err(|error| GithubError::Internal(error.into()))?;
            if sources.is_empty() {
                return Ok(RefreshOutcome::NoSources);
            }
            let token = self
                .generate_installation_access_token(request.installation_id)
                .await?;
            let snapshot = self
                .client
                .get_pull_request_review_threads(
                    &token.token,
                    &request.owner,
                    &request.repo,
                    number,
                )
                .await?;
            if i64::try_from(snapshot.repository_id).ok() != Some(request.repository_id) {
                return Err(GithubError::ReviewThreadUnavailable);
            }
            tracing::Span::current().record("thread_count", snapshot.threads.len() as i64);
            tracing::Span::current().record("comment_count", snapshot.comments.len() as i64);
            if !self
                .repo
                .review_thread_refresh_lease_valid(&claim)
                .await
                .map_err(|error| GithubError::Internal(error.into()))?
            {
                return Err(GithubError::Internal(ClaimUnavailable.into()));
            }
            let stored = self
                .pull_request_service
                .update_review_threads(
                    request.repository_id,
                    request.pull_number,
                    i64::try_from(request.installation_id)
                        .map_err(|error| GithubError::Internal(error.into()))?,
                    &snapshot.threads,
                    &snapshot.comments,
                    claim.claimed_at,
                )
                .await
                .map_err(|error| GithubError::Internal(error.into()))?;
            Ok(if stored {
                RefreshOutcome::Refreshed
            } else {
                RefreshOutcome::Missing
            })
        })
        .await;
        let (outcome, error_kind, mut retry_after) = match result {
            Ok(Ok(RefreshOutcome::Refreshed)) => ("refreshed", "none", None),
            Ok(Ok(RefreshOutcome::Missing)) => ("dropped", "missing_row", None),
            Ok(Ok(RefreshOutcome::NoSources)) => ("dropped", "no_sources", None),
            Ok(Err(
                GithubError::ReviewThreadUnavailable
                | GithubError::RepositoryUnavailable
                | GithubError::Forbidden,
            )) => ("dropped", "gone", None),
            Ok(Err(GithubError::ReviewThreadSnapshotTooLarge)) => ("dropped", "size_limit", None),
            Ok(Err(GithubError::Upstream(upstream_error::UpstreamError {
                failure: upstream_error::UpstreamFailure::RateLimited { retry_after },
                ..
            }))) => (
                "retry",
                "rate_limited",
                Some(ReviewThreadRetry::RateLimited(
                    retry_after
                        .unwrap_or(Duration::from_secs(60))
                        .max(Duration::from_secs(1)),
                )),
            ),
            Ok(Err(GithubError::Upstream(_))) => (
                "retry",
                "upstream",
                Some(ReviewThreadRetry::Transient(transient_retry_delay(
                    claim.attempts,
                ))),
            ),
            Ok(Err(GithubError::Internal(error))) if error.is::<ClaimUnavailable>() => (
                "retry",
                "claim_unavailable",
                Some(ReviewThreadRetry::Transient(transient_retry_delay(
                    claim.attempts,
                ))),
            ),
            Ok(Err(_)) => (
                "retry",
                "storage",
                Some(ReviewThreadRetry::Transient(transient_retry_delay(
                    claim.attempts,
                ))),
            ),
            Err(_) => (
                "retry",
                "timeout",
                Some(ReviewThreadRetry::Transient(transient_retry_delay(
                    claim.attempts,
                ))),
            ),
        };
        let outcome = if matches!(retry_after, Some(ReviewThreadRetry::Transient(_)))
            && claim.attempts >= REVIEW_THREAD_MAX_ATTEMPTS
        {
            retry_after = None;
            tracing::error!(error_kind, "review thread refresh exhausted its attempts");
            "exhausted"
        } else {
            outcome
        };
        tracing::Span::current().record("outcome", outcome);
        tracing::Span::current().record("error_kind", error_kind);
        if retry_after.is_some() {
            tracing::warn!(error_kind, "review thread refresh remains pending");
        }
        if self
            .repo
            .finish_review_thread_refresh(&claim, retry_after)
            .await
            .is_err()
        {
            tracing::error!(
                error_kind = "queue_completion_failed",
                "review thread lease will expire"
            );
        }
    }

    /// One slot claims one job; other slots never wait for this provider read.
    pub(super) async fn process_due_review_threads(&self) -> Result<usize, GithubError> {
        let claims = self
            .repo
            .claim_review_thread_refreshes(1)
            .await
            .map_err(|error| GithubError::Internal(error.into()))?;
        let count = claims.len();
        for claim in claims {
            self.process_review_thread_refresh(claim).await;
        }
        Ok(count)
    }
}
