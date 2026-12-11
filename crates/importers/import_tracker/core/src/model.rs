//! A source-neutral snapshot of projects and issues, retained in the import ledger.

use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

/// A source identifier, safe to use as a URL path segment.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct ObjectId(String);

impl ObjectId {
    /// Validate a provider id or a namespaced Jira id.
    pub fn parse(value: impl Into<String>) -> Result<Self, TrackerError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 256
            || !value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_:".contains(&c))
        {
            return Err(TrackerError::Decode("invalid source identifier"));
        }
        Ok(Self(value))
    }

    /// Provider identity.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for ObjectId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// The kind of grouping in an issue tracker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupKind {
    /// A Linear team.
    Team,
    /// A Linear initiative.
    Initiative,
    /// A Linear or Jira project.
    Project,
    /// A Jira epic, also represented as a task when it has content.
    Epic,
    /// A ClickUp Workspace (the API's `team`), the root of its hierarchy.
    Workspace,
    /// A ClickUp Space inside a Workspace.
    Space,
    /// A ClickUp Folder inside a Space, or a subfolder inside a Folder.
    Folder,
    /// A ClickUp List: in a Folder, or directly in a Space. Every ClickUp
    /// task has a home List.
    List,
}

/// A collection whose issues become tasks in a Macro project.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// Stable provider identity.
    pub id: ObjectId,
    /// Display title.
    pub title: String,
    /// Provider grouping type.
    pub kind: GroupKind,
    /// Parent grouping, when available.
    pub parent: Option<ObjectId>,
    /// Source URL.
    pub url: Option<String>,
    /// Markdown description.
    pub description: Option<String>,
}

/// A provider member. Email may be hidden by the provider's privacy settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    /// Stable provider identity.
    pub id: ObjectId,
    /// Display name.
    pub name: String,
    /// Visible email address.
    pub email: Option<String>,
}

/// A cycle associated with Linear issues.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cycle {
    /// Stable provider identity.
    pub id: ObjectId,
    /// Display name or cycle number.
    pub name: String,
    /// Owning team.
    pub team: ObjectId,
}

/// A source comment retained in the task body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comment {
    /// Stable comment id.
    pub id: ObjectId,
    /// Display author.
    pub author: String,
    /// Markdown comment body.
    pub body: String,
    /// Source timestamp, when exposed.
    pub created_at: Option<String>,
}

/// A complete issue ready for planning without further provider requests.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// Stable provider identity, namespaced by Jira site where needed.
    pub id: ObjectId,
    /// Human-readable key.
    pub identifier: String,
    /// Task title.
    pub title: String,
    /// Markdown body.
    pub description: String,
    /// Workflow status name.
    pub status: String,
    /// Stable status category (Linear type or Jira category key).
    pub status_category: String,
    /// Source issue type.
    pub issue_type: Option<String>,
    /// Priority label.
    pub priority: Option<String>,
    /// Visible assignee email, matched only against the Macro team.
    pub assignee_email: Option<String>,
    /// ISO date.
    pub due_date: Option<String>,
    /// The source's exact due instant, where `due_date` is only derived from
    /// it (ClickUp, which does not say which due dates have a time). Kept in
    /// the task body so nothing of the source is lost.
    #[serde(default)]
    pub due_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Source labels.
    pub labels: Vec<String>,
    /// Estimate in source units.
    pub estimate: Option<f64>,
    /// Parent issue.
    pub parent: Option<ObjectId>,
    /// Owning project or epic.
    pub group: Option<ObjectId>,
    /// Owning team.
    pub team: Option<ObjectId>,
    /// Cycle identity.
    pub cycle: Option<ObjectId>,
    /// Original issue URL.
    pub url: String,
    /// All readable comments.
    pub comments: Vec<Comment>,
    /// When the issue was created and last updated in the source, where the
    /// provider exposes both. Snapshots staged before this was read have none.
    #[serde(default)]
    pub dates: Option<IssueDates>,
}

/// An issue's source timestamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueDates {
    /// When it was created.
    pub created: chrono::DateTime<chrono::Utc>,
    /// When it was last updated.
    pub updated: chrono::DateTime<chrono::Utc>,
}

