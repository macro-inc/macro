//! Durable review-thread invalidations and serialized live reconciliation.

use super::*;
use crate::domain::models::{ClaimedReviewThreadRefresh, ReviewThreadRefreshRequest};
use std::time::Duration;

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
        if !matches!(event.action(), Some("resolved" | "unresolved")) {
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
                .and_then(|number| i64::try_from(number).ok())
                .filter(|number| *number > 0),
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
            })
            .await
            .map_err(|error| GithubError::Internal(error.into()))
    }

    pub(super) async fn request_review_thread_refresh_for(
        &self,
        pull_request: &EnrichedGithubPullRequest,
        installation_id: u64,
    ) -> Result<(), GithubError> {
        let Some(repository_id) = pull_request
            .repository_id
            .and_then(|id| i64::try_from(id).ok())
            .filter(|id| *id > 0)
        else {
            return Ok(());
        };
        let number = i64::try_from(pull_request.number)
            .map_err(|error| GithubError::Internal(error.into()))?;
        self.repo
            .request_review_thread_refresh(&ReviewThreadRefreshRequest {
                repository_id,
                pull_number: number,
                installation_id,
                owner: pull_request.owner.clone(),
                repo: pull_request.repo.clone(),
            })
            .await
            .map_err(|error| GithubError::Internal(error.into()))
    }

    #[tracing::instrument(name = "github.review_threads.refresh", skip_all,
        fields(repository_id = claim.request.repository_id, number = claim.request.pull_number,
            coalesced_event_count = claim.event_count, generation = claim.generation,
            thread_count = tracing::field::Empty, comment_count = tracing::field::Empty,
            outcome = tracing::field::Empty))]
    async fn process_review_thread_refresh(&self, claim: ClaimedReviewThreadRefresh) {
        let result = tokio::time::timeout(Duration::from_secs(45), async {
            let request = &claim.request;
            let number = u64::try_from(request.pull_number)
                .map_err(|error| GithubError::Internal(error.into()))?;
            // Serialize reads as well as writes. A replacement lease cannot publish
            // a newer read before this guard drops, even if this worker pauses.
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
                return Err(GithubError::Internal(anyhow::anyhow!(
                    "review thread lease expired"
                )));
            }
            let sources = self
                .repo
                .get_installation_sources(&request.installation_id.to_string())
                .await
                .map_err(|error| GithubError::Internal(error.into()))?;
            if sources.is_empty() {
                return Ok(());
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
                return Err(GithubError::Internal(anyhow::anyhow!(
                    "review thread repository identity changed"
                )));
            }
            tracing::Span::current().record("thread_count", snapshot.threads.len() as i64);
            tracing::Span::current().record("comment_count", snapshot.comments.len() as i64);
            if !self
                .repo
                .review_thread_refresh_lease_valid(&claim)
                .await
                .map_err(|error| GithubError::Internal(error.into()))?
            {
                return Err(GithubError::Internal(anyhow::anyhow!(
                    "review thread lease expired"
                )));
            }
            let key = format!("{}/{}/pull/{}", request.owner, request.repo, number);
            let stored_sources: std::collections::HashSet<_> = self
                .pull_request_service
                .stored_sources(&key)
                .await
                .map_err(|error| GithubError::Internal(error.into()))?
                .into_iter()
                .collect();
            let missing_sources: Vec<_> = sources
                .iter()
                .filter(|source| {
                    !stored_sources.contains(&foreign_entity::domain::models::SourceId::new(
                        source.source_id(),
                        source.source_type(),
                    ))
                })
                .cloned()
                .collect();
            // Ensure every installation source has a record before publishing the snapshot.
            // A partial bootstrap can leave the PR-level row present on the next retry.
            let mut record = EnrichedGithubPullRequest::from_reference(
                crate::domain::models::GithubPullRequestNumber {
                    owner: request.owner.clone(),
                    repo: request.repo.clone(),
                    number,
                }
                .to_reference(),
            );
            record.repository_id = Some(snapshot.repository_id);
            record.participant_github_user_ids = Some(
                snapshot
                    .comments
                    .iter()
                    .filter_map(|comment| comment.author_id)
                    .map(|id| id.to_string())
                    .collect(),
            );
            let upserts = self
                .upsert_enriched_pull_request_foreign_entities(record.clone(), &missing_sources)
                .await;
            let stored_sources: std::collections::HashSet<_> =
                upserts.iter().map(|upsert| &upsert.source).collect();
            if missing_sources
                .iter()
                .any(|source| !stored_sources.contains(source))
            {
                return Err(GithubError::Internal(anyhow::anyhow!(
                    "review thread source record creation failed"
                )));
            }
            let stored = self
                .pull_request_service
                .update_review_threads(
                    request.repository_id,
                    request.pull_number,
                    &snapshot.threads,
                    &snapshot.comments,
                    claim.claimed_at,
                )
                .await
                .map_err(|error| GithubError::Internal(error.into()))?;
            if !stored {
                // A source record can survive a failed typed-row write. Recreate the
                // typed row through the normal upsert even when every source exists.
                let upserts = self
                    .upsert_enriched_pull_request_foreign_entities(record, &sources)
                    .await;
                let stored_sources: std::collections::HashSet<_> =
                    upserts.iter().map(|upsert| &upsert.source).collect();
                if sources
                    .iter()
                    .any(|source| !stored_sources.contains(source))
                    || !self
                        .pull_request_service
                        .update_review_threads(
                            request.repository_id,
                            request.pull_number,
                            &snapshot.threads,
                            &snapshot.comments,
                            claim.claimed_at,
                        )
                        .await
                        .map_err(|error| GithubError::Internal(error.into()))?
                {
                    return Err(GithubError::Internal(anyhow::anyhow!(
                        "review thread record creation failed"
                    )));
                }
            }
            Ok(())
        })
        .await;
        let success = matches!(result, Ok(Ok(())));
        let oversized = matches!(result, Ok(Err(GithubError::ReviewThreadSnapshotTooLarge)));
        let complete = success || oversized;
        tracing::Span::current().record(
            "outcome",
            if oversized {
                "size_limit"
            } else if success {
                "updated"
            } else {
                "retry"
            },
        );
        if !complete {
            // Provider errors can contain request or comment content.
            tracing::warn!(
                error_kind = "refresh_failed",
                "review thread refresh remains pending"
            );
        }
        if self
            .repo
            .finish_review_thread_refresh(&claim, complete)
            .await
            .is_err()
        {
            tracing::error!(
                error_kind = "queue_completion_failed",
                "review thread lease will expire"
            );
        }
    }

    pub(super) async fn process_due_review_threads(&self) -> Result<usize, GithubError> {
        let mut claims = self
            .repo
            .claim_review_thread_refreshes(4)
            .await
            .map_err(|error| GithubError::Internal(error.into()))?
            .into_iter();
        let count = claims.len();
        let (first, second, third, fourth) =
            (claims.next(), claims.next(), claims.next(), claims.next());
        tokio::join!(
            async {
                if let Some(claim) = first {
                    self.process_review_thread_refresh(claim).await;
                }
            },
            async {
                if let Some(claim) = second {
                    self.process_review_thread_refresh(claim).await;
                }
            },
            async {
                if let Some(claim) = third {
                    self.process_review_thread_refresh(claim).await;
                }
            },
            async {
                if let Some(claim) = fourth {
                    self.process_review_thread_refresh(claim).await;
                }
            },
        );
        Ok(count)
    }
}
