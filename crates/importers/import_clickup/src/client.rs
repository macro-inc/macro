//! ClickUp API v2 reads through the user's connected ClickUp API. Every
//! request, parameter and paging rule follows the official reference; see
//! `SPEC.md` at the crate root for the page behind each one.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use http::Method;
use integrations_core::service::ApiConnectionsService;
use macro_user_id::user_id::MacroUserIdStr;
use serde::de::DeserializeOwned;
use serde_json::Value;
use {
    import_tracker_core::model::Comment, import_tracker_core::model::ForbiddenReason,
    import_tracker_core::model::Group, import_tracker_core::model::GroupKind,
    import_tracker_core::model::Inventory, import_tracker_core::model::Issue,
    import_tracker_core::model::IssueDates, import_tracker_core::model::ObjectId,
    import_tracker_core::model::TrackerConnections, import_tracker_core::model::TrackerError,
    import_tracker_core::model::User,
};
use {
    import_tracker_outbound::connection::Connections,
    import_tracker_outbound::connection::RateLimitHeaders,
    import_tracker_outbound::connection::Session, import_tracker_outbound::connection::import_job,
};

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
    /// Get Spaces of one Workspace, archived ones left out.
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
            Self::Spaces { workspace } => {
                format!("{API}/team/{}/space?archived=false", workspace.as_str())
            }
            Self::Folders { space } => {
                format!("{API}/space/{}/folder?archived=false", space.as_str())
            }
            Self::FolderlessLists { space } => {
                format!("{API}/space/{}/list?archived=false", space.as_str())
            }
            Self::Lists { folder } => {
                format!("{API}/folder/{}/list?archived=false", folder.as_str())
            }
            Self::Tasks { list, page } => format!(
                "{API}/list/{}/task?page={page}&archived=false&include_closed=true&subtasks=true&include_markdown_description=true",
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

/// ClickUp's limits are per minute; a reset further out than this is not
/// believed.
const MAX_HOLD: Duration = Duration::from_secs(15 * 60);

/// An untimed due date is 4 a.m. in the local time of the user who set it
/// (`/docs/general-time`), and the response carries no time zone or
/// has-a-time flag. Ten hours past that instant lands on the same calendar
/// day for every zone from UTC-09:30 to UTC+14:00; see `SPEC.md`.
const DUE_DATE_SHIFT: chrono::Duration = chrono::Duration::hours(10);

impl ClickupRead {
    /// The read's name, recorded instead of anything the provider sent.
    fn operation(&self) -> &'static str {
        match self {
            Self::Workspaces => {
                "a ClickUp Get Authorized Workspaces response with an unexpected shape"
            }
            Self::Spaces { .. } => "a ClickUp Get Spaces response with an unexpected shape",
            Self::Folders { .. } => "a ClickUp Get Folders response with an unexpected shape",
            Self::FolderlessLists { .. } => {
                "a ClickUp Get Folderless Lists response with an unexpected shape"
            }
            Self::Lists { .. } => "a ClickUp Get Lists response with an unexpected shape",
            Self::Tasks { .. } => "a ClickUp Get Tasks response with an unexpected shape",
            Self::Comments { .. } => {
                "a ClickUp Get Task Comments response with an unexpected shape"
            }
        }
    }
}

/// Why ClickUp refused a read, from the error code (`ECODE`) of its answer:
/// the codes its reference lists under Common Errors. The message and the
/// rest of the body are never read.
fn forbidden_reason(body: &str) -> ForbiddenReason {
    let code = serde_json::from_str::<ErrorBody>(body)
        .ok()
        .and_then(|error| error.code);
    let Some(number) = code
        .as_deref()
        .and_then(|code| code.strip_prefix("OAUTH_"))
        .filter(|number| lazy_regex::regex_is_match!(r"^\d{3}$", number))
        .and_then(|number| number.parse::<u16>().ok())
    else {
        return ForbiddenReason::Other;
    };
    match number {
        19 | 21 | 25 | 77 => ForbiddenReason::AccessRevoked,
        23 | 26 | 27 | 29..=45 => ForbiddenReason::WorkspaceNotAuthorized,
        _ => ForbiddenReason::Other,
    }
}

/// ClickUp inventories through users' ClickUp connections that provide
/// ClickUp's API.
pub struct ClickupConnections<Service>(Connections<Service>);

impl<Service: ApiConnectionsService> ClickupConnections<Service> {
    /// Space calls on each account within ClickUp's per-token limit, and
    /// honor its `X-RateLimit-*` window.
    pub fn new(service: Arc<Service>) -> Self {
        Self(
            Connections::new(service, CLICKUP_APP, REQUEST_INTERVAL)
                .with_rate_limit_headers(RateLimitHeaders::UnixSeconds)
                .with_max_hold(MAX_HOLD)
                .with_forbidden_classifier(forbidden_reason),
        )
    }
}

