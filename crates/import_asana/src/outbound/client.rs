//! Asana REST reads through the user's connected Asana API
//! (https://developers.asana.com/reference/rest-api-reference).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use connectors::ApiConnectionsService;
use http::Method;
use import_tracker::domain::model::{
    Comment, Group, GroupKind, Inventory, Issue, ObjectId, TrackerConnections, TrackerError, User,
};
use import_tracker::outbound::connection::{Connections, RateLimitHeaders, Session};
use macro_user_id::user_id::MacroUserIdStr;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tracing::Instrument;

mod wire;
use wire::*;

#[cfg(test)]
mod test;

/// Asana's REST API root.
const API: &str = "https://app.asana.com/api/1.0";
/// The largest page Asana serves (https://developers.asana.com/docs/pagination).
const PAGE_SIZE: &str = "100";
/// Every task field the mapping reads, for project tasks and subtasks alike.
const TASK_FIELDS: &str = "name,notes,completed,due_on,due_at,assignee,parent,memberships.project,memberships.section.name,tags.name,custom_fields.display_value,dependencies,num_subtasks,permalink_url,resource_subtype";

/// The closed set of Asana reads, all GETs on [`API`]; callers cannot supply
/// a path, method or body.
#[derive(Debug, Clone)]
pub enum AsanaRead {
    /// One page of the workspaces the user belongs to.
    Workspaces {
        /// Continuation token from the previous page.
        offset: Option<String>,
    },
    /// One page of a workspace's members.
    Users {
        /// Workspace gid.
        workspace: ObjectId,
        /// Continuation token from the previous page.
        offset: Option<String>,
    },
    /// One page of a workspace's projects, archived ones included.
    Projects {
        /// Workspace gid.
        workspace: ObjectId,
        /// Continuation token from the previous page.
        offset: Option<String>,
    },
    /// One page of a project's tasks, completed ones included.
    Tasks {
        /// Project gid.
        project: ObjectId,
        /// Continuation token from the previous page.
        offset: Option<String>,
    },
    /// One page of a task's direct subtasks.
    Subtasks {
        /// Parent task gid.
        task: ObjectId,
        /// Continuation token from the previous page.
        offset: Option<String>,
    },
    /// One page of a task's comments.
    Stories {
        /// Task gid.
        task: ObjectId,
        /// Continuation token from the previous page.
        offset: Option<String>,
    },
}

impl AsanaRead {
    /// The fixed Asana URL for this read.
    pub fn url(&self) -> String {
        let (path, filter, fields, offset) = match self {
            Self::Workspaces { offset } => ("workspaces".to_string(), None, "name", offset),
            Self::Users { workspace, offset } => (
                "users".to_string(),
                Some(("workspace", workspace.as_str())),
                "name,email",
                offset,
            ),
            Self::Projects { workspace, offset } => (
                "projects".to_string(),
                Some(("workspace", workspace.as_str())),
                "name,notes,permalink_url,team.name",
                offset,
            ),
            Self::Tasks { project, offset } => (
                "tasks".to_string(),
                Some(("project", project.as_str())),
                TASK_FIELDS,
                offset,
            ),
            Self::Subtasks { task, offset } => (
                format!("tasks/{}/subtasks", task.as_str()),
                None,
                TASK_FIELDS,
                offset,
            ),
            Self::Stories { task, offset } => (
                format!("tasks/{}/stories", task.as_str()),
                Some(("resource_subtype", "comment_added")),
                "resource_subtype,text,created_at,created_by.name",
                offset,
            ),
        };
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if let Some((name, value)) = filter {
            query.append_pair(name, value);
        }
        query.append_pair("limit", PAGE_SIZE);
        query.append_pair("opt_fields", fields);
        if let Some(offset) = offset {
            query.append_pair("offset", offset);
        }
        format!("{API}/{path}?{}", query.finish())
    }

    /// The same read, continued at `offset`.
    fn at(self, next: String) -> Self {
        let offset = Some(next);
        match self {
            Self::Workspaces { .. } => Self::Workspaces { offset },
            Self::Users { workspace, .. } => Self::Users { workspace, offset },
            Self::Projects { workspace, .. } => Self::Projects { workspace, offset },
            Self::Tasks { project, .. } => Self::Tasks { project, offset },
            Self::Subtasks { task, .. } => Self::Subtasks { task, offset },
            Self::Stories { task, .. } => Self::Stories { task, offset },
        }
    }

