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
    repository_id: u64,
    threads: Vec<GithubPullRequestReviewThread>,
    comments: Vec<super::GithubPullRequestComment>,
}

impl GithubPullRequestReviewThreads {
    /// Build only complete bounded snapshots with unique thread and comment membership.
    pub fn new(
        repository_id: u64,
        threads: Vec<GithubPullRequestReviewThread>,
        comments: Vec<super::GithubPullRequestComment>,
    ) -> Option<Self> {
        if repository_id == 0 || threads.len() > 1000 || comments.len() > 10_000 {
            return None;
        }
        let mut thread_ids = std::collections::BTreeSet::new();
        let mut membership = std::collections::BTreeSet::new();
        for thread in &threads {
            if thread.id.is_empty() || !thread_ids.insert(&thread.id) {
                return None;
            }
            for id in &thread.comment_ids {
                if *id == 0 || !membership.insert(*id) {
                    return None;
                }
            }
        }
        let mut comment_ids = std::collections::BTreeSet::new();
        for comment in &comments {
            if comment.id == 0
                || comment.source != "review_comment"
                || !comment_ids.insert(comment.id)
            {
                return None;
            }
        }
        (membership == comment_ids).then_some(Self {
            repository_id,
            threads,
            comments,
        })
    }

    /// The numeric repository identity reported by GitHub.
    pub fn repository_id(&self) -> u64 {
        self.repository_id
    }
    /// Complete review threads and their memberships.
    pub fn threads(&self) -> &[GithubPullRequestReviewThread] {
        &self.threads
    }
    /// Review comments belonging to these threads.
    pub fn comments(&self) -> &[super::GithubPullRequestComment] {
        &self.comments
    }
}
