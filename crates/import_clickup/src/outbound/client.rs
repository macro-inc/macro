//! ClickUp API v2 reads through the user's connected ClickUp API. Every
//! request, parameter and paging rule follows the official reference; see
//! `SPEC.md` at the crate root for the page behind each one.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use connectors::ApiConnectionsService;
use http::Method;
use import_tracker::domain::model::{
    Comment, ForbiddenReason, Group, GroupKind, Inventory, Issue, IssueDates, ObjectId,
    TrackerConnections, TrackerError, User,
};
use import_tracker::outbound::connection::{Connections, RateLimitHeaders, Session};
use macro_user_id::user_id::MacroUserIdStr;
use serde::de::DeserializeOwned;
use serde_json::Value;

mod wire;
use wire::*;

#[cfg(test)]
mod test;

/// Every ClickUp API v2 request starts here (the reference's server URL).
const API: &str = "https://api.clickup.com/api/v2";

/// Get Task Comments answers at most this many comments per page.
const COMMENTS_PER_PAGE: usize = 25;

/// Where the next page of a task's comments starts: the `date` and `id` of
/// the last (oldest) comment of the page before.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommentCursor {
    /// The comment's `date`, Unix milliseconds.
    pub date: u64,
    /// The comment's `id`.
    pub id: ObjectId,
}

/// The closed set of ClickUp reads. Every one is a GET; callers cannot
/// supply a URL, method, or body.
#[derive(Debug, Clone)]
pub enum ClickupRead {
    /// Get Authorized Workspaces: the Workspaces and their members.
    Workspaces,
    /// Get Spaces of one Workspace (archived ones are left out).
    Spaces {
        /// The Workspace (`team_id`).
        workspace: ObjectId,
    },
    /// Get Folders of one Space, subfolders included.
    Folders {
        /// The Space.
        space: ObjectId,
    },
    /// Get Folderless Lists of one Space.
    FolderlessLists {
        /// The Space.
        space: ObjectId,
    },
    /// Get Lists of one Folder.
    Lists {
        /// The Folder.
        folder: ObjectId,
    },
    /// One page of Get Tasks for one List: subtasks and closed tasks
    /// included, descriptions in Markdown.
    Tasks {
        /// The List.
        list: ObjectId,
        /// Page number, from 0.
        page: u32,
    },
    /// One page of Get Task Comments, newest first.
    Comments {
        /// The task.
        task: ObjectId,
        /// Where the page starts; `None` for the newest comments.
        after: Option<CommentCursor>,
    },
}

impl ClickupRead {
    /// Every ClickUp read is a GET with no body.
    pub fn method(&self) -> Method {
        match self {
            Self::Workspaces
            | Self::Spaces { .. }
            | Self::Folders { .. }
            | Self::FolderlessLists { .. }
            | Self::Lists { .. }
            | Self::Tasks { .. }
            | Self::Comments { .. } => Method::GET,
        }
    }

    /// The fixed ClickUp URL for this read.
    pub fn url(&self) -> String {
        match self {
            Self::Workspaces => format!("{API}/team"),
            Self::Spaces { workspace } => format!("{API}/team/{}/space", workspace.as_str()),
            Self::Folders { space } => format!("{API}/space/{}/folder", space.as_str()),
            Self::FolderlessLists { space } => format!("{API}/space/{}/list", space.as_str()),
            Self::Lists { folder } => format!("{API}/folder/{}/list", folder.as_str()),
            Self::Tasks { list, page } => format!(
                "{API}/list/{}/task?page={page}&include_closed=true&subtasks=true&include_markdown_description=true",
                list.as_str()
            ),
            Self::Comments { task, after: None } => {
                format!("{API}/task/{}/comment", task.as_str())
            }
            Self::Comments {
                task,
                after: Some(cursor),
            } => format!(
                "{API}/task/{}/comment?start={}&start_id={}",
                task.as_str(),
                cursor.date,
                cursor.id.as_str()
            ),
        }
    }
}

/// ClickUp's catalog app.
const CLICKUP_APP: &str = "clickup";

