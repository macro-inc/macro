//! Asana REST reads through the user's connected Asana API
//! (https://developers.asana.com/reference/rest-api-reference).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use connectors::ApiConnectionsService;
use http::Method;
use import_tracker::domain::model::{
    Comment, Group, GroupKind, Inventory, Issue, ObjectId, TrackerConnections, TrackerError, User,
};
use import_tracker::outbound::connection::{Connections, Session};
use macro_user_id::user_id::MacroUserIdStr;
use serde::de::DeserializeOwned;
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
const TASK_FIELDS: &str = "name,notes,completed,due_on,assignee,parent,memberships.project,memberships.section.name,tags.name,custom_fields.display_value,dependencies,num_subtasks,permalink_url,resource_subtype";
/// Longest warning kept for an unreadable item.
const WARNING_CHARS: usize = 500;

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
                "type,text,created_at,created_by.name",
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
}

/// Asana's catalog app.
const ASANA_APP: &str = "asana";

/// Asana inventories through users' Asana connections that provide Asana's API.
pub struct AsanaConnections<S>(Connections<S>);

impl<S: ApiConnectionsService> AsanaConnections<S> {
    /// Space calls on each account to stay under the free plan's 150
    /// requests a minute (https://developers.asana.com/docs/rate-limits).
    pub fn new(service: Arc<S>) -> Self {
        Self(Connections::new(
            service,
            ASANA_APP,
            Duration::from_millis(400),
        ))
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
            .list(
                AsanaRead::Workspaces { offset: None },
                &mut inventory.warnings,
            )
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

/// Counts of what Asana holds that the import leaves out.
#[derive(Default)]
struct Losses {
    custom_fields: usize,
    dependencies: usize,
    multi_homed: usize,
}

impl Losses {
    fn warn(&self, warnings: &mut Vec<String>) {
        let tasks = |count: usize| {
            if count == 1 {
                "1 Asana task has".to_string()
            } else {
                format!("{count} Asana tasks have")
            }
        };
        if self.custom_fields > 0 {
            warnings.push(format!(
                "{} custom field values, which were not imported.",
                tasks(self.custom_fields)
            ));
        }
        if self.dependencies > 0 {
            warnings.push(format!(
                "{} dependencies, which were not imported.",
                tasks(self.dependencies)
            ));
        }
        match self.multi_homed {
            0 => {}
            1 => warnings.push(
                "1 Asana task is in more than one project; it was imported once, under one of them."
                    .into(),
            ),
            count => warnings.push(format!(
                "{count} Asana tasks are in more than one project; each was imported once, under one of them."
            )),
        }
        warnings
            .push("Asana attachments, and tasks that are in no project, are not imported.".into());
    }
}

struct Client<S>(Session<S>);

impl<S: ApiConnectionsService> Client<S> {
    /// Every item of a listing, following `next_page.offset` to the end. An
    /// offset seen before is an error rather than a loop or a silent
    /// truncation; an unreadable item is skipped with a warning.
    async fn list<T: DeserializeOwned>(
        &self,
        mut read: AsanaRead,
        warnings: &mut Vec<String>,
    ) -> Result<Vec<T>, TrackerError> {
        let noun = read.noun();
        let mut items = Vec::new();
        let mut offsets = HashSet::new();
        loop {
            let page: Page =
                serde_json::from_value(self.0.read(Method::GET, &read.url(), None).await?)
                    .map_err(|error| TrackerError::Decode(error.to_string()))?;
            for raw in page.data {
                match serde_json::from_value(raw) {
                    Ok(item) => items.push(item),
                    Err(error) => warnings.push(
                        format!("Skipped an unreadable Asana {noun}: {error}")
                            .chars()
                            .take(WARNING_CHARS)
                            .collect(),
                    ),
                }
            }
            let Some(next) = page.next_page else {
                return Ok(items);
            };
            if !offsets.insert(next.offset.clone()) {
                return Err(TrackerError::Decode(format!(
                    "Asana {noun} pagination offset repeated"
                )));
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
        // Guests may not list members; assignee emails come only from this
        // list, so such a workspace imports its tasks unassigned.
        let members = self
            .list::<WireUser>(
                AsanaRead::Users {
                    workspace: workspace.gid.clone(),
                    offset: None,
                },
                &mut inventory.warnings,
            )
            .await;
        let members = match members {
            Ok(members) => members,
            Err(TrackerError::Forbidden { .. }) => {
                inventory.warnings.push(
                    "An Asana workspace does not allow listing its members; tasks assigned there are imported unassigned."
                        .into(),
                );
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
                &mut inventory.warnings,
            )
            .await?;
        tracing::Span::current().record("projects", projects.len());
        let readable: HashSet<ObjectId> = projects.iter().map(|p| p.gid.clone()).collect();
        let mut parents = HashSet::new();
        let mut tasks: Vec<Task> = Vec::new();
        let mut seen = HashSet::new();
        for project in projects {
            // A project's team is its group; a project without one (in a
            // workspace that is not an organization) sits under the workspace.
            let parent = match project.team {
                Some(team) => {
                    if parents.insert(team.gid.clone()) {
                        inventory.groups.push(Group {
                            id: team.gid.clone(),
                            title: team.name,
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
                            title: "Workspace".into(),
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
                description: project.notes.filter(|notes| !notes.is_empty()),
            });
            let listed: Vec<Task> = self
                .list(
                    AsanaRead::Tasks {
                        project: project.gid,
                        offset: None,
                    },
                    &mut inventory.warnings,
                )
                .await?;
            // A task in several projects is listed under each of them.
            tasks.extend(
                listed
                    .into_iter()
                    .filter(|task| seen.insert(task.gid.clone())),
            );
            progress(inventory.issues.len() + tasks.len(), inventory.groups.len());
        }

        // Subtasks, breadth first, so a parent's home is known before its
        // subtasks are placed.
        let mut pending: VecDeque<ObjectId> = tasks
            .iter()
            .filter(|task| task.num_subtasks > 0)
            .map(|task| task.gid.clone())
            .collect();
        while let Some(parent) = pending.pop_front() {
            let subtasks: Vec<Task> = self
                .list(
                    AsanaRead::Subtasks {
                        task: parent,
                        offset: None,
                    },
                    &mut inventory.warnings,
                )
                .await?;
            for subtask in subtasks {
                if !seen.insert(subtask.gid.clone()) {
                    continue;
                }
                if subtask.num_subtasks > 0 {
                    pending.push_back(subtask.gid.clone());
                }
                tasks.push(subtask);
            }
        }
        tracing::Span::current().record("tasks", tasks.len());

        let mut homes: HashMap<ObjectId, ObjectId> = HashMap::new();
        for task in tasks {
            let comments = self.comments(&task.gid, &mut inventory.warnings).await?;
            let issue = issue(task, comments, &readable, &emails, &mut homes, losses);
            inventory.issues.push(issue);
            progress(inventory.issues.len(), inventory.groups.len());
        }
        Ok(())
    }

    async fn comments(
        &self,
        task: &ObjectId,
        warnings: &mut Vec<String>,
    ) -> Result<Vec<Comment>, TrackerError> {
        let stories: Vec<Story> = self
            .list(
                AsanaRead::Stories {
                    task: task.clone(),
                    offset: None,
                },
                warnings,
            )
            .await?;
        Ok(stories
            .into_iter()
            .filter(|story| story.kind.as_deref() == Some("comment"))
            .map(|story| Comment {
                id: story.gid,
                author: story
                    .created_by
                    .and_then(|author| author.name)
                    .unwrap_or_else(|| "Unknown author".into()),
                body: story.text.unwrap_or_default(),
                created_at: story.created_at,
            })
            .collect())
    }
}

/// Map one task. Its home is the readable project with the smallest gid, so
/// a multi-homed task lands in the same place on every run; a task in no
/// readable project (a subtask, usually) goes where its parent went.
fn issue(
    task: Task,
    comments: Vec<Comment>,
    readable: &HashSet<ObjectId>,
    emails: &HashMap<ObjectId, String>,
    homes: &mut HashMap<ObjectId, ObjectId>,
    losses: &mut Losses,
) -> Issue {
    let mut memberships: Vec<(ObjectId, Option<String>)> = task
        .memberships
        .into_iter()
        .filter_map(|membership| {
            let project = membership.project?.gid;
            readable
                .contains(&project)
                .then(|| (project, membership.section.map(|section| section.name)))
        })
        .collect();
    memberships.sort_by(|(a, _), (b, _)| {
        (a.as_str().len(), a.as_str()).cmp(&(b.as_str().len(), b.as_str()))
    });
    if memberships.len() > 1 {
        losses.multi_homed += 1;
    }
    if task
        .custom_fields
        .iter()
        .any(|field| field.display_value.is_some())
    {
        losses.custom_fields += 1;
    }
    if !task.dependencies.is_empty() {
        losses.dependencies += 1;
    }

    let parent = task.parent.map(|parent| parent.gid);
    let (group, section) = match memberships.into_iter().next() {
        Some((project, section)) => (Some(project), section),
        None => (
            parent
                .as_ref()
                .and_then(|parent| homes.get(parent))
                .cloned(),
            None,
        ),
    };
    if let Some(group) = &group {
        homes.insert(task.gid.clone(), group.clone());
    }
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
        description: task.notes.unwrap_or_default(),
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
            .and_then(|assignee| emails.get(&assignee.gid).cloned()),
        due_date: task.due_on,
        labels: task.tags.into_iter().map(|tag| tag.name).collect(),
        estimate: None,
        parent,
        group,
        team: None,
        cycle: None,
        comments,
        id: task.gid,
    }
}
