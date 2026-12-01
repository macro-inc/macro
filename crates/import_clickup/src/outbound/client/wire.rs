//! ClickUp API v2 response shapes, as the reference documents them. Each
//! struct names the reference page it follows; only the fields the importer
//! reads are kept, and serde ignores the rest. Lists of items stay raw JSON
//! so each item is decoded on its own and one bad item is a warning, not a
//! lost Workspace.

use import_tracker::domain::model::ObjectId;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Get Authorized Workspaces (`GET /v2/team`): the Workspaces the grant may
/// read.
#[derive(Deserialize)]
pub(super) struct Workspaces {
    pub teams: Vec<Value>,
}

/// A Workspace (`Team` in the reference). `members` is the only
/// Workspace-wide member listing in API v2; each member is decoded on its
/// own.
#[derive(Deserialize)]
pub(super) struct Workspace {
    pub id: ObjectId,
    pub name: String,
    #[serde(default)]
    pub members: Vec<Value>,
}

/// A Workspace member (`Member` in the reference).
#[derive(Deserialize)]
pub(super) struct Member {
    pub user: WireUser,
}

/// A user as Get Authorized User, task assignees and comment authors share
/// it. The id is an integer. `email` is absent from the Workspace example,
/// and a pending invitee has no `username`.
#[derive(Deserialize)]
pub(super) struct WireUser {
    pub id: u64,
    pub username: Option<String>,
    pub email: Option<String>,
}

/// Get Spaces (`GET /v2/team/{team_id}/space`).
#[derive(Deserialize)]
pub(super) struct Spaces {
    pub spaces: Vec<Value>,
}

/// A Space.
#[derive(Deserialize)]
pub(super) struct Space {
    pub id: ObjectId,
    pub name: String,
}

/// Get Folders (`GET /v2/space/{space_id}/folder`): top-level Folders and
/// subfolders in one flat list.
#[derive(Deserialize)]
pub(super) struct Folders {
    pub folders: Vec<Value>,
}

/// A Folder; `parent_folder` is present only on a subfolder.
#[derive(Deserialize)]
pub(super) struct Folder {
    pub id: ObjectId,
    pub name: String,
    pub parent_folder: Option<ObjectId>,
}

/// Get Folderless Lists (`GET /v2/space/{space_id}/list`) and Get Lists
/// (`GET /v2/folder/{folder_id}/list`) share this shape.
#[derive(Deserialize)]
pub(super) struct Lists {
    pub lists: Vec<Value>,
}

/// A List; `content` is its description.
#[derive(Deserialize)]
pub(super) struct List {
    pub id: ObjectId,
    pub name: String,
    pub content: Option<String>,
}

/// One page of Get Tasks (`GET /v2/list/{list_id}/task`), at most 100
/// tasks. The reference marks neither field required; the importer needs
/// `tasks` on every page that is not the last.
#[derive(Deserialize)]
pub(super) struct TasksPage {
    pub tasks: Option<Vec<Value>>,
    pub last_page: Option<bool>,
}

/// The id of a task row, read apart from the rest so a page's identity is
/// known even when a task on it cannot be read.
#[derive(Deserialize)]
pub(super) struct RowId {
    pub id: ObjectId,
}

/// A task. Get Tasks' schema types `assignees` and `tags` as strings while
/// Get Task's are objects, so both are read. The importer needs `id`,
/// `name`, `status` and `url`; everything else is optional.
#[derive(Deserialize)]
pub(super) struct WireTask {
    pub id: ObjectId,
    pub custom_id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    /// The plain-text description.
    pub text_content: Option<String>,
    /// Present only when the request sets `include_markdown_description=true`.
    pub markdown_description: Option<String>,
    pub status: WireStatus,
    /// Unix milliseconds, as a string.
    pub date_created: Option<String>,
    /// Unix milliseconds, as a string.
    pub date_updated: Option<String>,
    #[serde(default)]
    pub assignees: Vec<Assignee>,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// The immediate parent task of a subtask; `null` otherwise.
    pub parent: Option<ObjectId>,
    pub priority: Option<WirePriority>,
    /// Unix milliseconds, as a string.
    pub due_date: Option<String>,
    pub points: Option<f64>,
    pub url: String,
}

/// A task's status: its name and its type.
#[derive(Deserialize)]
pub(super) struct WireStatus {
    pub status: String,
    #[serde(rename = "type")]
    pub kind: StatusType,
}

/// A status's type. ClickUp groups custom statuses into these; a type this
/// build does not know keeps its label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum StatusType {
    Open,
    Custom,
    Done,
    Closed,
    Unknown(String),
}

impl<'de> Deserialize<'de> for StatusType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let label = String::deserialize(deserializer)?;
        Ok(match label.as_str() {
            "open" => Self::Open,
            "custom" => Self::Custom,
            "done" => Self::Done,
            "closed" => Self::Closed,
            _ => Self::Unknown(label),
        })
    }
}

/// A task's priority (`/docs/tasks`: priorities cannot be customized).
#[derive(Deserialize)]
pub(super) struct WirePriority {
    pub priority: Priority,
}

/// One of ClickUp's four priorities; a label this build does not know is
/// kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Priority {
    Urgent,
    High,
    Normal,
    Low,
    Unknown(String),
}

impl<'de> Deserialize<'de> for Priority {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let label = String::deserialize(deserializer)?;
        Ok(match label.as_str() {
            "urgent" => Self::Urgent,
            "high" => Self::High,
            "normal" => Self::Normal,
            "low" => Self::Low,
            _ => Self::Unknown(label),
        })
    }
}

/// An assignee: a user object (Get Task) or a bare user id (Get Tasks'
/// schema), resolved through the Workspace's members. Untagged because the
/// reference documents both forms.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Assignee {
    User(WireUser),
    Id(String),
}

/// A tag: an object with a name (Get Task) or a bare name (Get Tasks'
/// schema). Untagged because the reference documents both forms.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Tag {
    Named { name: String },
    Name(String),
}

impl Tag {
    pub fn name(self) -> String {
        match self {
            Self::Named { name } | Self::Name(name) => name,
        }
    }
}

/// Get Task Comments (`GET /v2/task/{task_id}/comment`): up to 25 comments,
/// newest first.
#[derive(Deserialize)]
pub(super) struct Comments {
    pub comments: Vec<Value>,
}

/// The `id` and `date` of a comment row: the next page's cursor, read apart
/// from its content.
#[derive(Deserialize)]
pub(super) struct CommentRow {
    pub id: ObjectId,
    pub date: String,
}

/// A comment. `comment_text` is its plain text; `date` is Unix
/// milliseconds as a string.
#[derive(Deserialize)]
pub(super) struct WireComment {
    pub id: ObjectId,
    pub comment_text: String,
    pub user: Option<WireUser>,
    pub date: String,
}

/// An error answer: "a JSON error message and error code"
/// (`/docs/common_errors`). Only the code is read.
#[derive(Deserialize)]
pub(super) struct ErrorBody {
    #[serde(rename = "ECODE")]
    pub code: Option<String>,
}
