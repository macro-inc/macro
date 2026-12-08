//! GitHub pull request notification payloads.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use notification_core::models::{Notification, NotificationTitle};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// The normalized lifecycle status for a GitHub pull request notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GithubPrEventStatus {
    /// The pull request is open.
    Open,
    /// The pull request is closed without being merged.
    Closed,
    /// The pull request is closed and merged.
    Merged,
}

/// The GitHub pull request webhook action that triggered the notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GithubPrEventAction {
    /// The pull request was opened.
    Opened,
    /// The pull request was reopened.
    Reopened,
    /// The pull request was closed.
    Closed,
}

/// The maximum number of characters kept by [`GithubPrNotificationCommon::snippet`].
const GITHUB_SNIPPET_MAX_CHARS: usize = 280;

/// Fields shared by every GitHub pull request notification type.
///
/// Embedded with `#[serde(flatten)]` so the wire shape keeps these keys at the
/// top level of the metadata object.
#[derive(Debug, Clone, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubPrNotificationCommon {
    /// The source-specific internal foreign entity row id for this pull request.
    pub foreign_entity_id: Uuid,
    /// The external GitHub key, in `owner/repo/pull/number` format.
    pub github_key: String,
    /// The GitHub repository owner or organization.
    pub owner: String,
    /// The GitHub repository name.
    pub repo: String,
    /// The GitHub pull request number.
    pub number: u64,
    /// The public GitHub URL for the pull request.
    pub url: String,
    /// A compact label suitable for display in the UI.
    pub display_name: String,
    /// The GitHub pull request title. Falls back to `display_name` when GitHub has no title.
    pub title: String,
    /// The GitHub login for the sender, when available.
    pub sender_github_login: Option<String>,
    /// The stable GitHub numeric user id for the sender, serialized as a string.
    pub sender_github_user_id: Option<String>,
    /// The GitHub avatar URL for the sender, when available.
    pub sender_github_avatar_url: Option<String>,
}

impl GithubPrNotificationCommon {
    /// Build a required title value, falling back to the display name when GitHub has no title.
    pub fn title_or_display_name(title: Option<String>, display_name: &str) -> String {
        match title {
            Some(title) if !title.trim().is_empty() => title,
            _ => display_name.to_string(),
        }
    }

    /// Trim and truncate free-form GitHub text (comment or review bodies) to a
    /// display-friendly snippet, keeping character boundaries intact.
    pub fn snippet(text: &str) -> String {
        let trimmed = text.trim();
        if trimmed.chars().count() <= GITHUB_SNIPPET_MAX_CHARS {
            return trimmed.to_string();
        }

        let mut snippet: String = trimmed.chars().take(GITHUB_SNIPPET_MAX_CHARS).collect();
        snippet.push('…');
        snippet
    }

    /// The displayed actor is always the GitHub login, never the linked Macro
    /// user (whose id still rides along as the notification sender).
    fn actor_name(&self) -> Option<String> {
        self.sender_github_login.clone()
    }

    /// The shared body format: the compact PR label, plus the PR title when it
    /// adds information beyond the label.
    fn format_body(&self) -> String {
        if self.title == self.display_name {
            return self.display_name.clone();
        }

        format!("{}: {}", self.display_name, self.title)
    }

    /// The shared body format with free-form text (a comment or review
    /// snippet) in place of the PR title, when any is present.
    fn format_body_with_text(&self, text: &str) -> String {
        if text.trim().is_empty() {
            return self.format_body();
        }

        format!("{}: {}", self.display_name, text.trim())
    }
}

/// Metadata for a GitHub pull request lifecycle notification.
#[derive(Debug, Clone, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubPrStatusChanged {
    /// Fields shared with the other GitHub pull request notifications.
    #[serde(flatten)]
    pub common: GithubPrNotificationCommon,
    /// The current normalized pull request status.
    pub status: GithubPrEventStatus,
    /// The webhook action that triggered this notification.
    pub action: GithubPrEventAction,
    /// The prior normalized pull request status, when known.
    pub previous_status: Option<GithubPrEventStatus>,
    /// The pull request head branch, when available.
    pub head_branch: Option<String>,
    /// The pull request base branch, when available.
    pub base_branch: Option<String>,
    /// When the pull request was merged, when available.
    pub merged_at: Option<DateTime<Utc>>,
}

