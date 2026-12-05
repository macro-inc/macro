//! GitHub review threads and their comment membership.

use serde::{Deserialize, Serialize};

use super::GithubPullRequestUser;

/// A complete review thread fetched from GitHub, without comment bodies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct GithubPullRequestReviewThread {
    /// The stable GitHub GraphQL node ID of the thread.
    pub id: String,
    /// Whether a reviewer resolved the thread.
    pub is_resolved: bool,
    /// Whether the thread refers to an outdated diff.
    pub is_outdated: bool,
    /// The resolving GitHub user, or null for an unresolved or unavailable user.
    pub resolved_by: Option<GithubPullRequestUser>,
    /// The repository-relative path of the thread's diff anchor.
    pub path: String,
    /// The current diff line, if GitHub still associates one with the thread.
    pub line: Option<u64>,
    /// The original diff line, retained after the diff changes.
    pub original_line: Option<u64>,
    /// Numeric IDs of comments in this thread, in GitHub's connection order.
    pub comment_ids: Vec<u64>,
}

/// One complete, identity-checked provider read of a pull request's review discussion.
#[derive(Debug, Clone)]
pub struct GithubPullRequestReviewThreads {
    /// Numeric repository identity reported by GitHub.
    pub repository_id: u64,
    /// Complete thread state and membership.
    pub threads: Vec<GithubPullRequestReviewThread>,
    /// Review comments used by the existing discussion projection.
    pub comments: Vec<super::GithubPullRequestComment>,
}

/// Validate complete bounded thread membership before committing provider data.
#[cfg(any(feature = "service", feature = "outbound", test))]
pub(crate) fn valid_review_threads(
    threads: &[GithubPullRequestReviewThread],
    comments: &[super::GithubPullRequestComment],
) -> bool {
    if threads.len() > 1000 || comments.len() > 10_000 {
        return false;
    }
    let thread_ids = threads
        .iter()
        .map(|thread| thread.id.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let members = threads
        .iter()
        .flat_map(|thread| thread.comment_ids.iter().copied())
        .collect::<std::collections::BTreeSet<_>>();
    let comment_ids = comments
        .iter()
        .map(|comment| comment.id)
        .collect::<std::collections::BTreeSet<_>>();
    thread_ids.len() == threads.len()
        && !thread_ids.contains("")
        && members.len()
            == threads
                .iter()
                .map(|thread| thread.comment_ids.len())
                .sum::<usize>()
        && comment_ids.len() == comments.len()
        && members == comment_ids
        && !members.contains(&0)
        && comments
            .iter()
            .all(|comment| comment.source == "review_comment")
}