#[async_trait]
impl<Service: ApiConnectionsService> TrackerConnections for ClickupConnections<Service> {
    #[tracing::instrument(
        name = "clickup.inventory",
        skip_all,
        fields(workspaces, groups, issues, users, warnings),
        err
    )]
    async fn inventory(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        progress: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> Result<Inventory, TrackerError> {
        let client = Client(self.0.open(user, import_job(job)).await?);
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

/// Each Workspace member's email by user id, for resolving bare assignee
/// ids; `None` where ClickUp shows no email.
type Members = HashMap<u64, Option<String>>;

struct Client<Service>(Session<Service>);

impl<Service: ApiConnectionsService> Client<Service> {
    async fn request<Response: DeserializeOwned>(
        &self,
        read: ClickupRead,
    ) -> Result<Response, TrackerError> {
        serde_json::from_value(self.0.read(read.method(), &read.url(), None).await?)
            .map_err(|_| TrackerError::Decode(read.operation()))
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
        let workspace_key = key(GroupKind::Workspace, &workspace.id)?;
        inventory.groups.push(Group {
            id: workspace_key.clone(),
            title: workspace.name,
            kind: GroupKind::Workspace,
            parent: None,
            url: None,
            description: None,
        });
        let mut members = Members::new();
        for raw in workspace.members {
            let Some(member) = decode::<Member>(raw, "a Workspace member", &mut inventory.warnings)
            else {
                continue;
            };
            members.insert(member.user.id, member.user.email.clone());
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
            let space_key = key(GroupKind::Space, &space.id)?;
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
                    Some(parent) => key(GroupKind::Folder, parent)?,
                    None => space_key.clone(),
                };
                let folder_key = key(GroupKind::Folder, &folder.id)?;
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
                lists.extend(record_lists(in_folder, &folder_key, inventory)?);
            }

            let folderless: Lists = self
                .request(ClickupRead::FolderlessLists {
                    space: space.id.clone(),
                })
                .await?;
            lists.extend(record_lists(folderless, &space_key, inventory)?);
        }
        span.record("lists", lists.len());
        progress(inventory.issues.len(), inventory.groups.len());

        let before = inventory.issues.len();
        for list in lists {
            self.tasks(&list, &members, inventory).await?;
            progress(inventory.issues.len(), inventory.groups.len());
        }
        span.record("issues", inventory.issues.len() - before);
        Ok(())
    }

    /// Every task whose home List is `list`, page by page from 0 until a
    /// page says it is the last or comes back empty. A page whose rows were
    /// all read already fails rather than looping, and so does a page of
    /// rows with no readable ids, whose repetition could not be seen.
    async fn tasks(
        &self,
        list: &ObjectId,
        members: &Members,
        inventory: &mut Inventory,
    ) -> Result<(), TrackerError> {
        let group = key(GroupKind::List, list)?;
        // Every row id read so far, readable or not, apart from the tasks
        // emitted: a page repeating rows that never decoded is a repeat too.
        let mut rows_seen = HashSet::new();
        let mut emitted = HashSet::new();
        let mut page = 0;
        loop {
            let found: TasksPage = self
                .request(ClickupRead::Tasks {
                    list: list.clone(),
                    page,
                })
                .await?;
            let last = found.last_page == Some(true);
            let Some(rows) = found.tasks else {
                if last {
                    return Ok(());
                }
                return Err(TrackerError::Decode(
                    "a ClickUp Get Tasks page without tasks that is not the last",
                ));
            };
            if rows.is_empty() {
                return Ok(());
            }
            let ids: Vec<ObjectId> = rows
                .iter()
                .filter_map(|row| serde_json::from_value::<RowId>(row.clone()).ok())
                .map(|row| row.id)
                .collect();
            if ids.is_empty() {
                return Err(TrackerError::Decode(
                    "a ClickUp Get Tasks page with no readable task ids",
                ));
            }
            if ids.iter().all(|id| rows_seen.contains(id)) {
                return Err(TrackerError::Decode("ClickUp repeated a page of tasks"));
            }
            rows_seen.extend(ids);
            for raw in rows {
                let Some(task) = decode::<WireTask>(raw, "a task", &mut inventory.warnings) else {
                    continue;
                };
                if !emitted.insert(task.id.clone()) {
                    continue;
                }
                let comments = self.comments(&task.id, &mut inventory.warnings).await?;
                let issue = issue(task, &group, members, comments);
                if issue.due_at.is_some() && issue.due_date.is_none() {
                    warn_once(
                        &mut inventory.warnings,
                        "Omitted a ClickUp due date too far in the future to place on a calendar day.",
                    );
                }
                inventory.issues.push(issue);
            }
            if last {
                return Ok(());
            }
            page = page
                .checked_add(1)
                .ok_or(TrackerError::Decode("ClickUp task pages never ended"))?;
        }
    }

    /// Every comment on `task`, oldest first. ClickUp answers newest first,
    /// 25 at a time; a shorter page is the last, and the next page starts
    /// at the last row's `date` and `id`, read from the row whatever its
    /// content.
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
            let cursor = match page.comments.last() {
                Some(row) if count >= COMMENTS_PER_PAGE => Some(cursor(row)?),
                _ => None,
            };
            for raw in page.comments {
                let Some(comment) = decode::<WireComment>(raw, "a comment", warnings) else {
                    continue;
                };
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
            let Some(cursor) = cursor else {
                break;
            };
            if !cursors.insert(cursor.clone()) {
                return Err(TrackerError::Decode(
                    "ClickUp repeated a page of task comments",
                ));
            }
            after = Some(cursor);
        }
        comments.reverse();
        Ok(comments)
    }
}

