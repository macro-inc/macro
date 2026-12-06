//! Inline review-thread reconciliation following ordinary pull-request sync.

use super::*;

impl<
    D: DocumentService,
    R: GithubSyncRepo,
    C: GithubSyncClient,
    G: GithubPullRequestService,
    N: NotificationIngress,
    P: GithubSyncRealtime,
> GithubSyncServiceImpl<D, R, C, G, N, P>
{
    #[tracing::instrument(name = "github.review_threads.sync", skip_all,
        fields(repository_id = tracing::field::Empty, number = tracing::field::Empty,
            thread_count = tracing::field::Empty, comment_count = tracing::field::Empty,
            outcome = tracing::field::Empty, error_kind = tracing::field::Empty))]
    pub(super) async fn refresh_review_threads(
        &self,
        pull_request: &EnrichedGithubPullRequest,
        installation_id: Option<u64>,
    ) {
        let span = tracing::Span::current();
        let (Some(repository_id), Some(number), Some(installation_id)) = (
            pull_request
                .repository_id
                .and_then(|id| i64::try_from(id).ok())
                .filter(|id| *id > 0),
            i64::try_from(pull_request.number)
                .ok()
                .filter(|number| *number > 0),
            installation_id
                .and_then(|id| i64::try_from(id).ok())
                .filter(|id| *id > 0),
        ) else {
            span.record("outcome", "skipped");
            span.record("error_kind", "invalid_identity");
            return;
        };
        span.record("repository_id", repository_id);
        span.record("number", number);
        let fetched_at = match self
            .pull_request_service
            .claim_review_thread_fetch(repository_id, number)
            .await
        {
            Ok(Some(fetched_at)) => fetched_at,
            Ok(None) => {
                span.record("outcome", "skipped");
                span.record("error_kind", "cooldown_or_missing_row");
                return;
            }
            Err(_) => {
                span.record("outcome", "skipped");
                span.record("error_kind", "storage");
                tracing::warn!(error_kind = "storage", "review thread fetch skipped");
                return;
            }
        };
        let result = async {
            let token = self
                .generate_installation_access_token(
                    u64::try_from(installation_id)
                        .map_err(|error| GithubError::Internal(error.into()))?,
                )
                .await?;
            let snapshot = self
                .client
                .get_pull_request_review_threads(
                    &token.token,
                    &pull_request.owner,
                    &pull_request.repo,
                    pull_request.number,
                )
                .await?;
            if i64::try_from(snapshot.repository_id()).ok() != Some(repository_id) {
                return Err(GithubError::ReviewThreadUnavailable);
            }
            span.record("thread_count", snapshot.threads().len() as i64);
            span.record("comment_count", snapshot.comments().len() as i64);
            self.pull_request_service
                .store_review_threads(
                    repository_id,
                    number,
                    installation_id,
                    snapshot.threads(),
                    snapshot.comments(),
                    fetched_at,
                )
                .await
                .map_err(|error| GithubError::Internal(error.into()))
        }
        .await;
        let (outcome, error_kind) = match result {
            Ok(true) => ("updated", "none"),
            Ok(false) => ("unchanged", "none"),
            Err(GithubError::ReviewThreadSnapshotTooLarge) => ("skipped", "size_limit"),
            Err(GithubError::ReviewThreadUnavailable | GithubError::RepositoryUnavailable) => {
                ("skipped", "unavailable")
            }
            Err(GithubError::Forbidden) => ("skipped", "forbidden"),
            Err(GithubError::Upstream(upstream_error::UpstreamError {
                failure: upstream_error::UpstreamFailure::RateLimited { .. },
                ..
            })) => ("skipped", "rate_limit"),
            Err(GithubError::Upstream(_)) => ("skipped", "transient"),
            Err(_) => ("skipped", "storage"),
        };
        span.record("outcome", outcome);
        span.record("error_kind", error_kind);
        if error_kind != "none" {
            tracing::warn!(error_kind, "review thread fetch skipped");
        }
    }
}
