//! Domain models for GitHub pull request records.

#[cfg(test)]
mod test;

mod changes;
mod code_review_stack;
mod diff;
mod index;
mod key;
mod merge_options;
mod pull_request;
mod review_thread;
mod update;

use chrono::{DateTime, Utc};
use foreign_entity::domain::models::{ForeignEntity, ForeignEntityError, SourceId};
use git_patch::wire::GitRefDto;

pub use changes::{
    GithubPullRequestChangesError, GithubPullRequestChangeset, changeset_id, changeset_patch_key,
    github_key_of,
};
pub use code_review_stack::{
    CodeReviewReference, CodeReviewStack, CodeReviewStackItem, CodeReviewStackSource,
    CodeReviewStackStatus, GithubPullRequestStackUpdate,
};
pub use diff::{
    ChangesetRange, GitRef, GithubPullRequestDiff, GithubPullRequestDiffError, PullRequestRef,
    RepositorySlug,
};
pub use index::{PullRequestIndexOutcome, PullRequestIndexRecord, PullRequestIndexSummary};
pub use key::GithubKey;
pub use merge_options::{
    GithubAsyncMergeAction, GithubAsyncMergeResult, GithubAsyncMergeSubmission, GithubAutoMerge,
    GithubMergeMethod, GithubMergeOptionsSnapshot, GithubMergeQueue, GithubMergeQueueEntry,
    GithubPullRequestMergeOptions, GithubRepositoryMergeSettings, ReadGithubPullRequestMergeStatus,
    SetGithubPullRequestAutoMergeRequest,
};
pub use pull_request::{
    EnrichGithubPullRequestsProxyRequest, EnrichGithubPullRequestsResponse,
    EnrichedGithubPullRequest, GITHUB_PULL_REQUEST_FOREIGN_ENTITY_SOURCE, GithubMergeOutcome,
    GithubMergeRejection, GithubPullRequestCheckRun, GithubPullRequestComment,
    GithubPullRequestDetails, GithubPullRequestLabel, GithubPullRequestMerge,
    GithubPullRequestMergeability, GithubPullRequestMergeabilityEntry,
    GithubPullRequestMergeabilityRequest, GithubPullRequestMergeabilityResponse,
    GithubPullRequestNumber, GithubPullRequestRef, GithubPullRequestReview,
    GithubPullRequestReviewDecision, GithubPullRequestReviewState, GithubPullRequestStatus,
    GithubPullRequestUser, MergeGithubPullRequestRequest, MergeGithubPullRequestResponse,
    latest_reviews,
};
pub(crate) use review_thread::valid_review_threads;
pub use review_thread::{GithubPullRequestReviewThread, GithubPullRequestReviewThreads};
pub use update::{
    GithubDraftOutcome, GithubPullRequestState, GithubPullRequestUpdateRejection,
    GithubStateOutcome, SetGithubPullRequestDraftRequest, SetGithubPullRequestDraftResponse,
    SetGithubPullRequestStateRequest, SetGithubPullRequestStateResponse,
};

/// A pull request's latest data, for the record stored for one source.
#[derive(Debug, Clone)]
pub struct UpsertGithubPullRequest {
    /// The pull request's latest data. Fields it leaves out keep their stored values.
    pub pull_request: EnrichedGithubPullRequest,
    /// The user or team the record is stored for.
    pub stored_for: SourceId,
}

/// A pull request's record for one source after an upsert.
#[derive(Debug, Clone)]
pub struct UpsertedGithubPullRequest {
    /// The pull request's record for the source.
    pub foreign_entity: ForeignEntity,
    /// The status stored for the source before this upsert, when its record already existed.
    pub previous_status: Option<GithubPullRequestStatus>,
    /// Stable numeric GitHub user ids of everyone involved in the pull request, after merging.
    pub participant_github_user_ids: Vec<String>,
}

