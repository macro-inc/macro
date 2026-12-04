//! Reconcile complete native stack snapshots outside the PR read path.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use github_pull_requests::domain::{
    models::{CodeReviewReference, CodeReviewStack, GithubPullRequestStackUpdate},
    ports::GithubPullRequestService,
};

use crate::domain::{models::GithubError, ports::GithubSyncClient};

const MAX_AFFECTED_PULL_REQUESTS: usize = 2000;
const STACK_SYNC_TIMEOUT: Duration = Duration::from_secs(90);

/// Serialize repository stack reads and writes, including overlapping webhook deliveries.
/// Failure preserves all previous snapshots instead of publishing a partial reconciliation.
#[tracing::instrument(
    name = "github.pull_request.stack_sync",
    skip_all,
    fields(pull_request_number = review.number as i64, items = tracing::field::Empty, outcome = tracing::field::Empty),
    err
)]
pub(crate) async fn sync_pull_request_stack<G: GithubPullRequestService, C: GithubSyncClient>(
    service: &G,
    client: &C,
    token: &str,
    review: &CodeReviewReference,
    repository_id: Option<u64>,
) -> Result<BTreeSet<u64>, GithubError> {
    let repository_id = repository_id
        .and_then(|id| i64::try_from(id).ok())
        .filter(|id| *id > 0)
        .ok_or_else(|| invalid("missing or invalid repository identity"))?;
    let result = tokio::time::timeout(
        STACK_SYNC_TIMEOUT,
        reconcile(service, client, token, review, repository_id),
    )
    .await
    .map_err(|_| {
        GithubError::Upstream(upstream_error::UpstreamError {
            service: "GitHub",
            failure: upstream_error::UpstreamFailure::Unavailable,
        })
    })
    .and_then(|result| result);
    tracing::Span::current().record("outcome", if result.is_ok() { "updated" } else { "error" });
    result
}

async fn reconcile<G: GithubPullRequestService, C: GithubSyncClient>(
    service: &G,
    client: &C,
    token: &str,
    review: &CodeReviewReference,
    repository_id: i64,
) -> Result<BTreeSet<u64>, GithubError> {
    let _guard = service
        .lock_stack_sync(&review.repository)
        .await
        .map_err(storage_error)?;
    let mut pending = BTreeSet::from([review.number]);
    let mut discovered = pending.clone();
    let mut updates = BTreeMap::<u64, Option<CodeReviewStack>>::new();
    let mut stored_keys = BTreeMap::new();
    while let Some(number) = pending.pop_first() {
        if updates.contains_key(&number) {
            continue;
        }
        let reference = CodeReviewReference {
            repository: review.repository.clone(),
            number,
        };
        let previous = service
            .stored_stacks(repository_id, &[key(&reference, number)])
            .await
            .map_err(storage_error)?;
        for (stored_key, stack) in previous {
            stored_keys.insert(stored_key.to_ascii_lowercase(), stored_key);
            enqueue_previous(stack.as_ref(), &mut pending, &mut discovered)?;
        }
        let current = client.get_pull_request_stack(token, &reference).await?;
        match current {
            None => {
                updates.insert(number, None);
            }
            Some(mut stack) => {
                validate(&stack, number)?;
                for item in &mut stack.items {
                    // Provider values never grant access to a Macro record.
                    item.macro_pr_id = None;
                }
                let keys = stack
                    .items
                    .iter()
                    .map(|item| key(review, item.number))
                    .collect::<Vec<_>>();
                let previous = service
                    .stored_stacks(repository_id, &keys)
                    .await
                    .map_err(storage_error)?;
                for (stored_key, old) in previous {
                    stored_keys.insert(stored_key.to_ascii_lowercase(), stored_key);
                    enqueue_previous(old.as_ref(), &mut pending, &mut discovered)?;
                }
                for (position, item) in stack.items.iter().enumerate() {
                    discovered.insert(item.number);
                    let mut member = stack.clone();
                    member.position = (position + 1) as u32;
                    if let Some(existing) = updates.get(&item.number)
                        && existing.as_ref() != Some(&member)
                    {
                        return Err(invalid("native stacks changed during reconciliation"));
                    }
                    updates.insert(item.number, Some(member));
                }
            }
        }
        if discovered.len() > MAX_AFFECTED_PULL_REQUESTS {
            return Err(invalid(
                "stack reconciliation exceeds the affected-PR limit",
            ));
        }
    }
    let touched = updates.keys().copied().collect::<BTreeSet<_>>();
    let updates = updates
        .into_iter()
        .map(|(number, stack)| {
            let incoming_key = key(review, number);
            GithubPullRequestStackUpdate {
                github_key: stored_keys
                    .remove(&incoming_key.to_ascii_lowercase())
                    .unwrap_or(incoming_key),
                stack,
            }
        })
        .collect::<Vec<_>>();
    service
        .update_stacks(repository_id, &updates)
        .await
        .map_err(storage_error)?;
    tracing::Span::current().record("items", touched.len() as i64);
    Ok(touched)
}

fn enqueue_previous(
    stack: Option<&CodeReviewStack>,
    pending: &mut BTreeSet<u64>,
    discovered: &mut BTreeSet<u64>,
) -> Result<(), GithubError> {
    let Some(stack) = stack else { return Ok(()) };
    if stack.items.len() > 1000 {
        return Err(invalid("stored stack exceeds the complete-read limit"));
    }
    for item in &stack.items {
        pending.insert(item.number);
        discovered.insert(item.number);
    }
    if discovered.len() > MAX_AFFECTED_PULL_REQUESTS {
        return Err(invalid(
            "stack reconciliation exceeds the affected-PR limit",
        ));
    }
    Ok(())
}

fn validate(stack: &CodeReviewStack, number: u64) -> Result<(), GithubError> {
    if stack.id.is_empty()
        || stack.items.is_empty()
        || stack.items.len() > 1000
        || stack.position == 0
        || stack
            .items
            .get(stack.position as usize - 1)
            .is_none_or(|item| item.number != number)
    {
        return Err(invalid(
            "native stack is incomplete or has an invalid position",
        ));
    }
    let mut numbers = BTreeSet::new();
    let mut identities = BTreeSet::new();
    for item in &stack.items {
        if item.number == 0
            || item.provider_id.is_empty()
            || !numbers.insert(item.number)
            || !identities.insert(&item.provider_id)
        {
            return Err(invalid("native stack has invalid or duplicate members"));
        }
    }
    Ok(())
}

fn key(review: &CodeReviewReference, number: u64) -> String {
    format!("{}/pull/{number}", review.repository)
}

fn invalid(message: &str) -> GithubError {
    tracing::warn!(reason = message, "invalid native stack snapshot");
    GithubError::Upstream(upstream_error::UpstreamError {
        service: "GitHub",
        failure: upstream_error::UpstreamFailure::InvalidResponse,
    })
}

fn storage_error(
    error: github_pull_requests::domain::models::GithubPullRequestError,
) -> GithubError {
    GithubError::Internal(error.into())
}
