//! Complete GraphQL review-thread and review-comment reads.

use std::time::Duration;

use serde::Deserialize;

use super::{GithubPullRequestComment, GithubPullRequestReviewThread, GithubPullRequestUser};
use crate::domain::models::{GithubError, GithubPullRequestReviewThreads, GraphqlFailureCategory};
use crate::outbound::graphql::{self, Connection};

const QUERY: &str = include_str!("review_threads.graphql");
const COMMENTS_QUERY: &str = include_str!("review_thread_comments.graphql");
const MAX_THREADS: usize = 1000;
const MAX_COMMENTS: usize = 10_000;
const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;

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
) -> Result<GithubPullRequestReviewThreads, GithubError> {
    tokio::time::timeout(
        Duration::from_secs(35),
        fetch_complete(client, base_url, token, owner, repo, number),
    )
    .await
    .map_err(|_| {
        GithubError::Upstream(upstream_error::UpstreamError {
            service: "GitHub",
            failure: upstream_error::UpstreamFailure::Unavailable,
        })
    })?
}

async fn fetch_complete(
    client: &reqwest::Client,
    base_url: &str,
    token: &str,
    owner: &str,
    repo: &str,
    number: u64,
) -> Result<GithubPullRequestReviewThreads, GithubError> {
    let (threads, (repository_id, mut total_bytes)) = graphql::paginate(
        10, MAX_THREADS, (None, 0), |after, (previous_id, total)| async move {
            let (data, bytes): (Data, usize) = graphql::execute_with_size(
                client, base_url, token, QUERY,
                serde_json::json!({ "owner": owner, "repo": repo, "number": number, "after": after }),
            ).await?;
            let total = count_bytes(total, bytes)?;
            let repository = data.repository.ok_or(GithubError::ReviewThreadUnavailable)?;
            if repository.database_id == 0 || previous_id.is_some_and(|id| id != repository.database_id) {
                return Err(GithubError::ReviewThreadUnavailable);
            }
            let connection = repository.pull_request.ok_or(GithubError::ReviewThreadUnavailable)?.review_threads;
            Ok((connection, (Some(repository.database_id), total)))
        },
    ).await.map_err(snapshot_error)?;
    let mut mapped_threads = Vec::with_capacity(threads.len());
    let mut all_comments = Vec::new();
    for thread in threads {
        let mut comment_ids = Vec::new();
        let thread_id = &thread.id;
        let (comments, (_, bytes)) = graphql::paginate(
            100,
            MAX_COMMENTS - all_comments.len(),
            (Some(thread.comments), total_bytes),
            |after, (first, total)| async move {
                if let Some(page) = first {
                    return Ok((page, (None, total)));
                }
                let (data, bytes): (CommentData, usize) = graphql::execute_with_size(
                    client,
                    base_url,
                    token,
                    COMMENTS_QUERY,
                    serde_json::json!({ "id": thread_id, "after": after }),
                )
                .await?;
                Ok((
                    data.node.ok_or_else(invalid)?.comments,
                    (None, count_bytes(total, bytes)?),
                ))
            },
        )
        .await
        .map_err(snapshot_error)?;
        total_bytes = bytes;
        for comment in comments {
            let id = comment.full_database_id.ok_or_else(invalid)?;
            comment_ids.push(id);
            all_comments.push(GithubPullRequestComment {
                id,
                body: comment.body,
                author_id: comment
                    .author
                    .as_ref()
                    .and_then(|author| author.full_database_id),
                author_login: comment.author.and_then(|author| {
                    let login = author.login?;
                    Some(
                        if author.kind.as_deref() == Some("Bot") && !login.ends_with("[bot]") {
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
        mapped_threads.push(GithubPullRequestReviewThread {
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
    let result = GithubPullRequestReviewThreads::new(
        repository_id.ok_or(GithubError::ReviewThreadUnavailable)?,
        mapped_threads,
        all_comments,
    )
    .ok_or(GithubError::ReviewThreadUnavailable)?;
    tracing::Span::current().record("threads", result.threads().len() as i64);
    tracing::Span::current().record("comments", result.comments().len() as i64);
    Ok(result)
}

fn invalid() -> GithubError {
    GithubError::Upstream(upstream_error::UpstreamError {
        service: "GitHub",
        failure: upstream_error::UpstreamFailure::InvalidResponse,
    })
}

fn snapshot_error(error: GithubError) -> GithubError {
    match error {
        GithubError::ReauthenticationRequired => GithubError::ReviewThreadUnavailable,
        GithubError::Graphql(failure) => match failure.category {
            GraphqlFailureCategory::NotFound
            | GraphqlFailureCategory::Forbidden
            | GraphqlFailureCategory::MissingData => GithubError::ReviewThreadUnavailable,
            GraphqlFailureCategory::LimitExceeded => GithubError::ReviewThreadSnapshotTooLarge,
            GraphqlFailureCategory::Other => invalid(),
        },
        other => other,
    }
}

fn count_bytes(total: usize, bytes: usize) -> Result<usize, GithubError> {
    let total = total.saturating_add(bytes);
    if total > MAX_TOTAL_BYTES {
        return Err(GithubError::ReviewThreadSnapshotTooLarge);
    }
    Ok(total)
}