/// ClickUp's rate limit on the Free Forever, Unlimited and Business plans:
/// 100 requests a minute per token.
const REQUEST_INTERVAL: Duration = Duration::from_millis(600);

/// Why ClickUp refused a read, from the error codes its reference lists
/// under Common Errors. The rest of the body is dropped.
fn forbidden_reason(body: &str) -> ForbiddenReason {
    if lazy_regex::regex_is_match!(r"\bOAUTH_0(?:19|21|25|77)\b", body) {
        ForbiddenReason::AccessRevoked
    } else if lazy_regex::regex_is_match!(r"\bOAUTH_0(?:23|26|27|29|3\d|4[0-5])\b", body) {
        ForbiddenReason::WorkspaceNotAuthorized
    } else {
        ForbiddenReason::Other
    }
}

/// ClickUp inventories through users' ClickUp connections that provide
/// ClickUp's API.
pub struct ClickupConnections<S>(Connections<S>);

impl<S: ApiConnectionsService> ClickupConnections<S> {
    /// Space calls on each account within ClickUp's per-token limit, and
    /// honor its `X-RateLimit-*` window.
    pub fn new(service: Arc<S>) -> Self {
        Self(
            Connections::new(service, CLICKUP_APP, REQUEST_INTERVAL)
                .with_rate_limit_headers(RateLimitHeaders::UnixSeconds)
                .with_forbidden_classifier(forbidden_reason),
        )
    }
}

#[async_trait]
impl<S: ApiConnectionsService> TrackerConnections for ClickupConnections<S> {
    #[tracing::instrument(
        name = "clickup.inventory",
        skip_all,
        fields(workspaces, groups, issues, users, warnings),
        err
    )]
    async fn inventory(
        &self,
        user: &MacroUserIdStr<'static>,
        progress: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> Result<Inventory, TrackerError> {
        let client = Client(self.0.open(user).await?);
        let workspaces: Workspaces = client.request(ClickupRead::Workspaces).await?;
        let span = tracing::Span::current();
        span.record("workspaces", workspaces.teams.len());
        let mut inventory = Inventory::default();
        for raw in workspaces.teams {
            let Some(workspace) = decode::<Workspace>(raw, "a Workspace", &mut inventory.warnings)
            else {
                continue;
            };
            client
                .workspace(workspace, &mut inventory, progress)
                .await?;
        }
        span.record("groups", inventory.groups.len());
        span.record("issues", inventory.issues.len());
        span.record("users", inventory.users.len());
        span.record("warnings", inventory.warnings.len());
        Ok(inventory)
    }
}

struct Client<S>(Session<S>);

impl<S: ApiConnectionsService> Client<S> {
    async fn request<T: DeserializeOwned>(&self, read: ClickupRead) -> Result<T, TrackerError> {
        serde_json::from_value(self.0.read(read.method(), &read.url(), None).await?)
            .map_err(|error| TrackerError::Decode(error.to_string()))
    }