    /// Whether this read lists what is under one task, which may have been
    /// deleted since it was listed.
    fn under_task(&self) -> bool {
        match self {
            Self::Subtasks { .. } | Self::Stories { .. } => true,
            Self::Workspaces { .. }
            | Self::Users { .. }
            | Self::Projects { .. }
            | Self::Tasks { .. } => false,
        }
    }

    /// The task this read lists what is under, if it does.
    fn task(&self) -> Option<&ObjectId> {
        match self {
            Self::Subtasks { task, .. } | Self::Stories { task, .. } => Some(task),
            Self::Workspaces { .. }
            | Self::Users { .. }
            | Self::Projects { .. }
            | Self::Tasks { .. } => None,
        }
    }

    /// What this read lists, for warnings and errors.
    fn noun(&self) -> &'static str {
        match self {
            Self::Workspaces { .. } => "workspace",
            Self::Users { .. } => "user",
            Self::Projects { .. } => "project",
            Self::Tasks { .. } | Self::Subtasks { .. } => "task",
            Self::Stories { .. } => "comment",
        }
    }

    /// A fixed description of how this read's listing failed: a decode
    /// error names what failed, never a value.
    fn failure(&self, failure: ListingFailure) -> &'static str {
        macro_rules! named {
            ($noun:literal) => {
                match failure {
                    ListingFailure::Malformed => concat!("malformed Asana ", $noun, " page"),
                    ListingFailure::Unreadable => concat!("no Asana ", $noun, " could be read"),
                    ListingFailure::EmptyOffset => {
                        concat!("Asana ", $noun, " page has an empty offset")
                    }
                    ListingFailure::RepeatedOffset => {
                        concat!("Asana ", $noun, " pagination offset repeated")
                    }
                }
            };
        }
        match self {
            Self::Workspaces { .. } => named!("workspace"),
            Self::Users { .. } => named!("user"),
            Self::Projects { .. } => named!("project"),
            Self::Tasks { .. } | Self::Subtasks { .. } => named!("task"),
            Self::Stories { .. } => named!("comment"),
        }
    }
}

/// How a listing failed.
#[derive(Debug, Clone, Copy)]
enum ListingFailure {
    /// A page that is not the expected JSON.
    Malformed,
    /// A required listing none of whose pages could be read.
    Unreadable,
    /// A next page without an offset.
    EmptyOffset,
    /// A next page whose offset was already read.
    RepeatedOffset,
}

/// Asana's catalog app.
const ASANA_APP: &str = "asana";

/// Asana inventories through users' Asana connections that provide Asana's API.
pub struct AsanaConnections<S>(Connections<S>);

impl<S: ApiConnectionsService> AsanaConnections<S> {
    /// Space calls on each account to stay under the free plan's 150
    /// requests a minute (https://developers.asana.com/docs/rate-limits).
    pub fn new(service: Arc<S>) -> Self {
        // Asana says when to retry with `Retry-After` alone.
        Self(
            Connections::new(service, ASANA_APP, Duration::from_millis(400))
                .with_rate_limit_headers(RateLimitHeaders::RetryAfterOnly),
        )
    }
}

#[async_trait]
impl<S: ApiConnectionsService> TrackerConnections for AsanaConnections<S> {
    #[tracing::instrument(
        name = "asana.inventory",
        skip_all,
        fields(workspaces, groups, tasks, warnings),
        err
    )]
    async fn inventory(
        &self,
        user: &MacroUserIdStr<'static>,
        progress: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> Result<Inventory, TrackerError> {
        let client = Client(self.0.open(user).await?);
        let mut inventory = Inventory::default();
        let mut losses = Losses::default();
        let workspaces: Vec<Workspace> = client
            .list(AsanaRead::Workspaces { offset: None }, &mut losses)
            .await?;
        for workspace in &workspaces {
            let span = tracing::info_span!(
                "asana.workspace",
                workspace_id = workspace.gid.as_str(),
                projects = tracing::field::Empty,
                tasks = tracing::field::Empty,
            );
            client
                .workspace(workspace, &mut inventory, &mut losses, progress)
                .instrument(span)
                .await?;
        }
        losses.warn(&mut inventory.warnings);
        let span = tracing::Span::current();
        span.record("workspaces", workspaces.len());
        span.record("groups", inventory.groups.len());
        span.record("tasks", inventory.issues.len());
        span.record("warnings", inventory.warnings.len());
        Ok(inventory)
    }
}

