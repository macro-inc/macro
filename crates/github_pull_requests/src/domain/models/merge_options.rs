//! Repository merge policy and live pull request automatic merge state.

use serde::{Deserialize, Serialize};
use std::fmt;

/// How GitHub combines a pull request's commits into its base branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum GithubMergeMethod {
    /// A merge commit joining both histories.
    Merge,
    /// One squashed commit on the base branch.
    Squash,
    /// The pull request's commits replayed onto the base branch.
    Rebase,
}

impl GithubMergeMethod {
    /// The method as GitHub's `merge_method` request value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Squash => "squash",
            Self::Rebase => "rebase",
        }
    }
}

impl fmt::Display for GithubMergeMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Which merge methods a repository's settings allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GithubRepositoryMergeSettings {
    /// Merge commits are allowed.
    pub allow_merge_commit: bool,
    /// Squash merges are allowed.
    pub allow_squash_merge: bool,
    /// Rebase merges are allowed.
    pub allow_rebase_merge: bool,
    /// The viewer's GitHub default merge method.
    pub viewer_default_merge_method: Option<GithubMergeMethod>,
}

impl GithubRepositoryMergeSettings {
    /// Whether the repository currently permits a method.
    pub fn allows(self, method: GithubMergeMethod) -> bool {
        match method {
            GithubMergeMethod::Merge => self.allow_merge_commit,
            GithubMergeMethod::Squash => self.allow_squash_merge,
            GithubMergeMethod::Rebase => self.allow_rebase_merge,
        }
    }

    /// The viewer default when allowed, otherwise squash, merge, or rebase.
    pub fn default_method(self) -> Option<GithubMergeMethod> {
        if self
            .viewer_default_merge_method
            .is_some_and(|method| self.allows(method))
        {
            return self.viewer_default_merge_method;
        }
        [
            (self.allow_squash_merge, GithubMergeMethod::Squash),
            (self.allow_merge_commit, GithubMergeMethod::Merge),
            (self.allow_rebase_merge, GithubMergeMethod::Rebase),
        ]
        .into_iter()
        .find_map(|(allowed, method)| allowed.then_some(method))
    }
}

/// A viewer-authenticated snapshot of repository merge methods and PR state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct GithubPullRequestMergeOptions {
    /// Methods currently permitted by the repository.
    pub allowed_merge_methods: Vec<GithubMergeMethod>,
    /// Allowed viewer default, or the first allowed fallback.
    pub default_merge_method: Option<GithubMergeMethod>,
    /// Repository permits native auto-merge.
    pub auto_merge_allowed: bool,
    /// Current GitHub auto-merge request.
    pub auto_merge: Option<GithubAutoMerge>,
    /// Queue configuration and current entry.
    pub merge_queue: GithubMergeQueue,
    /// GitHub permits this viewer to enable auto-merge.
    pub viewer_can_enable_auto_merge: bool,
    /// GitHub permits this viewer to disable auto-merge.
    pub viewer_can_disable_auto_merge: bool,
}

/// Active native auto-merge request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct GithubAutoMerge {
    /// Selected merge method.
    pub merge_method: GithubMergeMethod,
    /// GitHub login of the enabler, when present.
    pub enabled_by_login: Option<String>,
}

/// Base branch queue and its PR membership.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct GithubMergeQueue {
    /// The base branch requires the queue.
    pub required: bool,
    /// Queue's configured merge method.
    pub merge_method: Option<GithubMergeMethod>,
    /// The current entry, if enqueued.
    pub entry: Option<GithubMergeQueueEntry>,
}

/// A PR's current queue entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct GithubMergeQueueEntry {
    /// Opaque GitHub entry ID.
    pub id: String,
    /// GitHub login of the enqueuer, when present.
    pub enqueued_by_login: Option<String>,
}

/// Enables or disables GitHub's native automatic merge or merge queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SetGithubPullRequestAutoMergeRequest {
    /// Repository owner.
    pub owner: String,
    /// Repository name.
    pub repo: String,
    /// Pull request number.
    pub number: u64,
    /// Whether to enable merging when ready.
    pub enabled: bool,
    /// Optional method, checked against current repository or queue configuration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_method: Option<GithubMergeMethod>,
}

/// GitHub-owned facts used internally to perform a native mutation.
#[derive(Debug, Clone)]
pub struct GithubMergeOptionsSnapshot {
    /// Public options.
    pub options: GithubPullRequestMergeOptions,
    /// Opaque GitHub PR ID.
    pub pull_request_id: String,
    /// Current head SHA, used as an optimistic concurrency check.
    pub head_oid: Option<String>,
}