/// All readable objects in the requested workspace.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Inventory {
    /// Teams, initiatives, projects and epics.
    pub groups: Vec<Group>,
    /// Issues, including sub-issues.
    pub issues: Vec<Issue>,
    /// Visible workspace members.
    pub users: Vec<User>,
    /// Linear cycles.
    pub cycles: Vec<Cycle>,
    /// Optional features or unreadable items omitted, with an explanation.
    pub warnings: Vec<String>,
}

/// Source API and transport errors. Neither `Display` nor `Debug` carries
/// the provider's text or a decoder's diagnostics: errors are recorded on
/// spans and in logs, and both can quote people, projects or task content.
#[derive(thiserror::Error)]
pub enum TrackerError {
    /// The connection is disabled or missing.
    #[error("The issue tracker is not connected")]
    NotConnected,
    /// The source denied access.
    #[error("The issue tracker denied access ({status})")]
    Forbidden {
        /// HTTP status: 401 or 403.
        status: u16,
        /// Why, as far as the transport can tell. The provider's text is
        /// never kept: it can name people or projects.
        reason: ForbiddenReason,
    },
    /// A malformed response or stalled cursor, named by a fixed description
    /// of what failed (never a decoder's message, which quotes values).
    #[error("Invalid issue tracker response: {0}")]
    Decode(&'static str),
    /// The source rejected the fixed read request.
    #[error("Issue tracker request failed ({status})")]
    Upstream {
        /// HTTP status, or 200 for GraphQL errors.
        status: u16,
        /// What the refusal means, as far as the provider adapter can tell.
        /// The provider's text is never kept: it can quote names or content.
        reason: UpstreamReason,
    },
    /// The connection lookup or the call through it failed.
    #[error("Issue tracker transport failed: {0}")]
    Transport(rootcause::Report),
    /// Google refused a value the request sent (`reason: invalid`).
    /// `page_token` says whether Google placed it at the paging token:
    /// `Some(true)` there, `Some(false)` elsewhere, `None` when it said not.
    #[error("The provider refused a value in the request ({status})")]
    InvalidValue {
        /// HTTP status.
        status: u16,
        /// Where Google located the refused value, when it did.
        page_token: Option<bool>,
    },
}

/// What a provider's failed answer means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamReason {
    /// The workspace lacks a feature or field an optional read needs
    /// (Linear's schema and permission errors).
    FeatureUnavailable,
    /// Any other failure.
    Other,
}

impl std::fmt::Debug for TrackerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotConnected => formatter.write_str("NotConnected"),
            Self::Forbidden { status, reason } => formatter
                .debug_struct("Forbidden")
                .field("status", status)
                .field("reason", reason)
                .finish(),
            Self::Decode(what) => formatter.debug_tuple("Decode").field(what).finish(),
            Self::Upstream { status, reason } => formatter
                .debug_struct("Upstream")
                .field("status", status)
                .field("reason", reason)
                .finish(),
            Self::Transport(report) => formatter.debug_tuple("Transport").field(report).finish(),
            Self::InvalidValue { status, page_token } => formatter
                .debug_struct("InvalidValue")
                .field("status", status)
                .field("page_token", page_token)
                .finish(),
        }
    }
}

/// Why a provider refused a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForbiddenReason {
    /// The grant lacks a scope the read needs (HubSpot's `MISSING_SCOPES`).
    MissingScopes,
    /// The grant no longer exists: the user revoked it (ClickUp's token not
    /// found codes).
    AccessRevoked,
    /// The user did not authorize the grant for the workspace being read
    /// (ClickUp's team not authorized codes).
    WorkspaceNotAuthorized,
    /// The resource is too large for the provider to serve this way
    /// (Google's `exportSizeLimitExceeded`).
    TooLarge,
    /// The account's quota was still exhausted after every retry (Google's
    /// 403 `userRateLimitExceeded` and `rateLimitExceeded`).
    RateLimited,
    /// The calling project's daily quota ran out (Google's
    /// `dailyLimitExceeded`); not retried, it resets the next day.
    ProjectQuota,
    /// The workspace's plan does not allow the read (Attio's
    /// `billing_error`).
    Billing,
    /// Any other refusal.
    Other,
}

/// Read a user's tracker. Object-safe so the durable engine can host sources
/// without adding a type parameter for every connected app.
#[async_trait]
pub trait TrackerConnections: Send + Sync + 'static {
    /// Inventory through the user's enabled grant, reporting discovered
    /// counts. Its calls are audited as made by import job `job`.
    async fn inventory(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        progress: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> Result<Inventory, TrackerError>;
}
