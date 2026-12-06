//! Complete native stack reads for installation-authorized background sync.

use super::graphql::{self, Connection};
use crate::domain::models::GithubError;
use github_pull_requests::domain::models::{
    CodeReviewReference, CodeReviewStack, CodeReviewStackItem, CodeReviewStackSource,
    CodeReviewStackStatus, RepositorySlug,
};
use serde::Deserialize;
use std::{collections::BTreeSet, time::Duration};
use upstream_error::{UpstreamError, UpstreamFailure};

const QUERY: &str = "query($owner:String!,$repo:String!,$number:Int!,$after:String){repository(owner:$owner,name:$repo){pullRequest(number:$number){stackEntry{position} stack{id size entries(first:100,after:$after){nodes{position pullRequest{id number title state isDraft url}}pageInfo{hasNextPage endCursor}}}}}}";

/// Reuse the installation token already acquired by the sync operation.
#[tracing::instrument(name = "github.code_review_stack", skip_all, fields(items = tracing::field::Empty), err)]
pub(crate) async fn read_stack(
    http: &reqwest::Client,
    api_base_url: &str,
    token: &str,
    review: &CodeReviewReference,
) -> Result<Option<CodeReviewStack>, GithubError> {
    tokio::time::timeout(
        Duration::from_secs(30),
        read_pages(http, api_base_url, token, review),
    )
    .await
    .map_err(|_| upstream(UpstreamFailure::Unavailable))?
}

async fn read_pages(
    http: &reqwest::Client,
    api_base_url: &str,
    token: &str,
    review: &CodeReviewReference,
) -> Result<Option<CodeReviewStack>, GithubError> {
    let repository =
        RepositorySlug::parse(&review.repository).ok_or(GithubError::RepositoryUnavailable)?;
    let (nodes, identity) =
        graphql::paginate(10, 1000, None::<(String, usize, u32)>, |after, identity| {
            let repository = &repository;
            async move {
                let data: Data = graphql::execute(
                    http,
                    api_base_url,
                    token,
                    QUERY,
                    serde_json::json!({"owner": repository.owner, "repo": repository.name,
                        "number": review.number, "after": after}),
                )
                .await
                .map_err(|error| match error {
                    GithubError::ReauthenticationRequired => GithubError::RepositoryUnavailable,
                    GithubError::Graphql(failure)
                        if matches!(
                            failure.category,
                            crate::domain::models::GraphqlFailureCategory::NotFound
                                | crate::domain::models::GraphqlFailureCategory::Forbidden
                                | crate::domain::models::GraphqlFailureCategory::MissingData
                        ) =>
                    {
                        GithubError::RepositoryUnavailable
                    }
                    GithubError::Graphql(_) => invalid("GitHub returned a partial stack response"),
                    other => other,
                })?;
                let pull_request = data
                    .repository
                    .and_then(|repo| repo.pull_request)
                    .ok_or(GithubError::RepositoryUnavailable)?;
                let Some(stack) = pull_request.stack.0 else {
                    if identity.is_some() || pull_request.stack_entry.is_some() {
                        return Err(invalid("stack disappeared during pagination"));
                    }
                    return Ok((
                        Connection {
                            nodes: Vec::new(),
                            page_info: graphql::PageInfo {
                                has_next_page: false,
                                end_cursor: None,
                            },
                        },
                        None,
                    ));
                };
                let position = pull_request
                    .stack_entry
                    .ok_or_else(|| invalid("stack position is missing"))?
                    .position;
                if let Some((id, size, previous_position)) = &identity
                    && (id != &stack.id || *size != stack.size || *previous_position != position)
                {
                    return Err(invalid("stack changed during pagination"));
                }
                Ok((stack.entries, Some((stack.id, stack.size, position))))
            }
        })
        .await
        .map_err(|error| match error {
            GithubError::Graphql(_) => invalid("stack exceeds the complete-read limit"),
            other => other,
        })?;
    let Some((id, size, position)) = identity else {
        return Ok(None);
    };
    let stack = Stack {
        id,
        size,
        entries: Connection {
            nodes: nodes.into_iter().map(Some).collect(),
            page_info: graphql::PageInfo {
                has_next_page: false,
                end_cursor: None,
            },
        },
    };
    let result = stack.into_domain(review.number, position)?;
    tracing::Span::current().record("items", result.items.len() as i64);
    Ok(Some(result))
}

fn invalid(message: &str) -> GithubError {
    tracing::warn!(reason = message, "invalid native stack response");
    upstream(UpstreamFailure::InvalidResponse)
}

fn upstream(failure: UpstreamFailure) -> GithubError {
    GithubError::Upstream(UpstreamError {
        service: "GitHub",
        failure,
    })
}

#[derive(Deserialize)]
struct Data {
    repository: Option<Repository>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_request: Option<PullRequest>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullRequest {
    stack: NullableStack,
    stack_entry: Option<Position>,
}
#[derive(Deserialize)]
#[serde(transparent)]
struct NullableStack(Option<Stack>);
#[derive(Deserialize)]
struct Position {
    position: u32,
}
#[derive(Deserialize)]
pub(crate) struct Stack {
    id: String,
    size: usize,
    entries: Connection<Entry>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    position: u32,
    pull_request: Option<Item>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    number: u64,
    title: String,
    state: String,
    is_draft: bool,
    url: String,
}

impl Stack {
    pub(crate) fn into_domain(
        self,
        number: u64,
        position: u32,
    ) -> Result<CodeReviewStack, GithubError> {
        if self.id.is_empty()
            || self.size == 0
            || self.size > 1000
            || self.entries.nodes.len() != self.size
        {
            return Err(invalid("stack is incomplete"));
        }
        let mut ordered = Vec::with_capacity(self.size);
        for entry in self.entries.nodes {
            let entry = entry.ok_or_else(|| invalid("stack contains an unavailable entry"))?;
            ordered.push(entry);
        }
        ordered.sort_by_key(|entry| entry.position);
        let mut identities = BTreeSet::new();
        let mut numbers = BTreeSet::new();
        let mut items = Vec::with_capacity(ordered.len());
        for (index, entry) in ordered.into_iter().enumerate() {
            if usize::try_from(entry.position).ok() != Some(index + 1) {
                return Err(invalid("stack positions are inconsistent"));
            }
            let item = entry
                .pull_request
                .ok_or_else(|| invalid("stack contains an inaccessible review"))?;
            if item.id.is_empty()
                || !identities.insert(item.id.clone())
                || !numbers.insert(item.number)
            {
                return Err(invalid("stack contains duplicate reviews"));
            }
            let status = match item.state.as_str() {
                "MERGED" => CodeReviewStackStatus::Merged,
                "CLOSED" => CodeReviewStackStatus::Closed,
                "OPEN" if item.is_draft => CodeReviewStackStatus::Draft,
                "OPEN" => CodeReviewStackStatus::Open,
                _ => return Err(invalid("stack contains an unknown review state")),
            };
            items.push(CodeReviewStackItem {
                provider_id: item.id,
                macro_pr_id: None,
                number: item.number,
                title: item.title,
                status,
                url: item.url,
            });
        }
        let index = usize::try_from(position)
            .ok()
            .and_then(|value| value.checked_sub(1))
            .ok_or_else(|| invalid("current stack position is invalid"))?;
        if items.get(index).is_none_or(|item| item.number != number) {
            return Err(invalid("current review does not match its stack position"));
        }
        Ok(CodeReviewStack {
            id: self.id,
            source: CodeReviewStackSource::ProviderNative,
            position,
            items,
        })
    }
}