impl GithubPrStatusChanged {
    fn action_verb(&self) -> &'static str {
        if self.status == GithubPrEventStatus::Merged {
            return "merged";
        }

        match self.action {
            GithubPrEventAction::Opened => "opened",
            GithubPrEventAction::Reopened => "reopened",
            GithubPrEventAction::Closed => "closed",
        }
    }
}

impl Notification for GithubPrStatusChanged {
    const TYPE_NAME: &'static str = "github_pr_status_changed";
}

impl NotificationTitle for GithubPrStatusChanged {
    fn format_title(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        let verb = self.action_verb();
        let title = match self.common.actor_name() {
            Some(actor) => format!("{actor} {verb} a pull request"),
            None => format!("Pull request {verb}"),
        };

        Ok(title)
    }

    fn format_body(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        Ok(self.common.format_body())
    }
}

/// The normalized result state for a GitHub pull request check-run notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GithubPrCheckRunState {
    /// The check run completed successfully.
    Completed,
    /// The check run completed with a failure-like conclusion.
    Failed,
}

/// Metadata for a notification that a GitHub pull request check run completed.
#[derive(Debug, Clone, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubPrCheckRun {
    /// Fields shared with the other GitHub pull request notifications.
    #[serde(flatten)]
    pub common: GithubPrNotificationCommon,
    /// The GitHub numeric id of the check run.
    pub check_run_github_id: u64,
    /// The display name GitHub reported for the check run.
    pub check_name: String,
    /// The raw GitHub check run status.
    pub check_status: String,
    /// The raw GitHub check run conclusion.
    pub conclusion: String,
    /// The normalized notification state for this check run.
    pub state: GithubPrCheckRunState,
    /// The public GitHub URL for the check run.
    pub check_url: String,
    /// When GitHub marked the check run as complete.
    pub completed_at: DateTime<Utc>,
}

impl GithubPrCheckRun {
    fn state_verb(&self) -> &'static str {
        match self.state {
            GithubPrCheckRunState::Completed => "completed",
            GithubPrCheckRunState::Failed => "failed",
        }
    }

    fn display_check_name(&self) -> &str {
        let check_name = self.check_name.trim();
        if check_name.is_empty() {
            return "Check";
        }

        check_name
    }
}

impl Notification for GithubPrCheckRun {
    const TYPE_NAME: &'static str = "github_pr_check_run";
}

impl NotificationTitle for GithubPrCheckRun {
    fn format_title(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        Ok(format!(
            "{} {} on a pull request",
            self.display_check_name(),
            self.state_verb()
        ))
    }

    fn format_body(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        Ok(self.common.format_body())
    }
}

/// Metadata for a notification that the user's review was requested on a GitHub pull request.
#[derive(Debug, Clone, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubReviewRequested {
    /// Fields shared with the other GitHub pull request notifications.
    #[serde(flatten)]
    pub common: GithubPrNotificationCommon,
    /// The GitHub login of the requested reviewer, when available.
    pub requested_reviewer_github_login: Option<String>,
    /// The stable GitHub numeric user id of the requested reviewer, serialized as a string.
    pub requested_reviewer_github_user_id: Option<String>,
}

impl Notification for GithubReviewRequested {
    const TYPE_NAME: &'static str = "github_review_requested";
}

impl NotificationTitle for GithubReviewRequested {
    fn format_title(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        let title = match self.common.actor_name() {
            Some(actor) => format!("{actor} requested your review"),
            None => "Your review was requested".to_string(),
        };

        Ok(title)
    }

    fn format_body(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        Ok(self.common.format_body())
    }
}

/// The kind of GitHub comment that triggered a [`GithubPrComment`] notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GithubPrCommentKind {
    /// A top-level conversation comment (GitHub `issue_comment`).
    Issue,
    /// An inline code review comment (GitHub `pull_request_review_comment`).
    ReviewComment,
}