/// A GitHub repository's stable id together with its current name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRepositoryIdentity {
    /// The numeric GitHub repository id.
    pub id: u64,
    /// The account the repository lives under.
    pub owner: String,
    /// The repository name, without its owner.
    pub name: String,
}

/// A pull request's typed columns, read from its records' metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct GithubPullRequestRow {
    /// The pull request's `owner/repo/pull/number` key.
    pub github_key: String,
    /// The numeric GitHub repository id. `None` when the metadata does not carry one, in which
    /// case an existing row keeps the id it has.
    pub repository_id: Option<i64>,
    /// The pull request number within its repository.
    pub number: i64,
    /// The repository owner the pull request was last synced under.
    pub owner: String,
    /// The repository name the pull request was last synced under.
    pub repo: String,
    /// The pull request title.
    pub title: Option<String>,
    /// The normalized pull request status.
    pub status: Option<GithubPullRequestStatus>,
    /// Whether the pull request is a draft.
    pub draft: bool,
    /// Stable numeric GitHub user id of the author.
    pub author_github_user_id: Option<String>,
    /// The author's GitHub login when the pull request was last synced.
    pub author_login: Option<String>,
    /// Stable numeric GitHub user ids of the users asked to review.
    pub requested_reviewer_github_user_ids: Vec<String>,
    /// Stable numeric GitHub user ids of everyone involved.
    pub participant_github_user_ids: Vec<String>,
    /// When GitHub last updated the pull request.
    pub github_updated_at: Option<DateTime<Utc>>,
    /// When GitHub opened the pull request.
    pub github_created_at: Option<DateTime<Utc>>,
    /// The users asked to review.
    pub requested_reviewers: Vec<GithubPullRequestUser>,
    /// The base repository's default branch.
    pub default_branch: Option<String>,
    /// The users assigned to the pull request.
    pub assignees: Vec<GithubPullRequestUser>,
    /// The pull request's labels.
    pub labels: Vec<GithubPullRequestLabel>,
    /// Each reviewer's latest submitted review.
    pub reviews: Vec<GithubPullRequestReview>,
    /// Where the review stands, derived from `reviews` and the outstanding review requests.
    pub review_decision: Option<GithubPullRequestReviewDecision>,
    /// The branch and commit the pull request merges into, when known.
    pub base: Option<GitRef>,
    /// The branch and commit carrying the pull request's changes, when known.
    pub head: Option<GitRef>,
    /// Complete review threads, or unknown before the first successful read.
    pub review_threads: Option<Vec<GithubPullRequestReviewThread>>,
    /// Review comments from the same complete observation.
    pub review_thread_comments: Option<Vec<GithubPullRequestComment>>,
    /// Local observation start used to reject older snapshots.
    pub review_threads_observed_at: Option<DateTime<Utc>>,
}

impl GithubPullRequestRow {
    /// Read the typed columns from a pull request record's metadata. `None` when the metadata is
    /// not pull request metadata.
    pub fn from_metadata(metadata: &serde_json::Value) -> Option<Self> {
        let pull_request: EnrichedGithubPullRequest =
            serde_json::from_value(metadata.clone()).ok()?;

        Some(Self {
            repository_id: pull_request
                .repository_id
                .and_then(|id| i64::try_from(id).ok()),
            number: i64::try_from(pull_request.number).ok()?,
            github_key: pull_request.github_key,
            owner: pull_request.owner,
            repo: pull_request.repo,
            title: pull_request.name,
            status: pull_request.status,
            draft: pull_request.draft.unwrap_or(false),
            author_github_user_id: pull_request.author_id.map(|id| id.to_string()),
            author_login: pull_request.author_login,
            participant_github_user_ids: pull_request
                .participant_github_user_ids
                .unwrap_or_default(),
            github_updated_at: pull_request.github_updated_at,
            github_created_at: pull_request.github_created_at,
            requested_reviewers: pull_request.requested_reviewers.unwrap_or_default(),
            default_branch: pull_request.default_branch,
            assignees: pull_request.assignees.unwrap_or_default(),
            labels: pull_request.labels.unwrap_or_default(),
            review_decision: GithubPullRequestReviewDecision::derive(
                pull_request.reviews.as_deref().unwrap_or_default(),
                pull_request
                    .requested_reviewer_github_user_ids
                    .as_deref()
                    .unwrap_or_default(),
            ),
            reviews: pull_request.reviews.unwrap_or_default(),
            requested_reviewer_github_user_ids: pull_request
                .requested_reviewer_github_user_ids
                .unwrap_or_default(),
            base: pull_request.base,
            head: pull_request.head,
            review_threads: None,
            review_thread_comments: None,
            review_threads_observed_at: None,
        })
    }
}

