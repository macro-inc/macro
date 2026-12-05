//! Complete GraphQL review-thread and review-comment reads.

use std::collections::BTreeSet;
use std::time::Duration;

use anyhow::{Result, bail};
use serde::Deserialize;

use super::{GithubPullRequestComment, GithubPullRequestReviewThread, GithubPullRequestUser};
use crate::outbound::graphql::GraphqlResponse;

const QUERY: &str = include_str!("review_threads.graphql");
const COMMENTS_QUERY: &str = include_str!("review_thread_comments.graphql");
const MAX_THREADS: usize = 1000;
const MAX_COMMENTS: usize = 10_000;
const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
#[error("review-thread snapshot exceeds supported bounds")]
pub(crate) struct SnapshotLimitExceeded;

#[derive(Debug, thiserror::Error)]
#[error("review-thread target is unavailable")]
pub(crate) struct SnapshotUnavailable;

#[derive(Debug, thiserror::Error)]
#[error("review-thread provider rate limit")]
pub(crate) struct SnapshotRateLimited(pub(crate) Option<Duration>);

#[derive(Deserialize)]
struct Data {
    repository: Option<Repository>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    #[serde(rename = "databaseId")]
    database_id: u64,
    pull_request: Option<PullRequest>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullRequest {
    review_threads: Connection<Thread>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Connection<T> {
    nodes: Vec<Option<T>>,
    page_info: PageInfo,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Thread {
    id: String,
    is_resolved: bool,
    is_outdated: bool,
    resolved_by: Option<Actor>,
    path: String,
    line: Option<u64>,
    original_line: Option<u64>,
    comments: Connection<Comment>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Actor {
    #[serde(rename = "__typename", default)]
    kind: Option<String>,
    login: Option<String>,
    #[serde(default, deserialize_with = "database_id")]
    full_database_id: Option<u64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Comment {
    #[serde(default, deserialize_with = "database_id")]
    full_database_id: Option<u64>,
    body: String,
    author: Option<Actor>,
    author_association: Option<String>,
    url: Option<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    updated_at: Option<chrono::DateTime<chrono::Utc>>,
    reply_to: Option<NumericId>,
    pull_request_review: Option<NumericId>,
    path: Option<String>,
    line: Option<u64>,
    original_line: Option<u64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NumericId {
    #[serde(default, deserialize_with = "database_id")]
    full_database_id: Option<u64>,
}
#[derive(Deserialize)]
struct CommentData {
    node: Option<CommentNode>,
}
#[derive(Deserialize)]
struct CommentNode {
    comments: Connection<Comment>,
}
// GraphQL BigInt encodes fullDatabaseId as a string; User/Bot databaseId is an Int.
fn database_id<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    let Some(value) = value else {
        return Ok(None);
    };
    let id = match value {
        serde_json::Value::String(text) => text.parse::<u64>().ok(),
        serde_json::Value::Number(number) => number.as_u64(),
        _ => None,
    };
    id.filter(|id| *id > 0)
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom("expected a positive GitHub database ID"))
}

pub(crate) struct FetchedThreads {
    pub(crate) repository_id: u64,
    pub(crate) threads: Vec<GithubPullRequestReviewThread>,
    pub(crate) comments: Vec<GithubPullRequestComment>,
    pub(crate) participant_ids: BTreeSet<u64>,
}

/// A missing page, invalid cursor, or exceeded bound invalidates the whole observation.
// Error causes can contain provider content; callers record a fixed failure category.
#[tracing::instrument(name = "github.review_threads", skip_all, fields(number = number as i64, pages = tracing::field::Empty, threads = tracing::field::Empty, comments = tracing::field::Empty))]
pub(crate) async fn fetch(
    client: &reqwest::Client,
    base_url: &str,
    token: &str,
    owner: &str,
    repo: &str,
    number: u64,
) -> Result<FetchedThreads> {
    tokio::time::timeout(
        Duration::from_secs(35),
        fetch_complete(client, base_url, token, owner, repo, number),
    )
    .await
    .map_err(|_| anyhow::anyhow!("review thread fetch deadline exceeded"))?
}

async fn fetch_complete(
    client: &reqwest::Client,
    base_url: &str,
    token: &str,
    owner: &str,
    repo: &str,
    number: u64,
) -> Result<FetchedThreads> {
    let mut result = FetchedThreads {
        repository_id: 0,
        threads: Vec::new(),
        comments: Vec::new(),
        participant_ids: BTreeSet::new(),
    };
    let mut after: Option<String> = None;
    let mut seen = BTreeSet::new();
    let mut thread_ids = BTreeSet::new();
    let mut seen_comment_ids = BTreeSet::new();
    let mut pages = 0_i64;
    let mut total_bytes = 0;
    loop {
        let (answer, bytes): (GraphqlResponse<Data>, usize) = graphql(
            client,
            base_url,
            token,
            QUERY,
            serde_json::json!({
                "owner": owner, "repo": repo, "number": number, "after": after
            }),
        )
        .await?;
        let repository = answer
            .data
            .and_then(|data| data.repository)
            .ok_or(SnapshotUnavailable)?;
        if repository.database_id == 0
            || (result.repository_id != 0 && result.repository_id != repository.database_id)
        {
            return Err(SnapshotUnavailable.into());
        }
        result.repository_id = repository.database_id;
        let mut connection = repository
            .pull_request
            .ok_or(SnapshotUnavailable)?
            .review_threads;
        total_bytes += bytes;
        if total_bytes > MAX_TOTAL_BYTES {
            return Err(SnapshotLimitExceeded.into());
        }
        pages += 1;
        let next = next_cursor(&connection.page_info, connection.nodes.len(), &mut seen)?;
        if result.threads.len() + connection.nodes.len() > MAX_THREADS {
            return Err(SnapshotLimitExceeded.into());
        }
        for node in connection.nodes.drain(..) {
            let thread = node.ok_or_else(|| anyhow::anyhow!("review thread node is null"))?;
            if thread.id.is_empty() || !thread_ids.insert(thread.id.clone()) {
                bail!("review thread id missing or repeated");
            }
            let mut comment_ids = Vec::new();
            let mut comment_cursors = BTreeSet::new();
            let mut comments = thread.comments;
            loop {
                let next_comment = next_cursor(
                    &comments.page_info,
                    comments.nodes.len(),
                    &mut comment_cursors,
                )?;
                if result.comments.len() + comments.nodes.len() > MAX_COMMENTS {
                    return Err(SnapshotLimitExceeded.into());
                }
                for comment in comments.nodes {
                    let comment =
                        comment.ok_or_else(|| anyhow::anyhow!("review comment node is null"))?;
                    let id = comment
                        .full_database_id
                        .ok_or_else(|| anyhow::anyhow!("review comment numeric id missing"))?;
                    if !seen_comment_ids.insert(id) {
                        bail!("review comment id repeated");
                    }
                    comment_ids.push(id);
                    if let Some(author_id) = comment
                        .author
                        .as_ref()
                        .and_then(|author| author.full_database_id)
                    {
                        result.participant_ids.insert(author_id);
                    }
                    result.comments.push(GithubPullRequestComment {
                        id,
                        body: comment.body,
                        author_id: comment
                            .author
                            .as_ref()
                            .and_then(|author| author.full_database_id),
                        author_login: comment.author.and_then(|author| {
                            let login = author.login?;
                            Some(
                                if author.kind.as_deref() == Some("Bot")
                                    && !login.ends_with("[bot]")
                                {
                                    format!("{login}[bot]")
                                } else {
                                    login
                                },
                            )
                        }),
                        author_association: comment.author_association,
                        url: comment.url,
                        created_at: comment.created_at,
                        updated_at: comment.updated_at,
                        source: "review_comment".to_string(),
                        review_state: None,
                        in_reply_to_id: comment.reply_to.and_then(|reply| reply.full_database_id),
                        pull_request_review_id: comment
                            .pull_request_review
                            .and_then(|review| review.full_database_id),
                        path: comment.path,
                        line: comment.line,
                        original_line: comment.original_line,
                    });
                }
                let Some(cursor) = next_comment else { break };
                let (answer, bytes): (GraphqlResponse<CommentData>, usize) = graphql(
                    client,
                    base_url,
                    token,
                    COMMENTS_QUERY,
                    serde_json::json!({
                        "id": thread.id, "after": cursor
                    }),
                )
                .await?;
                total_bytes += bytes;
                if total_bytes > MAX_TOTAL_BYTES {
                    return Err(SnapshotLimitExceeded.into());
                }
                comments = answer
                    .data
                    .and_then(|data| data.node)
                    .ok_or_else(|| anyhow::anyhow!("review thread comments missing node"))?
                    .comments;
                pages += 1;
            }
            result.threads.push(GithubPullRequestReviewThread {
                id: thread.id,
                is_resolved: thread.is_resolved,
                is_outdated: thread.is_outdated,
                resolved_by: thread.resolved_by.and_then(|actor| {
                    Some(GithubPullRequestUser {
                        github_user_id: actor.full_database_id?.to_string(),
                        login: actor.login,
                    })
                }),
                path: thread.path,
                line: thread.line,
                original_line: thread.original_line,
                comment_ids,
            });
        }
        let Some(cursor) = next else { break };
        after = Some(cursor);
    }
    tracing::Span::current().record("pages", pages);
    tracing::Span::current().record("threads", result.threads.len() as i64);
    tracing::Span::current().record("comments", result.comments.len() as i64);
    Ok(result)
}

fn next_cursor(
    info: &PageInfo,
    count: usize,
    seen: &mut BTreeSet<String>,
) -> Result<Option<String>> {
    if !info.has_next_page {
        return Ok(None);
    }
    let cursor = info
        .end_cursor
        .as_ref()
        .filter(|cursor| !cursor.is_empty())
        .ok_or_else(|| anyhow::anyhow!("review pagination cursor missing"))?;
    if count == 0 || !seen.insert(cursor.clone()) {
        bail!("review pagination did not advance");
    }
    Ok(Some(cursor.clone()))
}

#[tracing::instrument(name = "github.review_threads.page", skip_all)]
async fn graphql<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    base_url: &str,
    token: &str,
    query: &str,
    variables: serde_json::Value,
) -> Result<(GraphqlResponse<T>, usize)> {
    let mut headers = reqwest::header::HeaderMap::new();
    macro_tower_layers::inject_trace_headers(&mut headers);
    let mut response = client
        .post(format!("{base_url}/graphql"))
        .headers(headers)
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", super::USER_AGENT)
        .timeout(Duration::from_secs(15))
        .json(&serde_json::json!({"query": query, "variables": variables}))
        .send()
        .await?;
    let status = response.status();
    let headers = response.headers().clone();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(SnapshotLimitExceeded.into());
        }
        body.extend_from_slice(&chunk);
    }
    if let Some(upstream_error::UpstreamFailure::RateLimited { retry_after }) =
        crate::outbound::github_http::throttling(status, &headers, &String::from_utf8_lossy(&body))
    {
        return Err(SnapshotRateLimited(retry_after).into());
    }
    if matches!(
        status,
        reqwest::StatusCode::NOT_FOUND
            | reqwest::StatusCode::GONE
            | reqwest::StatusCode::FORBIDDEN
            | reqwest::StatusCode::UNAUTHORIZED
    ) {
        return Err(SnapshotUnavailable.into());
    }
    if !status.is_success() {
        bail!("review GraphQL request failed with status {status}");
    }
    let length = body.len();
    let answer: GraphqlResponse<T> = serde_json::from_slice(&body)?;
    if answer
        .errors
        .iter()
        .any(|error| error.kind.as_deref() == Some("RATE_LIMITED"))
    {
        return Err(
            SnapshotRateLimited(crate::outbound::github_http::retry_delay(&headers, true)).into(),
        );
    }
    if answer
        .errors
        .iter()
        .any(|error| matches!(error.kind.as_deref(), Some("NOT_FOUND" | "FORBIDDEN")))
    {
        return Err(SnapshotUnavailable.into());
    }
    if !answer.errors.is_empty() {
        bail!("review GraphQL response contains errors");
    }
    Ok((answer, length))
}