/// The next comment page's cursor from the last row of a full page.
fn cursor(row: &Value) -> Result<CommentCursor, TrackerError> {
    let row: CommentRow = serde_json::from_value(row.clone()).map_err(|_| {
        TrackerError::Decode("a full page of ClickUp comments whose last row has no id and date")
    })?;
    let date = row.date.parse::<u64>().map_err(|_| {
        TrackerError::Decode("a ClickUp comment date that is not Unix milliseconds")
    })?;
    Ok(CommentCursor { date, id: row.id })
}

/// Record `lists` as groups under `parent`, returning their ids.
fn record_lists(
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
            id: key(GroupKind::List, &list.id)?,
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

/// A ClickUp task as a tracker issue in `list`.
fn issue(task: WireTask, list: &ObjectId, members: &Members, comments: Vec<Comment>) -> Issue {
    let dates = match (
        task.date_created.as_deref().and_then(millis),
        task.date_updated.as_deref().and_then(millis),
    ) {
        (Some(created), Some(updated)) => Some(IssueDates { created, updated }),
        _ => None,
    };
    let due_at = task.due_date.as_deref().and_then(millis);
    let description = [
        task.markdown_description,
        task.description,
        task.text_content,
    ]
    .into_iter()
    .flatten()
    .find(|text| !text.trim().is_empty())
    .unwrap_or_default();
    Issue {
        identifier: task
            .custom_id
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| task.id.as_str().to_owned()),
        id: task.id,
        title: task.name,
        description,
        status: task.status.status,
        status_category: match task.status.kind {
            StatusType::Open => "open".to_owned(),
            StatusType::Custom => "custom".to_owned(),
            StatusType::Done => "done".to_owned(),
            StatusType::Closed => "closed".to_owned(),
            StatusType::Unknown(label) => label,
        },
        issue_type: None,
        priority: task.priority.map(|priority| match priority.priority {
            Priority::Urgent => "urgent".to_owned(),
            Priority::High => "high".to_owned(),
            Priority::Normal => "normal".to_owned(),
            Priority::Low => "low".to_owned(),
            Priority::Unknown(label) => label,
        }),
        // A Macro task has one assignee: the first one with an email,
        // ClickUp's own or the Workspace member's with that id.
        assignee_email: task
            .assignees
            .into_iter()
            .find_map(|assignee| assignee_email(assignee, members)),
        due_date: due_at
            .and_then(|due| due.checked_add_signed(DUE_DATE_SHIFT))
            .map(|due| due.date_naive().to_string()),
        due_at,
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

/// An assignee's email: its own, else the Workspace member's with its id.
fn assignee_email(assignee: Assignee, members: &Members) -> Option<String> {
    match assignee {
        Assignee::User(user) => user
            .email
            .or_else(|| members.get(&user.id).cloned().flatten()),
        Assignee::Id(id) => members.get(&id.parse().ok()?).cloned().flatten(),
    }
}

/// A group's id: ClickUp's Workspace, Space, Folder and List ids are
/// separate number spaces, so each is prefixed by its kind.
fn key(kind: GroupKind, id: &ObjectId) -> Result<ObjectId, TrackerError> {
    let prefix = match kind {
        GroupKind::Workspace => "workspace",
        GroupKind::Space => "space",
        GroupKind::Folder => "folder",
        GroupKind::List => "list",
        GroupKind::Team | GroupKind::Initiative | GroupKind::Project | GroupKind::Epic => {
            return Err(TrackerError::Decode("a group kind ClickUp does not have"));
        }
    };
    ObjectId::parse(format!("{prefix}:{}", id.as_str()))
}

/// Record `warning` unless the inventory already has it: one each, however
/// many items it applies to.
fn warn_once(warnings: &mut Vec<String>, warning: &str) {
    if !warnings.iter().any(|seen| seen == warning) {
        warnings.push(warning.to_owned());
    }
}

/// A Unix-milliseconds string as a time.
fn millis(value: &str) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp_millis(value.parse().ok()?)
}

/// Decode one item, or warn and skip it. The warning names what was
/// skipped, never its content: serde's message can quote field values.
fn decode<Item: DeserializeOwned>(
    raw: Value,
    what: &str,
    warnings: &mut Vec<String>,
) -> Option<Item> {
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