/// Sparse typed-column update. `None` means the source did not supply that field.
#[derive(Debug, Clone, PartialEq)]
pub struct GithubPullRequestWrite {
    /// Source-derived row used only when the shared typed row is missing.
    pub initial_row: Option<GithubPullRequestRow>,
    /// The association key.
    pub github_key: String,
    /// Numeric repository id, if supplied.
    pub repository_id: Option<i64>,
    /// Pull request number.
    pub number: i64,
    /// Repository owner.
    pub owner: String,
    /// Repository name.
    pub repo: String,
    /// Title, if supplied.
    pub title: Option<String>,
    /// Status, if supplied.
    pub status: Option<GithubPullRequestStatus>,
    /// Draft flag, if supplied.
    pub draft: Option<bool>,
    /// Author id, if supplied.
    pub author_github_user_id: Option<String>,
    /// Author login, if supplied.
    pub author_login: Option<String>,
    /// Review requests, if supplied.
    pub requested_reviewer_github_user_ids: Option<Vec<String>>,
    /// Participants, if supplied.
    pub participant_github_user_ids: Option<Vec<String>>,
    /// GitHub update time, if supplied.
    pub github_updated_at: Option<DateTime<Utc>>,
    /// GitHub opening time, if supplied.
    pub github_created_at: Option<DateTime<Utc>>,
    /// Requested reviewers, if supplied; an empty list clears requests.
    pub requested_reviewers: Option<Vec<GithubPullRequestUser>>,
    /// Base repository default branch, if supplied.
    pub default_branch: Option<String>,
    /// Assignees, if supplied.
    pub assignees: Option<Vec<GithubPullRequestUser>>,
    /// Labels, if supplied.
    pub labels: Option<Vec<GithubPullRequestLabel>>,
    /// Reviews, if supplied.
    pub reviews: Option<Vec<GithubPullRequestReview>>,
    /// Base ref, if supplied; its name and SHA form one update.
    pub base: Option<GitRef>,
    /// Head ref, if supplied; its name and SHA form one update.
    pub head: Option<GitRef>,
    /// Complete provider snapshot; ordinary writes only initialize unknown state.
    pub review_threads: Option<Vec<GithubPullRequestReviewThread>>,
    /// Review comments accompanying the complete thread snapshot.
    pub review_thread_comments: Option<Vec<GithubPullRequestComment>>,
    /// Start of the provider observation, not a provider event timestamp.
    pub review_threads_observed_at: Option<DateTime<Utc>>,
}

impl GithubPullRequestWrite {
    /// Read a sparse update from record metadata.
    pub fn from_metadata(metadata: &serde_json::Value) -> Option<Self> {
        let pull_request: EnrichedGithubPullRequest =
            serde_json::from_value(metadata.clone()).ok()?;
        Self::from_enriched(&pull_request)
    }