/// Counts of what Asana holds that the import leaves out. Warnings carry
/// kinds, counts and gids only: never names, emails or Asana's text.
#[derive(Default)]
struct Losses {
    custom_fields: usize,
    dependencies: usize,
    multi_homed: usize,
    /// Tasks whose response left out a requested field.
    degraded: usize,
    /// Tasks due at a time of day: Macro's Due property keeps the date.
    timed_deadlines: usize,
    /// Tasks whose deadline was not a date or a time.
    unreadable_deadlines: usize,
    /// Teams that came back without their name.
    unnamed_teams: usize,
    /// Tasks deleted, or made unreadable, between being listed and read,
    /// each once however many of its reads failed.
    vanished: HashSet<ObjectId>,
    comments_without_text: usize,
    /// Workspaces that refused to list their members.
    hidden_members: usize,
    /// Unreadable items by kind, with the gids that could be read.
    unreadable: BTreeMap<&'static str, (usize, Vec<ObjectId>)>,
}

/// The title of a team Asana sent without its name.
const UNNAMED_TEAM: &str = "Untitled Asana team";

/// Most gids named in one unreadable-items warning.
const NAMED_GIDS: usize = 5;

impl Losses {
    fn warn(&self, warnings: &mut Vec<String>) {
        let tasks = |count: usize, one: &str, many: &str| {
            if count == 1 {
                format!("1 Asana task {one}")
            } else {
                format!("{count} Asana tasks {many}")
            }
        };
        for (noun, (count, gids)) in &self.unreadable {
            let plural = if *count == 1 { "" } else { "s" };
            let named = if gids.is_empty() {
                String::new()
            } else {
                let gids: Vec<&str> = gids.iter().map(ObjectId::as_str).collect();
                format!(" ({})", gids.join(", "))
            };
            warnings.push(format!(
                "Skipped {count} unreadable Asana {noun}{plural}{named}."
            ));
        }
        if self.hidden_members > 0 {
            warnings.push(
                "Asana refused to list a workspace's members (a guest account, or a connection without permission to read users), so tasks assigned there are imported unassigned."
                    .into(),
            );
        }
        if self.custom_fields > 0 {
            warnings.push(tasks(
                self.custom_fields,
                "has custom field values, which were not imported.",
                "have custom field values, which were not imported.",
            ));
        }
        if self.dependencies > 0 {
            warnings.push(tasks(
                self.dependencies,
                "has dependencies, which were not imported.",
                "have dependencies, which were not imported.",
            ));
        }
        if self.multi_homed > 0 {
            warnings.push(tasks(
                self.multi_homed,
                "is in more than one project; it was imported once, under one of them.",
                "are in more than one project; each was imported once, under one of them.",
            ));
        }
        if self.degraded > 0 {
            warnings.push(tasks(
                self.degraded,
                "came back without some of its fields; those were left empty.",
                "came back without some of their fields; those were left empty.",
            ));
        }
        match self.unnamed_teams {
            0 => {}
            1 => warnings.push(format!(
                "1 Asana team came back without its name; its projects are under \"{UNNAMED_TEAM}\"."
            )),
            count => warnings.push(format!(
                "{count} Asana teams came back without their names; their projects are under \"{UNNAMED_TEAM}\"."
            )),
        }
        if self.unreadable_deadlines > 0 {
            warnings.push(tasks(
                self.unreadable_deadlines,
                "had a deadline Macro could not read; it was left off.",
                "had deadlines Macro could not read; they were left off.",
            ));
        }
        if self.timed_deadlines > 0 {
            warnings.push(tasks(
                self.timed_deadlines,
                "is due at a time of day; its Due date keeps the date, and its details keep the time.",
                "are due at a time of day; their Due dates keep the date, and their details keep the time.",
            ));
        }
        if !self.vanished.is_empty() {
            warnings.push(tasks(
                self.vanished.len(),
                "could not be read again after it was listed, so its comments or subtasks were not all imported.",
                "could not be read again after they were listed, so their comments or subtasks were not all imported.",
            ));
        }
        if self.comments_without_text > 0 {
            let count = self.comments_without_text;
            warnings.push(if count == 1 {
                "1 Asana comment had no text and was left out.".to_string()
            } else {
                format!("{count} Asana comments had no text and were left out.")
            });
        }
        warnings
            .push("Asana attachments, and tasks that are in no project, are not imported.".into());
    }
}