    /// Read one Workspace: its members, then each Space's Folders and
    /// Lists, then every List's tasks.
    #[tracing::instrument(
        name = "clickup.workspace",
        skip_all,
        fields(workspace_id = workspace.id.as_str(), spaces, lists, issues),
        err
    )]
    async fn workspace(
        &self,
        workspace: Workspace,
        inventory: &mut Inventory,
        progress: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> Result<(), TrackerError> {
        let workspace_key = key("workspace", &workspace.id)?;
        inventory.groups.push(Group {
            id: workspace_key.clone(),
            title: workspace.name,
            kind: GroupKind::Workspace,
            parent: None,
            url: None,
            description: None,
        });
        for member in workspace.members {
            let id = ObjectId::parse(member.user.id.to_string())?;
            if inventory.users.iter().any(|user| user.id == id) {
                continue;
            }
            inventory.users.push(User {
                id,
                name: member
                    .user
                    .username
                    .unwrap_or_else(|| "Unnamed member".into()),
                email: member.user.email,
            });
        }

        let spaces: Spaces = self
            .request(ClickupRead::Spaces {
                workspace: workspace.id.clone(),
            })
            .await?;
        let span = tracing::Span::current();
        span.record("spaces", spaces.spaces.len());
        let mut lists = Vec::new();
        for raw in spaces.spaces {
            let Some(space) = decode::<Space>(raw, "a Space", &mut inventory.warnings) else {
                continue;
            };
            let space_key = key("space", &space.id)?;
            inventory.groups.push(Group {
                id: space_key.clone(),
                title: space.name,
                kind: GroupKind::Space,
                parent: Some(workspace_key.clone()),
                url: None,
                description: None,
            });

            let folders: Folders = self
                .request(ClickupRead::Folders {
                    space: space.id.clone(),
                })
                .await?;
            for raw in folders.folders {
                let Some(folder) = decode::<Folder>(raw, "a Folder", &mut inventory.warnings)
                else {
                    continue;
                };
                // Subfolders come in the same flat list; each names its
                // parent Folder.
                let parent = match &folder.parent_folder {
                    Some(parent) => key("folder", parent)?,
                    None => space_key.clone(),
                };
                let folder_key = key("folder", &folder.id)?;
                inventory.groups.push(Group {
                    id: folder_key.clone(),
                    title: folder.name,
                    kind: GroupKind::Folder,
                    parent: Some(parent),
                    url: None,
                    description: None,
                });
                let in_folder: Lists = self
                    .request(ClickupRead::Lists {
                        folder: folder.id.clone(),
                    })
                    .await?;
                lists.extend(self.lists(in_folder, &folder_key, inventory)?);
            }

            let folderless: Lists = self
                .request(ClickupRead::FolderlessLists {
                    space: space.id.clone(),
                })
                .await?;
            lists.extend(self.lists(folderless, &space_key, inventory)?);
        }
        span.record("lists", lists.len());
        progress(inventory.issues.len(), inventory.groups.len());

        let before = inventory.issues.len();
        for list in lists {
            self.tasks(&list, inventory).await?;
            progress(inventory.issues.len(), inventory.groups.len());
        }
        span.record("issues", inventory.issues.len() - before);
        Ok(())
    }

    /// Record `lists` as groups under `parent`, returning their ids.
    fn lists(
        &self,
        lists: Lists,
        parent: &ObjectId,
        inventory: &mut Inventory,
    ) -> Result<Vec<ObjectId>, TrackerError> {
        let mut ids = Vec::new();
        for raw in lists.lists {
            let Some(list) = decode::<List>(raw, "a List", &mut inventory.warnings) else {
                continue;
            };
            inventory.groups.push(Group {
                id: key("list", &list.id)?,
                title: list.name,
                kind: GroupKind::List,
                parent: Some(parent.clone()),
                url: None,
                description: list.content.filter(|content| !content.trim().is_empty()),
            });
            ids.push(list.id);
        }
        Ok(ids)
    }

    /// Every task whose home List is `list`, page by page from 0 until a
    /// page says it is the last or comes back empty. A page that only
    /// repeats tasks already read fails rather than looping.
    async fn tasks(&self, list: &ObjectId, inventory: &mut Inventory) -> Result<(), TrackerError> {
        let group = key("list", list)?;
        let mut seen = HashSet::new();
        let mut page = 0;
        loop {
            let found: TasksPage = self
                .request(ClickupRead::Tasks {
                    list: list.clone(),
                    page,
                })
                .await?;
            if found.tasks.is_empty() {
                return Ok(());
            }
            let mut decoded = 0;
            let mut new = 0;
            for raw in found.tasks {
                let Some(task) = decode::<WireTask>(raw, "a task", &mut inventory.warnings) else {
                    continue;
                };
                decoded += 1;
                if !seen.insert(task.id.clone()) {
                    continue;
                }
                new += 1;
                let comments = self.comments(&task.id, &mut inventory.warnings).await?;
                inventory.issues.push(issue(task, &group, comments));
            }
            if decoded > 0 && new == 0 {
                return Err(TrackerError::Decode(
                    "ClickUp repeated a page of tasks".into(),
                ));
            }
            if found.last_page == Some(true) {
                return Ok(());
            }
            page = page
                .checked_add(1)
                .ok_or_else(|| TrackerError::Decode("ClickUp task pages never ended".into()))?;
        }
    }

    /// Every comment on `task`, oldest first. ClickUp answers newest first,
    /// 25 at a time; a shorter page is the last, and the next page starts
    /// at the last comment's `date` and `id`.
    async fn comments(
        &self,
        task: &ObjectId,
        warnings: &mut Vec<String>,
    ) -> Result<Vec<Comment>, TrackerError> {
        let mut comments = Vec::new();
        let mut cursors = HashSet::new();
        let mut after = None;
        loop {
            let page: Comments = self
                .request(ClickupRead::Comments {
                    task: task.clone(),
                    after,
                })
                .await?;
            let count = page.comments.len();
            let mut last = None;
            for raw in page.comments {
                let Some(comment) = decode::<WireComment>(raw, "a comment", warnings) else {
                    continue;
                };
                let date = comment.date.parse::<u64>().map_err(|_| {
                    TrackerError::Decode("a ClickUp comment date is not Unix milliseconds".into())
                })?;
                last = Some(CommentCursor {
                    date,
                    id: comment.id.clone(),
                });
                comments.push(Comment {
                    id: comment.id,
                    author: comment
                        .user
                        .and_then(|user| user.username)
                        .unwrap_or_else(|| "Unknown author".into()),
                    body: comment.comment_text,
                    created_at: millis(&comment.date).map(|at| at.to_rfc3339()),
                });
            }
            if count < COMMENTS_PER_PAGE {
                break;
            }
            let cursor = last.ok_or_else(|| {
                TrackerError::Decode("a full page of ClickUp comments had none readable".into())
            })?;
            if !cursors.insert(cursor.clone()) {
                return Err(TrackerError::Decode(
                    "ClickUp repeated a page of task comments".into(),
                ));
            }
            after = Some(cursor);
        }
        comments.reverse();
        Ok(comments)
    }
}