    /// Retain which fields enrichment supplied, rather than projecting a complete row.
    pub fn from_enriched(pull_request: &EnrichedGithubPullRequest) -> Option<Self> {
        let thread_snapshot = pull_request
            .review_threads
            .as_ref()
            .zip(pull_request.comments.as_ref())
            .map(|(threads, comments)| {
                (
                    threads.clone(),
                    comments
                        .iter()
                        .filter(|comment| comment.source == "review_comment")
                        .cloned()
                        .collect::<Vec<_>>(),
                )
            })
            .filter(|(threads, comments)| valid_review_threads(threads, comments));
        let observed_at = thread_snapshot
            .as_ref()
            .and(pull_request.review_threads_observed_at);
        let (review_threads, review_thread_comments) = match thread_snapshot {
            Some((threads, comments)) => (Some(threads), Some(comments)),
            None => (None, None),
        };
        Some(Self {
            initial_row: None,
            github_key: pull_request.github_key.clone(),
            repository_id: pull_request
                .repository_id
                .and_then(|id| i64::try_from(id).ok()),
            number: i64::try_from(pull_request.number).ok()?,
            owner: pull_request.owner.clone(),
            repo: pull_request.repo.clone(),
            title: pull_request.name.clone(),
            status: pull_request.status,
            draft: pull_request.draft,
            author_github_user_id: pull_request.author_id.map(|id| id.to_string()),
            author_login: pull_request.author_login.clone(),
            requested_reviewer_github_user_ids: pull_request
                .requested_reviewer_github_user_ids
                .clone(),
            participant_github_user_ids: pull_request.participant_github_user_ids.clone(),
            github_updated_at: pull_request.github_updated_at,
            github_created_at: pull_request.github_created_at,
            requested_reviewers: pull_request.requested_reviewers.clone(),
            default_branch: pull_request.default_branch.clone(),
            assignees: pull_request.assignees.clone(),
            labels: pull_request.labels.clone(),
            reviews: pull_request.reviews.clone(),
            base: pull_request.base.clone(),
            head: pull_request.head.clone(),
            review_threads,
            review_thread_comments,
            review_threads_observed_at: observed_at,
        })
    }

    /// Merge into a complete row. Supplied collections replace assignees, labels and requests;
    /// participants accumulate, and reviews retain each reviewer's latest decision.
    pub fn merge(&self, existing: Option<GithubPullRequestRow>) -> GithubPullRequestRow {
        let mut row = existing
            .or_else(|| {
                self.initial_row
                    .as_ref()
                    .filter(|row| row.github_key == self.github_key && row.number == self.number)
                    .cloned()
            })
            .unwrap_or_else(|| GithubPullRequestRow {
                github_key: self.github_key.clone(),
                repository_id: None,
                number: self.number,
                owner: self.owner.clone(),
                repo: self.repo.clone(),
                title: None,
                status: None,
                draft: false,
                author_github_user_id: None,
                author_login: None,
                requested_reviewer_github_user_ids: Vec::new(),
                participant_github_user_ids: Vec::new(),
                github_updated_at: None,
                github_created_at: None,
                requested_reviewers: Vec::new(),
                default_branch: None,
                assignees: Vec::new(),
                labels: Vec::new(),
                reviews: Vec::new(),
                review_decision: None,
                base: None,
                head: None,
                review_threads: None,
                review_thread_comments: None,
                review_threads_observed_at: None,
            });
        if row.review_threads.is_none() && self.review_threads.is_some() {
            row.review_threads = self.review_threads.clone();
            row.review_thread_comments = self.review_thread_comments.clone();
            // Reconciliation supplies its database-issued fence; an initial API read does not.
            row.review_threads_observed_at = None;
        }
        row.repository_id = self.repository_id.or(row.repository_id);
        row.number = self.number;
        row.owner = self.owner.clone();
        row.repo = self.repo.clone();
        row.title = self.title.clone().or(row.title);
        row.status = self.status.or(row.status);
        row.draft = self.draft.unwrap_or(row.draft);
        row.author_github_user_id = self
            .author_github_user_id
            .clone()
            .or(row.author_github_user_id);
        row.author_login = self.author_login.clone().or(row.author_login);
        row.github_updated_at = self.github_updated_at.or(row.github_updated_at);
        row.github_created_at = self.github_created_at.or(row.github_created_at);
        row.default_branch = self.default_branch.clone().or(row.default_branch);
        if let Some(reviewers) = &self.requested_reviewers {
            row.requested_reviewers = reviewers.clone();
        }
        if let Some(requests) = &self.requested_reviewer_github_user_ids {
            row.requested_reviewer_github_user_ids = requests.clone();
        }
        if let Some(assignees) = &self.assignees {
            row.assignees = assignees.clone();
        }
        if let Some(labels) = &self.labels {
            row.labels = labels.clone();
        }
        if let Some(base) = &self.base {
            row.base = Some(base.clone());
        }
        if let Some(head) = &self.head {
            row.head = Some(head.clone());
        }
        row.participant_github_user_ids = row
            .participant_github_user_ids
            .into_iter()
            .chain(self.participant_github_user_ids.clone().unwrap_or_default())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        row.reviews = latest_reviews(
            row.reviews
                .into_iter()
                .chain(self.reviews.clone().unwrap_or_default()),
        );
        row.review_decision = GithubPullRequestReviewDecision::derive(
            &row.reviews,
            &row.requested_reviewer_github_user_ids,
        );
        row
    }
}

