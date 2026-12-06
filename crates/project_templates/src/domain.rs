//! Project-template content, authorization, and persistence ports.

use bot_id::BotIdStr;
use chrono::{DateTime, Utc};
use entity_templates::MAX_NAME_CHARACTERS;
pub use entity_templates::configuration::PropertyDefault;
use entity_templates::dates::TemplateDates;
pub use entity_templates::policy::{Membership, TeamAccess};
use entity_templates::policy::{Ownership, valid_revision};
use models_properties::api::SetPropertyValue;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use system_properties::SystemPropertyKey;
use task_templates::domain::TaskTemplateConfiguration;
use utoipa::ToSchema;
use uuid::Uuid;

#[cfg(test)]
pub(crate) mod test;

const MAX_PROPERTIES: usize = 64;
const MAX_DESCRIPTION_BYTES: usize = 16_384;
const MAX_CONFIGURATION_BYTES: usize = 262_144;
const MAX_STARTER_TASKS: usize = 100;

/// Project fields and ordered starter task blueprints.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectTemplateConfiguration {
    /// Default project name, separate from the template name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Default project sharing, independent of template ownership.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_with_team: Option<bool>,
    /// Tagged fixed or relative project dates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dates: Option<TemplateDates>,
    /// Visible definition IDs, including fields without a default value.
    pub property_ids: Vec<Uuid>,
    /// Defaults for selected fields only.
    #[serde(default)]
    pub defaults: Vec<PropertyDefault>,
    /// Markdown inserted only when the current description is blank.
    pub description_markdown: String,
    /// Ordered tasks created when the template is applied.
    #[serde(default)]
    pub starter_tasks: Vec<StarterTask>,
}

/// Task assignee resolved against the project lead at creation.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StarterAssignee {
    /// Leave the new task unassigned.
    Unassigned,
    /// Use the lead selected for the new project.
    Lead,
    /// Assign a particular person.
    Person {
        /// Fixed assignee's user ID.
        user_id: String,
    },
}

/// One ordered snapshot with an optional task-template reference.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StarterTask {
    /// Referenced task template, resolved during creation; inline fields are the fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_template_id: Option<Uuid>,
    /// Task fields and description used when the reference is unavailable.
    pub configuration: TaskTemplateConfiguration,
    /// Assignee choice for the newly created task.
    pub assignee: StarterAssignee,
    /// The task's own agent (`bot|<uuid>`), set before it joins the project
    /// so it is kept over the project's agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>)]
    pub agent: Option<BotIdStr<'static>>,
}

impl ProjectTemplateConfiguration {
    /// Bring a template saved before the Agent field up to date when it is
    /// read, so loading, editing and applying it don't fail: in-app agents
    /// once sat in Assignees, which now refuses them. The project's Assignees
    /// default hands its agents to an Agent default
    /// ([`entity_templates::configuration::move_agents_out_of_assignees`]),
    /// and a starter assigned to an agent takes it as its own `agent` (unless
    /// it has one, or it is the project's agent, which the task gets by
    /// joining the project) and is left unassigned. `validate` still refuses
    /// agents as assignees in new writes.
    pub fn move_agents_out_of_assignees(&mut self) {
        entity_templates::configuration::move_agents_out_of_assignees(
            &mut self.property_ids,
            &mut self.defaults,
        );
        let project_agent = self
            .defaults
            .iter()
            .find(|default| default.property_id == SystemPropertyKey::AGENT_UUID)
            .and_then(|default| agent_id(&default.value));
        for starter in &mut self.starter_tasks {
            starter.configuration.move_agents_out_of_assignees();
            agent_out_of_assignee(
                &mut starter.assignee,
                &mut starter.agent,
                project_agent.as_deref(),
            );
        }
    }