/// A task as it was listed, with the edges the listings proved: the projects
/// it was listed under and the parent whose subtasks included it.
struct Listed {
    task: Task,
    projects: Vec<ObjectId>,
    parent: Option<ObjectId>,
    /// Whether any copy of the task said it may have subtasks (a positive
    /// or missing count): only when every copy says none is the read
    /// skipped.
    may_have_subtasks: bool,
    /// Whether its subtasks were already queued for reading.
    queued: bool,
}

/// Whether `task` may have subtasks: its count is positive or missing.
fn may_have_subtasks(task: &Task) -> bool {
    !matches!(task.num_subtasks, Field::Present(0))
}

/// Tasks in the order they were found, deduplicated by gid.
#[derive(Default)]
struct Found {
    tasks: Vec<Listed>,
    index: HashMap<ObjectId, usize>,
}

impl Found {
    /// Record `task` as listed under `project` or as a subtask of `parent`;
    /// `true` when it was new.
    fn add(&mut self, task: Task, project: Option<&ObjectId>, parent: Option<&ObjectId>) -> bool {
        if let Some(&at) = self.index.get(&task.gid) {
            let listed = &mut self.tasks[at];
            if let Some(project) = project
                && !listed.projects.contains(project)
            {
                listed.projects.push(project.clone());
            }
            if listed.parent.is_none() {
                listed.parent = parent.cloned();
            }
            listed.may_have_subtasks |= may_have_subtasks(&task);
            // Every copy's memberships count, so the task's home does not
            // depend on which copy came first.
            if let Field::Present(more) = task.memberships {
                match &mut listed.task.memberships {
                    Field::Present(memberships) => {
                        for membership in more {
                            let project = membership.project.as_ref().map(|project| &project.gid);
                            if !memberships.iter().any(|known| {
                                known.project.as_ref().map(|project| &project.gid) == project
                            }) {
                                memberships.push(membership);
                            }
                        }
                    }
                    missing => *missing = Field::Present(more),
                }
            }
            return false;
        }
        self.index.insert(task.gid.clone(), self.tasks.len());
        self.tasks.push(Listed {
            may_have_subtasks: may_have_subtasks(&task),
            queued: false,
            task,
            projects: project.into_iter().cloned().collect(),
            parent: parent.cloned(),
        });
        true
    }

    /// Queue `gid`'s subtasks for reading once, if any copy says it may
    /// have some.
    fn queue(&mut self, gid: &ObjectId) -> bool {
        let Some(&at) = self.index.get(gid) else {
            return false;
        };
        let listed = &mut self.tasks[at];
        if listed.may_have_subtasks && !listed.queued {
            listed.queued = true;
            true
        } else {
            false
        }
    }
}

struct Client<S>(Session<S>);

impl<S: ApiConnectionsService> Client<S> {
    /// Every item of a listing, following `next_page.offset` to the end. A
    /// missing page marker, an empty offset or one seen before is an error
    /// rather than a silent truncation or a loop; an unreadable item is
    /// skipped and counted.
    async fn list<T: DeserializeOwned>(
        &self,
        mut read: AsanaRead,
        losses: &mut Losses,
    ) -> Result<Vec<T>, TrackerError> {
        let noun = read.noun();
        // The workspaces and projects carry everything else: a listing of
        // them where nothing could be read fails the import, rather than
        // planning an empty workspace.
        let required = matches!(
            read,
            AsanaRead::Workspaces { .. } | AsanaRead::Projects { .. }
        );
        let mut items = Vec::new();
        let mut unreadable = 0_usize;
        let mut offsets = HashSet::new();
        loop {
            let value = match self.0.read(Method::GET, &read.url(), None).await {
                // A task deleted after it was listed is that task's loss,
                // not the workspace's; what was read of it is kept.
                Err(TrackerError::Upstream { status: 404, .. }) if read.under_task() => {
                    if let Some(task) = read.task() {
                        losses.vanished.insert(task.clone());
                    }
                    return Ok(items);
                }
                value => value?,
            };
            let page: Page = serde_json::from_value(value)
                .map_err(|_| TrackerError::Decode(read.failure(ListingFailure::Malformed)))?;
            for raw in page.data {
                let gid = raw
                    .get("gid")
                    .and_then(Value::as_str)
                    .and_then(|gid| ObjectId::parse(gid).ok());
                match serde_json::from_value(raw) {
                    Ok(item) => items.push(item),
                    Err(_) => {
                        unreadable += 1;
                        let (count, gids) = losses.unreadable.entry(noun).or_default();
                        *count += 1;
                        if let Some(gid) = gid
                            && gids.len() < NAMED_GIDS
                        {
                            gids.push(gid);
                        }
                    }
                }
            }
            let Some(next) = page.next_page else {
                if required && items.is_empty() && unreadable > 0 {
                    return Err(TrackerError::Decode(
                        read.failure(ListingFailure::Unreadable),
                    ));
                }
                return Ok(items);
            };
            if next.offset.is_empty() {
                return Err(TrackerError::Decode(
                    read.failure(ListingFailure::EmptyOffset),
                ));
            }
            if !offsets.insert(next.offset.clone()) {
                return Err(TrackerError::Decode(
                    read.failure(ListingFailure::RepeatedOffset),
                ));
            }
            read = read.at(next.offset);
        }
    }

