//! ClickUp API v2 response shapes, as the reference documents them. Each
//! struct names the reference page it follows; only the fields the importer
//! reads are kept, and serde ignores the rest.

use import_tracker::domain::model::ObjectId;
use serde::Deserialize;
use serde_json::Value;

/// Get Authorized Workspaces (`GET /v2/team`): the Workspaces the grant may
/// read. Items are decoded one by one so one bad Workspace is a warning.
#[derive(Deserialize)]
pub(super) struct Workspaces {
    pub teams: Vec<Value>,
}

/// A Workspace (`Team` in the reference). `members` is the only
/// Workspace-wide member listing in API v2.
#[derive(Deserialize)]
pub(super) struct Workspace {
    pub id: ObjectId,
    pub name: String,
    #[serde(default)]
    pub members: Vec<Member>,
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
/// tasks. The reference marks neither field required.
#[derive(Deserialize)]
pub(super) struct TasksPage {
    #[serde(default)]
    pub tasks: Vec<Value>,
    pub last_page: Option<bool>,
}

/// A task. Get Tasks' schema and Get Task's disagree on `assignees` and
/// `tags` (strings there, objects here), so both are read.
#[derive(Deserialize)]
pub(super) struct WireTask {
    pub id: ObjectId,
    pub custom_id: Option<String>,
    pub name: String,
    pub description: Option<String>,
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

/// A task's status: its name and its type (`open`, `custom`, `done` or
/// `closed`).
#[derive(Deserialize)]
pub(super) struct WireStatus {
    pub status: String,
    #[serde(rename = "type")]
    pub kind: String,
}

/// A task's priority: `urgent`, `high`, `normal` or `low`.
#[derive(Deserialize)]
pub(super) struct WirePriority {
    pub priority: String,
}

/// An assignee: a user object (Get Task) or a bare id (Get Tasks' schema).
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Assignee {
    User(WireUser),
    Id(
        #[expect(dead_code, reason = "a bare id carries no email to match")]
        String,
    ),
}

/// A tag: an object with a name (Get Task) or a bare name (Get Tasks'
/// schema).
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

/// A comment. `comment_text` is its plain text; `date` is Unix
/// milliseconds as a string, and with `id` it is the next page's cursor.
#[derive(Deserialize)]
pub(super) struct WireComment {
    pub id: ObjectId,
    pub comment_text: String,
    pub user: Option<WireUser>,
    pub date: String,
}
