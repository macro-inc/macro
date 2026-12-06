//! Bounded GitHub GraphQL transport and reusable connection pagination.

use std::{collections::BTreeSet, future::Future, time::Duration};

use serde::{Deserialize, de::DeserializeOwned};
use upstream_error::{UpstreamError, UpstreamFailure};

use crate::domain::models::{GithubError, GraphqlFailure, GraphqlFailureCategory};

const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Deserialize)]
struct GraphqlResponse<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<GraphqlError>,
}

#[derive(Deserialize)]
struct GraphqlError {
    message: String,
    #[serde(rename = "type")]
    kind: Option<String>,
}

/// A GraphQL connection allows null nodes, which invalidate a complete snapshot.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Connection<T> {
    pub(crate) nodes: Vec<Option<T>>,
    pub(crate) page_info: PageInfo,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageInfo {
    pub(crate) has_next_page: bool,
    pub(crate) end_cursor: Option<String>,
}

fn upstream(failure: UpstreamFailure) -> GithubError {
    GithubError::Upstream(UpstreamError {
        service: "GitHub",
        failure,
    })
}

/// Fetch one page. Errors carry typed partial data for callers that explicitly recover it.
#[tracing::instrument(name = "github.graphql", skip_all)]
pub(crate) async fn execute<T: DeserializeOwned>(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    query: &str,
    variables: serde_json::Value,
) -> Result<T, GithubError> {
    execute_with_size(client, base, token, query, variables)
        .await
        .map(|(data, _)| data)
}

/// Fetch a page while reporting its byte length for aggregate read limits.
pub(crate) async fn execute_with_size<T: DeserializeOwned>(
    client: &reqwest::Client,
    base: &str,
    token: &str,
    query: &str,
    variables: serde_json::Value,
) -> Result<(T, usize), GithubError> {
    let mut headers = reqwest::header::HeaderMap::new();
    macro_tower_layers::inject_trace_headers(&mut headers);
    let mut response = client
        .post(format!("{base}/graphql"))
        .headers(headers)
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Macro-Auth-Service")
        .header("X-GitHub-Api-Version", "2026-03-10")
        .timeout(Duration::from_secs(15))
        .json(&serde_json::json!({"query": query, "variables": variables}))
        .send()
        .await
        .map_err(|error| upstream(UpstreamFailure::from_transport(&error)))?;
    let status = response.status();
    let headers = response.headers().clone();
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| upstream(UpstreamFailure::from_transport(&error)))?
    {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(GithubError::Graphql(GraphqlFailure::new(
                GraphqlFailureCategory::LimitExceeded,
                String::new(),
                None,
            )));
        }
        body.extend_from_slice(&chunk);
    }
    let text = String::from_utf8_lossy(&body);
    if let Some(failure) = super::github_http::throttling(status, &headers, &text) {
        return Err(upstream(failure));
    }
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(GithubError::ReauthenticationRequired);
    }
    if matches!(status.as_u16(), 403 | 404 | 410) {
        return Err(GithubError::Graphql(GraphqlFailure::new(
            if status == reqwest::StatusCode::FORBIDDEN {
                GraphqlFailureCategory::Forbidden
            } else {
                GraphqlFailureCategory::NotFound
            },
            String::new(),
            None,
        )));
    }
    if !status.is_success() {
        return Err(upstream(
            UpstreamFailure::from_status(status, &headers)
                .unwrap_or(UpstreamFailure::InvalidResponse),
        ));
    }
    let size = body.len();
    let result: GraphqlResponse<serde_json::Value> =
        serde_json::from_slice(&body).map_err(|_| upstream(UpstreamFailure::InvalidResponse))?;
    if result
        .errors
        .iter()
        .any(|error| error.kind.as_deref() == Some("RATE_LIMITED"))
    {
        return Err(upstream(UpstreamFailure::RateLimited {
            retry_after: super::github_http::retry_delay(&headers, true),
        }));
    }
    if !result.errors.is_empty() {
        let category = match result
            .errors
            .first()
            .and_then(|error| error.kind.as_deref())
        {
            Some("NOT_FOUND") => GraphqlFailureCategory::NotFound,
            Some("FORBIDDEN") => GraphqlFailureCategory::Forbidden,
            _ => GraphqlFailureCategory::Other,
        };
        let message = result
            .errors
            .into_iter()
            .next()
            .map_or_else(String::new, |error| error.message);
        return Err(GithubError::Graphql(GraphqlFailure::new(
            category,
            message,
            result.data,
        )));
    }
    let data = result.data.ok_or_else(|| {
        GithubError::Graphql(GraphqlFailure::new(
            GraphqlFailureCategory::MissingData,
            String::new(),
            None,
        ))
    })?;
    serde_json::from_value(data)
        .map(|data| (data, size))
        .map_err(|_| upstream(UpstreamFailure::InvalidResponse))
}

/// Accumulate bounded connection pages; a stalled cursor or null node rejects the read.
pub(crate) async fn paginate<T, S, F, Fut>(
    max_pages: usize,
    max_items: usize,
    mut state: S,
    mut fetch: F,
) -> Result<(Vec<T>, S), GithubError>
where
    F: FnMut(Option<String>, S) -> Fut,
    Fut: Future<Output = Result<(Connection<T>, S), GithubError>>,
{
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();
    let mut after = None;
    for _ in 0..max_pages {
        let (page, next_state) = fetch(after, state).await?;
        state = next_state;
        if items.len().saturating_add(page.nodes.len()) > max_items {
            return Err(GithubError::Graphql(GraphqlFailure::new(
                GraphqlFailureCategory::LimitExceeded,
                String::new(),
                None,
            )));
        }
        let count = page.nodes.len();
        for node in page.nodes {
            items.push(node.ok_or_else(|| upstream(UpstreamFailure::InvalidResponse))?);
        }
        if !page.page_info.has_next_page {
            return Ok((items, state));
        }
        let cursor = page
            .page_info
            .end_cursor
            .filter(|cursor| !cursor.is_empty())
            .ok_or_else(|| upstream(UpstreamFailure::InvalidResponse))?;
        if count == 0 || !seen.insert(cursor.clone()) {
            return Err(upstream(UpstreamFailure::InvalidResponse));
        }
        after = Some(cursor);
    }
    Err(upstream(UpstreamFailure::InvalidResponse))
}