impl From<&GithubPullRequestRow> for GithubPullRequestWrite {
    fn from(row: &GithubPullRequestRow) -> Self {
        Self {
            initial_row: None,
            github_key: row.github_key.clone(),
            repository_id: row.repository_id,
            number: row.number,
            owner: row.owner.clone(),
            repo: row.repo.clone(),
            title: row.title.clone(),
            status: row.status,
            draft: Some(row.draft),
            author_github_user_id: row.author_github_user_id.clone(),
            author_login: row.author_login.clone(),
            requested_reviewer_github_user_ids: Some(
                row.requested_reviewer_github_user_ids.clone(),
            ),
            participant_github_user_ids: Some(row.participant_github_user_ids.clone()),
            github_updated_at: row.github_updated_at,
            github_created_at: row.github_created_at,
            requested_reviewers: Some(row.requested_reviewers.clone()),
            default_branch: row.default_branch.clone(),
            assignees: Some(row.assignees.clone()),
            labels: Some(row.labels.clone()),
            reviews: Some(row.reviews.clone()),
            base: row.base.clone(),
            head: row.head.clone(),
            review_threads: row.review_threads.clone(),
            review_thread_comments: row.review_thread_comments.clone(),
            review_threads_observed_at: row.review_threads_observed_at,
        }
    }
}

impl From<GithubPullRequestRow> for GithubPullRequestWrite {
    fn from(row: GithubPullRequestRow) -> Self {
        Self::from(&row)
    }
}

/// Which end of the sort order a pull request listing starts from and pages toward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GithubPullRequestSortDirection {
    /// Smallest sort value first: oldest created or least recently updated.
    Asc,
    /// Largest sort value first.
    #[default]
    Desc,
}