/// Metadata for a notification that a GitHub pull request was commented on.
#[derive(Debug, Clone, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubPrComment {
    /// Fields shared with the other GitHub pull request notifications.
    #[serde(flatten)]
    pub common: GithubPrNotificationCommon,
    /// The kind of comment that was posted.
    pub comment_kind: GithubPrCommentKind,
    /// The GitHub numeric id of the comment, when available.
    pub comment_github_id: Option<u64>,
    /// The public GitHub URL for the comment, when available.
    pub comment_url: Option<String>,
    /// A truncated excerpt of the comment body.
    pub comment_snippet: String,
}

impl Notification for GithubPrComment {
    const TYPE_NAME: &'static str = "github_pr_comment";
}

impl NotificationTitle for GithubPrComment {
    fn format_title(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        let title = match self.common.actor_name() {
            Some(actor) => format!("{actor} commented on a pull request"),
            None => "New comment on a pull request".to_string(),
        };

        Ok(title)
    }

    fn format_body(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        Ok(self.common.format_body_with_text(&self.comment_snippet))
    }
}

/// Where in a GitHub pull request the user was mentioned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GithubPrMentionLocation {
    /// The pull request description.
    PrBody,
    /// A top-level conversation comment.
    Comment,
    /// A review summary body.
    Review,
    /// An inline code review comment.
    ReviewComment,
}

/// Metadata for a notification that the user was mentioned on a GitHub pull request.
#[derive(Debug, Clone, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubPrMention {
    /// Fields shared with the other GitHub pull request notifications.
    #[serde(flatten)]
    pub common: GithubPrNotificationCommon,
    /// Where the mention appeared.
    pub location: GithubPrMentionLocation,
    /// The GitHub numeric id of the comment or review containing the mention, when available.
    pub comment_github_id: Option<u64>,
    /// The public GitHub URL for the text containing the mention, when available.
    pub comment_url: Option<String>,
    /// A truncated excerpt of the text containing the mention.
    pub text_snippet: String,
}

impl Notification for GithubPrMention {
    const TYPE_NAME: &'static str = "github_pr_mention";
}

impl NotificationTitle for GithubPrMention {
    fn format_title(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        let title = match self.common.actor_name() {
            Some(actor) => format!("{actor} mentioned you on a pull request"),
            None => "You were mentioned on a pull request".to_string(),
        };

        Ok(title)
    }

    fn format_body(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        Ok(self.common.format_body_with_text(&self.text_snippet))
    }
}

/// The state of a submitted GitHub pull request review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GithubPrReviewState {
    /// The reviewer approved the pull request.
    Approved,
    /// The reviewer requested changes.
    ChangesRequested,
    /// The reviewer left a comment review without an approval decision.
    Commented,
}

/// Metadata for a notification that a review was submitted on the user's GitHub pull request.
#[derive(Debug, Clone, PartialEq, Eq, ToSchema, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubPrReview {
    /// Fields shared with the other GitHub pull request notifications.
    #[serde(flatten)]
    pub common: GithubPrNotificationCommon,
    /// The GitHub numeric id of the review, when available.
    pub review_github_id: Option<u64>,
    /// The public GitHub URL for the review, when available.
    pub review_url: Option<String>,
    /// The review decision state.
    pub state: GithubPrReviewState,
    /// A truncated excerpt of the review body, when any was written.
    pub review_snippet: Option<String>,
}

impl Notification for GithubPrReview {
    const TYPE_NAME: &'static str = "github_pr_review";
}

impl NotificationTitle for GithubPrReview {
    fn format_title(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        let actor = self.common.actor_name();
        let title = match (self.state, actor) {
            (GithubPrReviewState::Approved, Some(actor)) => {
                format!("{actor} approved your pull request")
            }
            (GithubPrReviewState::Approved, None) => "Your pull request was approved".to_string(),
            (GithubPrReviewState::ChangesRequested, Some(actor)) => {
                format!("{actor} requested changes on your pull request")
            }
            (GithubPrReviewState::ChangesRequested, None) => {
                "Changes were requested on your pull request".to_string()
            }
            (GithubPrReviewState::Commented, Some(actor)) => {
                format!("{actor} reviewed your pull request")
            }
            (GithubPrReviewState::Commented, None) => "Your pull request was reviewed".to_string(),
        };

        Ok(title)
    }

    fn format_body(
        &self,
        _sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        Ok(self
            .common
            .format_body_with_text(self.review_snippet.as_deref().unwrap_or_default()))
    }
}