    pub(crate) fn validate(&mut self) -> Result<(), Error> {
        // Agents work from a starter's `agent`, which starts them; Assignees
        // refuse them everywhere.
        if self.starter_tasks.iter().any(|task| {
            matches!(&task.assignee, StarterAssignee::Person { user_id }
                if BotIdStr::parse_from_str(user_id).is_ok())
        }) {
            return Err(Error::AgentAsAssignee);
        }
        if self.property_ids.len() > MAX_PROPERTIES
            || self.defaults.len() > MAX_PROPERTIES
            || self.description_markdown.len() > MAX_DESCRIPTION_BYTES
            || self.dates.as_ref().is_some_and(|dates| !dates.is_valid())
            || self.starter_tasks.len() > MAX_STARTER_TASKS
            || self.starter_tasks.iter_mut().any(|task| {
                task.configuration.validate().is_err()
                    || task.configuration.title.as_ref().is_none_or(|title| title.trim().is_empty())
                    || matches!(&task.assignee, StarterAssignee::Person { user_id } if user_id.trim().is_empty())
            })
        {
            return Err(Error::Invalid);
        }
        let mut ids = HashSet::new();
        self.property_ids.retain(|id| ids.insert(*id));
        let mut defaults = HashSet::new();
        if self
            .defaults
            .iter()
            .any(|item| !ids.contains(&item.property_id) || !defaults.insert(item.property_id))
            || serde_json::to_vec(self).map_err(|_| Error::Invalid)?.len() > MAX_CONFIGURATION_BYTES
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

/// A legacy starter assigned to an in-app agent takes it as its own `agent`
/// (unless it has one, or it is `project_agent`, which the task gets by
/// joining the project) and is left unassigned.
pub(crate) fn agent_out_of_assignee(
    assignee: &mut StarterAssignee,
    agent: &mut Option<BotIdStr<'static>>,
    project_agent: Option<&str>,
) {
    let StarterAssignee::Person { user_id } = assignee else {
        return;
    };
    let Ok(legacy) = BotIdStr::try_from(user_id.clone()) else {
        return;
    };
    if agent.is_none() && project_agent != Some(user_id.as_str()) {
        *agent = Some(legacy);
    }
    *assignee = StarterAssignee::Unassigned;
}

/// The agent an Agent value names.
pub(crate) fn agent_id(value: &SetPropertyValue) -> Option<String> {
    match value {
        SetPropertyValue::EntityReference { reference } => Some(reference.entity_id.clone()),
        _ => None,
    }
}

/// A personal or team-owned template with viewer-specific management capability.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTemplate {
    /// Stable template ID.
    pub id: Uuid,
    /// Personal owner; absent for team-owned templates.
    pub user_id: Option<String>,
    /// Owning team; absent for personal templates.
    pub team_id: Option<Uuid>,
    /// Original creator; cleared when that account is deleted.
    pub creator_id: Option<String>,
    /// User-supplied template name.
    pub name: String,
    /// Reusable project fields and starter task blueprints.
    pub configuration: ProjectTemplateConfiguration,
    /// Positive revision used for conditional updates and deletes.
    pub revision: i64,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Last content update time.
    pub updated_at: DateTime<Utc>,
    /// Whether the current viewer can update or delete the template.
    pub can_manage: bool,
}

/// Create a personal template or one owned by a current team.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateProjectTemplateRequest {
    /// Client-generated creation identity; reuse the same ID and input when retrying.
    pub id: Option<Uuid>,
    /// Owning team; omission creates a personal template.
    pub team_id: Option<Uuid>,
    /// Template name.
    pub name: String,
    /// Reusable task fields and description.
    pub configuration: ProjectTemplateConfiguration,
}

/// Replace content without changing ownership.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateProjectTemplateRequest {
    /// Revision observed when editing began.
    pub revision: i64,
    /// Replacement name.
    pub name: String,
    /// Replacement task fields and description.
    pub configuration: ProjectTemplateConfiguration,
}

/// Template storage; authorization belongs to the domain service.
pub trait Repository: Send + Sync {
    /// Persistence failure.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Read at most 100 records after a cursor in stable creation order.
    fn list(
        &self,
        user: &str,
        team: Option<Uuid>,
        after: Option<Uuid>,
    ) -> impl Future<Output = Result<Vec<ProjectTemplate>, Self::Err>> + Send;
    /// Load one record for the service's access check.
    fn get(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<ProjectTemplate>, Self::Err>> + Send;
    /// Insert a new record without replacing an existing ID.
    fn create(
        &self,
        template: &ProjectTemplate,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
    /// Replace content only while the expected revision still matches.
    fn update(
        &self,
        template: &ProjectTemplate,
        expected: i64,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
    /// Delete only while the expected revision still matches.
    fn delete(
        &self,
        template: &ProjectTemplate,
        expected: i64,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Caller-meaningful task-template failures.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Missing record or one the actor cannot manage.
    #[error("project template not found")]
    NotFound,
    /// Team creation or listing requires current membership.
    #[error("not a current team member")]
    Forbidden,
    /// Another write replaced the revision submitted by the actor.
    #[error("project template revision conflict")]
    Conflict,
    /// Invalid or oversized configuration.
    #[error("invalid project template input")]
    Invalid,
    /// A starter task names an in-app agent as its assignee.
    #[error(
        "a starter task's assignee can't be an agent: set the agent in the starter task's `agent` field instead"
    )]
    AgentAsAssignee,
    /// Storage or membership failure, retained without exposing content to clients.
    #[error("project template operation failed")]
    Internal(rootcause::Report),
}

/// Personal ownership and current-team management policy.
pub struct Service<R, M> {
    repository: R,
    membership: M,
}

fn ownership(template: &ProjectTemplate) -> Ownership<'_> {
    Ownership {
        user_id: template.user_id.as_deref(),
        team_id: template.team_id,
        creator_id: template.creator_id.as_deref(),
    }
}

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> Error {
    Error::Internal(rootcause::Report::new(error).into_dynamic())
}

impl<R: Repository, M: Membership> Service<R, M> {
    /// Compose persistence and authoritative membership evidence.
    pub fn new(repository: R, membership: M) -> Self {
        Self {
            repository,
            membership,
        }
    }

    async fn access(&self, user: &str, team: Uuid) -> Result<Option<TeamAccess>, Error> {
        self.membership.access(user, team).await.map_err(internal)
    }