/// A GitHub pull request as Macro stores it, read through one of the caller's records.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct StoredGithubPullRequest {
    /// Stored canonical stack with source-authorized Macro IDs; absent when standalone or unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<CodeReviewStack>,
    /// Complete review threads; null means the PR has not been successfully synchronized.
    #[serde(default)]
    pub review_threads: Option<Vec<GithubPullRequestReviewThread>>,
    /// The caller's record for the pull request.
    pub id: uuid::Uuid,
    /// The pull request's `owner/repo/pull/number` key.
    pub github_key: String,
    /// The repository owner the pull request was last synced under.
    pub owner: String,
    /// The repository name the pull request was last synced under.
    pub repo: String,
    /// The pull request number within its repository.
    pub number: i64,
    /// The pull request's page on GitHub.
    pub url: String,
    /// The pull request title.
    pub title: Option<String>,
    /// The normalized pull request status.
    // Inline: the storage client already generates a `GithubPullRequestStatus` type.
    #[cfg_attr(feature = "schema", schema(inline))]
    pub status: Option<GithubPullRequestStatus>,
    /// Whether the pull request is a draft.
    pub draft: bool,
    /// The author's GitHub login when the pull request was last synced.
    pub author_login: Option<String>,
    /// Stable numeric GitHub user id of the author.
    pub author_github_user_id: Option<String>,
    /// The pull request body, as GitHub markdown.
    pub description: Option<String>,
    /// Lines added across the pull request's changes.
    pub additions: Option<u64>,
    /// Lines deleted across the pull request's changes.
    pub deletions: Option<u64>,
    /// The users assigned to the pull request.
    pub assignees: Vec<GithubPullRequestUser>,
    /// The pull request's labels.
    pub labels: Vec<GithubPullRequestLabel>,
    /// Stable numeric GitHub user ids of the users asked to review.
    pub requested_reviewer_github_user_ids: Vec<String>,
    /// Each reviewer's latest submitted review.
    pub reviews: Vec<GithubPullRequestReview>,
    /// Where the review stands, derived from `reviews` and the outstanding review requests.
    pub review_decision: Option<GithubPullRequestReviewDecision>,
    /// Comments from the pull request's conversation, reviews, and review threads.
    /// Comment `authorId` intentionally retains the shared numeric GitHub comment contract;
    /// convert it to a decimal string before comparing it with `authorGithubUserId`.
    pub comments: Vec<GithubPullRequestComment>,
    /// The latest check runs on the pull request's head commit.
    pub checks: Vec<GithubPullRequestCheckRun>,
    /// When GitHub last updated the pull request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_updated_at: Option<DateTime<Utc>>,
    /// When GitHub opened the pull request; unknown until the next sync for older rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_created_at: Option<DateTime<Utc>>,
    /// The users asked to review.
    #[serde(default)]
    pub requested_reviewers: Vec<GithubPullRequestUser>,
    /// The base repository's default branch, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
    /// GitHub user ids linked to Macro users within the record's source, resolved at read time.
    #[serde(default)]
    pub linked_macro_users: std::collections::BTreeMap<String, String>,
    /// The branch and commit the pull request merges into, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<GitRefDto>,
    /// The branch and commit carrying the pull request's changes, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<GitRefDto>,
    /// The GitHub user who merged the pull request, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_by: Option<GithubPullRequestUser>,
    /// The sender of the closing webhook, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_by: Option<GithubPullRequestUser>,
    /// When GitHub closed the pull request, including merges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<DateTime<Utc>>,
    /// When GitHub merged the pull request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_at: Option<DateTime<Utc>>,
}

/// Replace only inline review comments with a complete canonical thread observation.
pub(crate) fn merge_review_comments(
    mut comments: Vec<GithubPullRequestComment>,
    review_comments: Option<Vec<GithubPullRequestComment>>,
) -> Vec<GithubPullRequestComment> {
    if let Some(review_comments) = review_comments {
        comments.retain(|comment| comment.source != "review_comment");
        comments.extend(review_comments);
    }
    comments
}

