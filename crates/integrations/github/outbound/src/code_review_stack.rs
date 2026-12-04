//! Complete native stack reads for installation-authorized background sync.

use github_core::models::GithubError;
use github_pull_requests_core::models::{
    CodeReviewReference, CodeReviewStack, CodeReviewStackItem, CodeReviewStackSource,
    CodeReviewStackStatus, RepositorySlug,
};
use macro_user_id::user_id::MacroUserIdStr;
use serde::Deserialize;
use std::{collections::BTreeSet, time::Duration};
use upstream_error::{UpstreamError, UpstreamFailure};
use {
    github_pull_requests_core::models::CodeReviewReference,
    github_pull_requests_core::models::CodeReviewStack,
    github_pull_requests_core::models::CodeReviewStackError,
    github_pull_requests_core::models::CodeReviewStackItem,
    github_pull_requests_core::models::CodeReviewStackSource,
    github_pull_requests_core::models::CodeReviewStackStatus,
    github_pull_requests_core::models::RepositorySlug,
    github_pull_requests_core::ports::CodeReviewStackProvider,
};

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
    let mut after: Option<String> = None;
    let mut seen_cursors = BTreeSet::new();
    let mut combined: Option<Stack> = None;
    let mut position = None;
    loop {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = http.post(format!("{api_base_url}/graphql"))
            .headers(headers).bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "Macro-Code-Review-Stack")
            .header("X-GitHub-Api-Version", "2026-03-10")
            .timeout(Duration::from_secs(15))
            .json(&serde_json::json!({"query":QUERY,"variables":{"owner":repository.owner,"repo":repository.name,"number":review.number,"after":after}}))
            .send().await.map_err(|error| upstream(UpstreamFailure::from_transport(&error)))?;
        if let Some(failure) = UpstreamFailure::from_status(response.status(), response.headers()) {
            return Err(upstream(failure));
        }
        if matches!(response.status().as_u16(), 401 | 403 | 404) {
            return Err(GithubError::RepositoryUnavailable);
        }
        let response = response
            .error_for_status()
            .map_err(|error| upstream(UpstreamFailure::from_transport(&error)))?;
        let result: Response = response
            .json()
            .await
            .map_err(|error| upstream(UpstreamFailure::from_transport(&error)))?;
        if !result.errors.is_empty() {
            return Err(invalid("GitHub returned a partial stack response"));
        }
        let pull_request = result
            .data
            .and_then(|data| data.repository)
            .and_then(|repo| repo.pull_request)
            .ok_or(GithubError::RepositoryUnavailable)?;
        let Some(mut page) = pull_request.stack.0 else {
            if combined.is_some() || pull_request.stack_entry.is_some() {
                return Err(invalid("stack disappeared during pagination"));
            }
            return Ok(None);
        };
        let current_position = pull_request
            .stack_entry
            .ok_or_else(|| invalid("stack position is missing"))?
            .position;
        if position.is_some_and(|value| value != current_position) {
            return Err(invalid("stack position changed during pagination"));
        }
        position = Some(current_position);
        let next = page.entries.page_info.clone();
        match &mut combined {
            None => combined = Some(page),
            Some(stack) => {
                if stack.id != page.id || stack.size != page.size {
                    return Err(invalid("stack changed during pagination"));
                }
                stack.entries.nodes.append(&mut page.entries.nodes);
            }
        }
        let count = combined
            .as_ref()
            .map_or(0, |stack| stack.entries.nodes.len());
        if count > 1000 {
            return Err(invalid("stack exceeds the complete-read limit"));
        }
        if !next.has_next_page {
            break;
        }
        let cursor = next
            .end_cursor
            .ok_or_else(|| invalid("stack pagination cursor is missing"))?;
        if count == 0 || seen_cursors.len() >= 9 || !seen_cursors.insert(cursor.clone()) {
            return Err(invalid("stack pagination did not advance"));
        }
        after = Some(cursor);
    }
    let stack = combined.ok_or_else(|| invalid("stack response is missing"))?;
    let result = stack.into_domain(
        review.number,
        position.ok_or_else(|| invalid("stack position is missing"))?,
    )?;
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
struct Response {
    data: Option<Data>,
    #[serde(default)]
    errors: Vec<serde_json::Value>,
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
    entries: Entries,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entries {
    nodes: Vec<Option<Entry>>,
    page_info: PageInfo,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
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