    async fn workspace(
        &self,
        workspace: &Workspace,
        inventory: &mut Inventory,
        losses: &mut Losses,
        progress: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> Result<(), TrackerError> {
        // A guest, or a grant without users:read, may not list members
        // (403); assignee emails come only from this list, so such a
        // workspace imports its tasks unassigned. A 401 is lost access and
        // fails the import.
        let members = self
            .list::<WireUser>(
                AsanaRead::Users {
                    workspace: workspace.gid.clone(),
                    offset: None,
                },
                losses,
            )
            .await;
        let members = match members {
            Ok(members) => members,
            Err(TrackerError::Forbidden { status: 403, .. }) => {
                losses.hidden_members += 1;
                Vec::new()
            }
            Err(error) => return Err(error),
        };
        let emails: HashMap<ObjectId, String> = members
            .iter()
            .filter_map(|member| Some((member.gid.clone(), member.email.clone()?)))
            .collect();
        inventory
            .users
            .extend(members.into_iter().map(|member| User {
                id: member.gid,
                name: member.name,
                email: member.email,
            }));

        let projects: Vec<Project> = self
            .list(
                AsanaRead::Projects {
                    workspace: workspace.gid.clone(),
                    offset: None,
                },
                losses,
            )
            .await?;
        tracing::Span::current().record("projects", projects.len());
        let readable: HashSet<ObjectId> = projects.iter().map(|p| p.gid.clone()).collect();
        let mut parents = HashSet::new();
        let mut found = Found::default();
        for project in projects {
            // A project shared with a team sits under that team; one without
            // a team sits under its workspace.
            let parent = match project.team {
                Some(team) => {
                    if parents.insert(team.gid.clone()) {
                        let title = match team.name {
                            Field::Present(name) => name,
                            Field::Missing => {
                                losses.unnamed_teams += 1;
                                UNNAMED_TEAM.into()
                            }
                        };
                        inventory.groups.push(Group {
                            id: team.gid.clone(),
                            title,
                            kind: GroupKind::Team,
                            parent: None,
                            url: None,
                            description: None,
                        });
                    }
                    team.gid
                }
                None => {
                    if parents.insert(workspace.gid.clone()) {
                        inventory.groups.push(Group {
                            id: workspace.gid.clone(),
                            title: workspace.name.clone(),
                            kind: GroupKind::Team,
                            parent: None,
                            url: None,
                            description: None,
                        });
                    }
                    workspace.gid.clone()
                }
            };
            inventory.groups.push(Group {
                id: project.gid.clone(),
                title: project.name,
                kind: GroupKind::Project,
                parent: Some(parent),
                url: project.permalink_url,
                description: project
                    .notes
                    .filter(|notes| !notes.is_empty())
                    .map(|notes| plain_text_markdown(&notes)),
            });
            let listed: Vec<Task> = self
                .list(
                    AsanaRead::Tasks {
                        project: project.gid.clone(),
                        offset: None,
                    },
                    losses,
                )
                .await?;
            // A task in several projects is listed under each of them.
            for task in listed {
                found.add(task, Some(&project.gid), None);
            }
            progress(
                inventory.issues.len() + found.tasks.len(),
                inventory.groups.len(),
            );
        }

        // Subtasks, breadth first, so a parent's home is known before its
        // subtasks are placed. A task whose subtask count is missing is
        // read anyway: the subtask listing is the authority.
        let mut pending: VecDeque<ObjectId> = VecDeque::new();
        let gids: Vec<ObjectId> = found
            .tasks
            .iter()
            .map(|listed| listed.task.gid.clone())
            .collect();
        for gid in gids {
            if found.queue(&gid) {
                pending.push_back(gid);
            }
        }
        while let Some(parent) = pending.pop_front() {
            let subtasks: Vec<Task> = self
                .list(
                    AsanaRead::Subtasks {
                        task: parent.clone(),
                        offset: None,
                    },
                    losses,
                )
                .await?;
            for subtask in subtasks {
                let gid = subtask.gid.clone();
                found.add(subtask, None, Some(&parent));
                if found.queue(&gid) {
                    pending.push_back(gid);
                }
            }
            progress(
                inventory.issues.len() + found.tasks.len(),
                inventory.groups.len(),
            );
        }
        tracing::Span::current().record("tasks", found.tasks.len());

        // Reading comments finds no new tasks: the count stays at what was
        // found, so it never goes backward while comments are read.
        let found_count = inventory.issues.len() + found.tasks.len();
        let mut homes: HashMap<ObjectId, ObjectId> = HashMap::new();
        for listed in found.tasks {
            let comments = self.comments(&listed.task.gid, losses).await?;
            let issue = issue(listed, comments, &readable, &emails, &mut homes, losses);
            inventory.issues.push(issue);
            progress(found_count, inventory.groups.len());
        }
        Ok(())
    }

    async fn comments(
        &self,
        task: &ObjectId,
        losses: &mut Losses,
    ) -> Result<Vec<Comment>, TrackerError> {
        let stories: Vec<Story> = self
            .list(
                AsanaRead::Stories {
                    task: task.clone(),
                    offset: None,
                },
                losses,
            )
            .await?;
        let mut comments = Vec::new();
        for story in stories {
            if story.resource_subtype != StorySubtype::CommentAdded {
                continue;
            }
            let Some(body) = story.text.filter(|text| !text.is_empty()) else {
                losses.comments_without_text += 1;
                continue;
            };
            comments.push(Comment {
                id: story.gid,
                author: story
                    .created_by
                    .and_then(|author| author.name)
                    .unwrap_or_else(|| "Unknown author".into()),
                body: plain_text_markdown(&body),
                created_at: story.created_at,
            });
        }
        Ok(comments)
    }
}

/// Map one task. Its home is the readable project with the smallest gid
/// among those it was listed under or names as memberships, so a
/// multi-homed task lands in the same place on every run; a task in no
/// readable project (a subtask, usually) goes where its parent went.
fn issue(
    listed: Listed,
    comments: Vec<Comment>,
    readable: &HashSet<ObjectId>,
    emails: &HashMap<ObjectId, String>,
    homes: &mut HashMap<ObjectId, ObjectId>,
    losses: &mut Losses,
) -> Issue {
    let Listed {
        task,
        projects: listed_under,
        parent: listed_parent,
        ..
    } = listed;
    let mut degraded = task.degraded();

    // Every readable project the task is in, with its section where the
    // membership says.
    let mut homes_of: Vec<(ObjectId, Field<Option<Named>>)> = Vec::new();
    if let Field::Present(memberships) = task.memberships {
        for membership in memberships {
            let Some(project) = membership.project.map(|project| project.gid) else {
                continue;
            };
            if readable.contains(&project) && !homes_of.iter().any(|(gid, _)| *gid == project) {
                homes_of.push((project, membership.section));
            }
        }
    }
    for project in listed_under {
        if !homes_of.iter().any(|(gid, _)| *gid == project) {
            homes_of.push((project, Field::Missing));
        }
    }
    homes_of.sort_by(|(a, _), (b, _)| {
        (a.as_str().len(), a.as_str()).cmp(&(b.as_str().len(), b.as_str()))
    });
    if homes_of.len() > 1 {
        losses.multi_homed += 1;
    }
    if task
        .custom_fields
        .as_present()
        .is_some_and(|fields| fields.iter().any(|field| field.display_value.is_some()))
    {
        losses.custom_fields += 1;
    }
    if task
        .dependencies
        .as_present()
        .is_some_and(|dependencies| !dependencies.is_empty())
    {
        losses.dependencies += 1;
    }

    // The listing that found a subtask proves its parent.
    let parent = listed_parent.or(match task.parent {
        Field::Present(parent) => parent.map(|parent| parent.gid),
        Field::Missing => None,
    });
    let (group, section) = match homes_of.into_iter().next() {
        Some((project, section)) => {
            let section = match section {
                Field::Present(Some(Named {
                    name: Field::Present(name),
                    ..
                })) => Some(name),
                Field::Present(None) => None,
                Field::Present(Some(Named {
                    name: Field::Missing,
                    ..
                })) => {
                    degraded = true;
                    None
                }
                Field::Missing => {
                    degraded = true;
                    None
                }
            };
            (Some(project), section)
        }
        None => (
            parent
                .as_ref()
                .and_then(|parent| homes.get(parent))
                .cloned(),
            None,
        ),
    };
    if degraded {
        losses.degraded += 1;
    }
    if let Some(group) = &group {
        homes.insert(task.gid.clone(), group.clone());
    }
    // Asana sets `due_on` (its local date) or `due_at` (a UTC time). A
    // time keeps its timestamp for the task's details, and the date
    // property takes the UTC date when `due_on` is absent. A value that is
    // neither is left off and counted, never passed on.
    let due_on = task.due_on.or_default();
    let valid_on = due_on
        .as_deref()
        .is_some_and(|on| chrono::NaiveDate::parse_from_str(on, "%Y-%m-%d").is_ok());
    let due_at = task.due_at.or_default();
    let instant = due_at
        .as_deref()
        .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
        .map(|at| at.to_utc());
    if (due_on.is_some() && !valid_on) || (due_at.is_some() && instant.is_none()) {
        losses.unreadable_deadlines += 1;
    }
    if instant.is_some() {
        losses.timed_deadlines += 1;
    }
    let due_date = due_on
        .filter(|_| valid_on)
        .or_else(|| instant.map(|at| at.date_naive().to_string()));
    let status = section.unwrap_or_else(|| {
        if task.completed {
            "Completed".into()
        } else {
            "Incomplete".into()
        }
    });
    Issue {
        identifier: task.gid.as_str().to_string(),
        url: task
            .permalink_url
            .unwrap_or_else(|| format!("https://app.asana.com/0/0/{}", task.gid.as_str())),
        title: task.name,
        description: plain_text_markdown(&task.notes.or_default().unwrap_or_default()),
        status,
        status_category: if task.completed {
            "completed".into()
        } else {
            "incomplete".into()
        },
        issue_type: match task.resource_subtype.as_deref() {
            Some("milestone") => Some("Milestone".into()),
            Some("approval") => Some("Approval".into()),
            _ => None,
        },
        priority: None,
        assignee_email: task
            .assignee
            .or_default()
            .and_then(|assignee| emails.get(&assignee.gid).cloned()),
        due_date,
        due_at: instant,
        labels: task
            .tags
            .or_default()
            .into_iter()
            .map(|tag| tag.name)
            .collect(),
        estimate: None,
        parent,
        group,
        team: None,
        cycle: None,
        comments,
        // Asana's created and modified times are not read yet.
        dates: None,
        id: task.gid,
    }
}

/// Asana's `notes` and story `text` are plain text, while task and project
/// bodies are Markdown: escape what Markdown would read as syntax so the
/// text renders as written. Inline syntax is escaped everywhere; list,
/// heading-underline and ordered-list markers only where a line starts.
pub(crate) fn plain_text_markdown(text: &str) -> String {
    const INLINE: &[char] = &[
        '\\', '`', '*', '_', '[', ']', '<', '>', '#', '|', '~', '&', '!',
    ];
    let mut out = String::with_capacity(text.len());
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let indent = line.len() - line.trim_start().len();
        out.push_str(&line[..indent]);
        let rest = &line[indent..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        for (at, char) in rest.char_indices() {
            let line_start = at == 0 && matches!(char, '-' | '+' | '=');
            let ordered = digits > 0 && at == digits && matches!(char, '.' | ')');
            if INLINE.contains(&char) || line_start || ordered {
                out.push('\\');
            }
            out.push(char);
        }
    }
    out
}