/// A ClickUp task as a tracker issue in `list`.
fn issue(task: WireTask, list: &ObjectId, comments: Vec<Comment>) -> Issue {
    let dates = match (
        task.date_created.as_deref().and_then(millis),
        task.date_updated.as_deref().and_then(millis),
    ) {
        (Some(created), Some(updated)) => Some(IssueDates { created, updated }),
        _ => None,
    };
    Issue {
        identifier: task
            .custom_id
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| task.id.as_str().to_owned()),
        id: task.id,
        title: task.name,
        description: task
            .markdown_description
            .filter(|markdown| !markdown.trim().is_empty())
            .or(task.description)
            .unwrap_or_default(),
        status: task.status.status,
        status_category: task.status.kind,
        issue_type: None,
        priority: task.priority.map(|priority| priority.priority),
        // A Macro task has one assignee: the first one whose email ClickUp
        // shows, matched against the team.
        assignee_email: task
            .assignees
            .into_iter()
            .find_map(|assignee| match assignee {
                Assignee::User(user) => user.email,
                Assignee::Id(_) => None,
            }),
        due_date: task
            .due_date
            .as_deref()
            .and_then(millis)
            .map(|due| due.date_naive().to_string()),
        labels: task.tags.into_iter().map(Tag::name).collect(),
        estimate: task.points,
        parent: task.parent,
        group: Some(list.clone()),
        team: None,
        cycle: None,
        url: task.url,
        comments,
        dates,
    }
}

/// A group's id: ClickUp's Workspace, Space, Folder and List ids are
/// separate number spaces, so each is prefixed by its kind.
fn key(kind: &str, id: &ObjectId) -> Result<ObjectId, TrackerError> {
    ObjectId::parse(format!("{kind}:{}", id.as_str()))
}

/// A Unix-milliseconds string as a time.
fn millis(value: &str) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp_millis(value.parse().ok()?)
}

/// Decode one item, or warn and skip it. The warning names what was
/// skipped, never its content: serde's message can quote field values.
fn decode<T: DeserializeOwned>(raw: Value, what: &str, warnings: &mut Vec<String>) -> Option<T> {
    match serde_json::from_value(raw) {
        Ok(item) => Some(item),
        Err(_) => {
            warnings.push(format!(
                "Skipped {what} ClickUp sent in an unreadable shape."
            ));
            None
        }
    }
}