    fn validate(name: &str, configuration: &mut ProjectTemplateConfiguration) -> Result<(), Error> {
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARACTERS {
            return Err(Error::Invalid);
        }
        configuration.validate()
    }

    /// List personal templates and templates for one currently joined team.
    #[tracing::instrument(skip_all, err)]
    pub async fn list(
        &self,
        user: &str,
        team: Option<Uuid>,
        after: Option<Uuid>,
    ) -> Result<Vec<ProjectTemplate>, Error> {
        if let Some(team) = team
            && self.access(user, team).await?.is_none()
        {
            return Err(Error::Forbidden);
        }
        let mut templates = self
            .repository
            .list(user, team, after)
            .await
            .map_err(internal)?;
        let role = if let Some(team) = team {
            self.access(user, team).await?
        } else {
            None
        };
        templates.retain(|item| {
            (item.team_id.is_none() || item.team_id == team)
                && ownership(item).visible_to(user, role)
        });
        for item in &mut templates {
            item.can_manage = ownership(item).can_manage(user, role);
            item.configuration.move_agents_out_of_assignees();
        }
        Ok(templates)
    }

    /// Create a personal template or a team-owned template while currently joined.
    #[tracing::instrument(skip_all, err)]
    pub async fn create(
        &self,
        user: &str,
        mut input: CreateProjectTemplateRequest,
    ) -> Result<ProjectTemplate, Error> {
        input.name = input.name.trim().to_owned();
        Self::validate(&input.name, &mut input.configuration)?;
        if let Some(team) = input.team_id
            && self.access(user, team).await?.is_none()
        {
            return Err(Error::Forbidden);
        }
        let now = Utc::now();
        let template = ProjectTemplate {
            id: input.id.unwrap_or_else(macro_uuid::generate_uuid_v7),
            user_id: input.team_id.is_none().then(|| user.to_owned()),
            team_id: input.team_id,
            creator_id: Some(user.to_owned()),
            name: input.name,
            configuration: input.configuration,
            revision: 1,
            created_at: now,
            updated_at: now,
            can_manage: true,
        };
        if !self.repository.create(&template).await.map_err(internal)? {
            let existing = self
                .repository
                .get(template.id)
                .await
                .map_err(internal)?
                .ok_or(Error::Conflict)?;
            if !ownership(&existing).matches_creation(user, template.team_id)
                || existing.name != template.name
                || serde_json::to_value(&existing.configuration).map_err(internal)?
                    != serde_json::to_value(&template.configuration).map_err(internal)?
            {
                return Err(Error::Conflict);
            }
        }
        self.managed(user, template.id).await
    }

    /// Read a personal template or a template owned by a currently joined team.
    #[tracing::instrument(skip_all, fields(template_id = %id), err)]
    pub async fn get(&self, user: &str, id: Uuid) -> Result<ProjectTemplate, Error> {
        let mut template = self
            .repository
            .get(id)
            .await
            .map_err(internal)?
            .ok_or(Error::NotFound)?;
        let role = if let Some(team) = template.team_id {
            let role = self.access(user, team).await?;
            if role.is_none() {
                return Err(Error::NotFound);
            }
            role
        } else {
            if template.user_id.as_deref() != Some(user) {
                return Err(Error::NotFound);
            }
            None
        };
        template.can_manage = ownership(&template).can_manage(user, role);
        template.configuration.move_agents_out_of_assignees();
        Ok(template)
    }

    async fn managed(&self, user: &str, id: Uuid) -> Result<ProjectTemplate, Error> {
        let template = self.get(user, id).await?;
        if !template.can_manage {
            return Err(Error::NotFound);
        }
        Ok(template)
    }

    /// Replace a managed template at the revision observed by the caller.
    #[tracing::instrument(skip_all, fields(template_id = %id), err)]
    pub async fn update(
        &self,
        user: &str,
        id: Uuid,
        mut input: UpdateProjectTemplateRequest,
    ) -> Result<ProjectTemplate, Error> {
        if !valid_revision(input.revision, true) {
            return Err(Error::Invalid);
        }
        input.name = input.name.trim().to_owned();
        Self::validate(&input.name, &mut input.configuration)?;
        let mut template = self.managed(user, id).await?;
        if template.revision != input.revision {
            return Err(Error::Conflict);
        }
        template.name = input.name;
        template.configuration = input.configuration;
        if !self
            .repository
            .update(&template, input.revision)
            .await
            .map_err(internal)?
        {
            return Err(Error::Conflict);
        }
        self.managed(user, id).await
    }

    /// Delete a managed template without affecting tasks created from it.
    #[tracing::instrument(skip_all, fields(template_id = %id), err)]
    pub async fn delete(&self, user: &str, id: Uuid, revision: i64) -> Result<(), Error> {
        if !valid_revision(revision, false) {
            return Err(Error::Invalid);
        }
        let template = self.managed(user, id).await?;
        if template.revision != revision {
            return Err(Error::Conflict);
        }
        if !self
            .repository
            .delete(&template, revision)
            .await
            .map_err(internal)?
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}