impl StoredGithubPullRequest {
    /// Combine a pull request record with its row. The row's typed columns win: every write
    /// updates the row, but a record only changes when its own source is written. The record
    /// contributes what only records store. Without a row, the record's metadata stands in.
    pub fn from_record(
        record: &ForeignEntity,
        row: Option<GithubPullRequestRow>,
    ) -> Result<Self, GithubPullRequestError> {
        let pull_request: EnrichedGithubPullRequest =
            serde_json::from_value(record.metadata.clone())?;
        let row = row
            .or_else(|| GithubPullRequestRow::from_metadata(&record.metadata))
            .ok_or(GithubPullRequestError::NotFound(record.id))?;
        let url = format!(
            "https://github.com/{}/{}/pull/{}",
            row.owner, row.repo, row.number
        );

        Ok(Self {
            stack: None,
            review_threads: row.review_threads.clone(),
            id: record.id,
            github_key: row.github_key,
            owner: row.owner,
            repo: row.repo,
            number: row.number,
            url,
            title: row.title.or(pull_request.name),
            status: row.status.or(pull_request.status),
            draft: row.draft,
            author_login: row.author_login,
            author_github_user_id: row.author_github_user_id,
            description: pull_request.description,
            additions: pull_request.additions,
            deletions: pull_request.deletions,
            assignees: row.assignees,
            labels: row.labels,
            requested_reviewer_github_user_ids: row.requested_reviewer_github_user_ids,
            reviews: row.reviews,
            review_decision: row.review_decision,
            comments: merge_review_comments(
                pull_request.comments.unwrap_or_default(),
                row.review_thread_comments,
            ),
            checks: pull_request.checks.unwrap_or_default(),
            github_updated_at: row.github_updated_at,
            github_created_at: row.github_created_at,
            requested_reviewers: row.requested_reviewers,
            default_branch: row.default_branch,
            linked_macro_users: std::collections::BTreeMap::new(),
            base: row.base.map(Into::into),
            head: row.head.map(Into::into),
            merged_by: pull_request.merged_by,
            closed_by: pull_request.closed_by,
            closed_at: pull_request.closed_at,
            merged_at: pull_request.merged_at,
        })
    }
}

/// Repositories, authors, assignees, and labels among the GitHub pull requests a caller can see,
/// each with the number of pull requests it covers.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct GithubPullRequestFacets {
    /// Repositories, most pull requests first.
    pub repositories: Vec<GithubRepositoryFacet>,
    /// Authors, most pull requests first.
    pub authors: Vec<GithubUserFacet>,
    /// Assignees, most pull requests first.
    pub assignees: Vec<GithubUserFacet>,
    /// Labels, most pull requests first.
    pub labels: Vec<GithubLabelFacet>,
}

/// A repository among the visible GitHub pull requests.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct GithubRepositoryFacet {
    /// The numeric GitHub repository id, which survives renames and transfers.
    pub repository_id: String,
    /// The repository's most recently synced name, as `owner/repo`.
    pub repository: String,
    /// Number of visible pull requests in the repository.
    pub count: i64,
}

/// A GitHub user among the visible pull requests, as an author or an assignee.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct GithubUserFacet {
    /// The user's numeric GitHub user id.
    pub github_user_id: String,
    /// The user's most recently synced GitHub login, when known.
    pub login: Option<String>,
    /// Number of visible pull requests the user opened, or is assigned to.
    pub count: i64,
}

/// A label among the visible GitHub pull requests. Labels with the same name in different
/// repositories count together.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct GithubLabelFacet {
    /// The label's name.
    pub name: String,
    /// The label's most recently synced color, as six hex digits without `#`.
    pub color: Option<String>,
    /// Number of visible pull requests with the label.
    pub count: i64,
}

/// Errors from storing GitHub pull requests.
#[derive(Debug, thiserror::Error)]
pub enum GithubPullRequestError {
    /// The request was malformed.
    #[error("{0}")]
    BadRequest(String),
    /// The record does not exist or is not a pull request.
    #[error("pull request {0} not found")]
    NotFound(uuid::Uuid),
    /// The pull request could not be serialized into record metadata.
    #[error("failed to serialize pull request metadata: {0}")]
    Metadata(#[from] serde_json::Error),
    /// The foreign entity store failed.
    #[error(transparent)]
    ForeignEntity(#[from] ForeignEntityError),
    /// The pull request row store failed.
    #[error("pull request row storage failed: {0}")]
    Repository(anyhow::Error),
}
