//! Pure orchestration of idempotent project-template application.

#[cfg(test)]
mod test;

use crate::domain::{
    ProjectTemplate, ProjectTemplateConfiguration, StarterAssignee, agent_id, agent_out_of_assignee,
};
use activity::Attribution;
use bot_id::BotIdStr;
use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use entity_templates::configuration::split_agents_from_assignees;
use entity_templates::dates::{TemplateDates, resolve_date};
use initiative::domain::models::CreateInitiativeRequest;
use models_properties::EntityType;
use models_properties::api::SetPropertyValue;
use models_properties::shared::{DateValue, EntityReference};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use system_properties::SystemPropertyKey;
use task_templates::domain::TaskTemplateConfiguration;
use utoipa::ToSchema;
use uuid::Uuid;

/// Immutable input for one project creation identity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApplyRequest {
    /// Idempotency identity, scoped to the requesting user.
    pub creation_id: Uuid,
    /// Template to apply.
    pub template_id: Uuid,
    /// Expected template revision.
    pub revision: i64,
    /// Explicit project fields; missing values inherit template defaults.
    pub project: CreateInitiativeRequest,
    /// IANA time zone used to calculate calendar dates.
    pub time_zone: String,
    /// Fields explicitly cleared in the draft; do not reapply their defaults.
    #[serde(default)]
    pub cleared_property_ids: Vec<Uuid>,
}

/// Persisted project entity input, including its minted identity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreparedProject {
    /// Stable UUIDv7 project ID.
    pub id: Uuid,
    /// Complete create input.
    pub input: CreateInitiativeRequest,
    /// Start calendar date.
    pub start: Option<NaiveDate>,
    /// Due calendar date.
    pub due: Option<NaiveDate>,
}

/// Persisted starter task plan, unchanged across retries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreparedTask {
    /// Stable UUIDv7 task ID.
    pub id: Uuid,
    /// Project receiving the task.
    pub project_id: Uuid,
    /// Resolved configuration, including defaults and description.
    pub configuration: TaskTemplateConfiguration,
    /// Assignee selection to resolve against the project lead during entity creation.
    pub assignee: StarterAssignee,
    /// The task's own agent, kept over the project's.
    #[serde(default)]
    pub agent: Option<BotIdStr<'static>>,
    /// Start calendar date.
    pub start: Option<NaiveDate>,
    /// Due calendar date.
    pub due: Option<NaiveDate>,
    /// Whether `start` and `due` are written at 00:00 UTC of their day (the
    /// applier had the whole-day dates rollout when the plan was admitted)
    /// rather than at local midnight in the request's zone.
    #[serde(default)]
    pub calendar_days: bool,
}

/// Immutable admission record plus durable completion markers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    /// Original caller identity.
    pub user: String,
    /// Exact original input.
    pub request: ApplyRequest,
    /// Prepared project.
    pub project: PreparedProject,
    /// Prepared tasks in template order.
    pub tasks: Vec<PreparedTask>,
    /// Project creation acknowledged by repository.
    pub project_created: bool,
    /// Tasks acknowledged by repository.
    pub completed_tasks: Vec<Uuid>,
    /// Agents left off at admission because the applier may not use them.
    #[serde(default)]
    pub skipped_agents: Vec<SkippedAgent>,
}

impl Snapshot {
    /// Bring a plan admitted before the Agent field up to date when it is
    /// resumed, as templates are when read
    /// ([`ProjectTemplateConfiguration::move_agents_out_of_assignees`]): the
    /// project's agent assignees move to its Agent value and a starter's agent
    /// assignee becomes its own agent, so the remaining entities can still be
    /// created.
    fn move_agents_out_of_assignees(&mut self) {
        let values = &mut self.project.input.property_values;
        if let Some(index) = values
            .iter()
            .position(|value| value.property_definition_id == SystemPropertyKey::ASSIGNEES_UUID)
            && let Some((people, agent)) = split_agents_from_assignees(&values[index].value)
        {
            match people {
                Some(people) => values[index].value = people,
                None => {
                    values.remove(index);
                }
            }
            if !values
                .iter()
                .any(|value| value.property_definition_id == SystemPropertyKey::AGENT_UUID)
            {
                values.push(initiative::domain::models::InitialPropertyValue {
                    property_definition_id: SystemPropertyKey::AGENT_UUID,
                    value: agent,
                });
            }
        }
        let project_agent = values
            .iter()
            .find(|value| value.property_definition_id == SystemPropertyKey::AGENT_UUID)
            .and_then(|value| agent_id(&value.value));
        for task in &mut self.tasks {
            agent_out_of_assignee(
                &mut task.assignee,
                &mut task.agent,
                project_agent.as_deref(),
            );
        }
    }
}

/// An agent the template names that the applier may not put to work (another
/// person's private agent, a team's they aren't in, a deleted one), left off
/// so the rest of the project is still created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkippedAgent {
    /// The agent left off, `bot|<uuid>`.
    pub agent: String,
    /// The starter task it was for; absent for the project's own agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<Uuid>,
}

/// Result state for one application attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApplyState {
    /// All entities have been created.
    Complete,
    /// At least one entity remains to be created; retry the same request.
    PartialFailure,
}

/// Progress returned even when the entity port fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResponse {
    /// Stable project ID.
    pub project_id: Uuid,
    /// Current state.
    pub state: ApplyState,
    /// Number of acknowledged starters.
    pub completed_tasks: usize,
    /// Number of prepared starters.
    pub total_tasks: usize,
    /// Whether the project exists; incomplete attempts retain this same identity.
    pub project_created: bool,
    /// Acknowledged task identities in blueprint order.
    pub created_task_ids: Vec<Uuid>,
    /// Admitted revision to retain across retries, even after the template changes or is deleted.
    pub template_revision: i64,
    /// Agents the template names that were left off because the applier may
    /// not use them; the project and its tasks are created without them.
    pub skipped_agents: Vec<SkippedAgent>,
}

/// Application error, separate from entity-creation failure state.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Input, time zone, or resolved dates are invalid.
    #[error("invalid project application")]
    Invalid,
    /// Identity or immutable request conflicts, or template revision differs.
    #[error("project application conflict")]
    Conflict,
    /// No immutable plan exists yet; the caller must authorize and load the template.
    #[error("project application not admitted")]
    NotAdmitted,
    /// A port failed before admission or while recording durable progress.
    #[error("project application port failed: {0}")]
    Port(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Atomic admission and monotonic progress storage.
/// Implementations must serialize concurrent admissions for one creation ID and never replace plans.
pub trait Repository: Send + Sync {
    /// Storage error.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Guard that serializes every entity-creation attempt for one identity.
    type Lease: Send;
    /// Acquire a bounded-wait exclusive application lease.
    fn acquire(
        &self,
        creation_id: Uuid,
    ) -> impl Future<Output = Result<Self::Lease, Self::Err>> + Send;
    /// Find an admitted snapshot without resolving mutable references again.
    fn find(
        &self,
        creation_id: Uuid,
    ) -> impl Future<Output = Result<Option<Snapshot>, Self::Err>> + Send;
    /// Insert only if absent, returning the winning stored snapshot on conflict.
    fn admit(&self, proposed: Snapshot)
    -> impl Future<Output = Result<Snapshot, Self::Err>> + Send;
    /// Durably acknowledge the idempotent project creation.
    fn record_project(
        &self,
        creation_id: Uuid,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Durably acknowledge only existing plan IDs, without removing previous acknowledgments.
    fn record_tasks(
        &self,
        creation_id: Uuid,
        completed: &[Uuid],
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// Accessible task-template configuration lookup.
pub trait TaskConfigurations: Send + Sync {
    /// Lookup error; only `None` represents an inaccessible reference.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Return only a configuration visible to this user, or `None` to use the inline fallback.
    fn resolve(
        &self,
        user: &str,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<TaskTemplateConfiguration>, Self::Err>> + Send;
}

/// Which agents the applier may put to work, by the bots domain's rules.
pub trait Agents: Send + Sync {
    /// Lookup error.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Whether `user` may set `agent` on a project or task.
    fn usable(
        &self,
        user: &str,
        agent: &BotIdStr<'static>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Idempotent entity creation, keyed by the IDs in the prepared plan.
pub trait Entities: Send + Sync {
    /// Entity error.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Create or confirm a project by plan ID; never create a second entity on retry.
    fn create_project(
        &self,
        project: &PreparedProject,
        attribution: &Attribution,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
    /// Process at most 100 tasks and return successfully created plan IDs.
    /// Errors leave every unacknowledged task eligible for retry.
    fn create_tasks(
        &self,
        tasks: &[PreparedTask],
        attribution: &Attribution,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send;
}

/// Application service with independent persistence, lookup, and entity ports.
pub struct Service<'a, R, T, E, A> {
    repository: &'a R,
    configurations: &'a T,
    entities: &'a E,
    agents: &'a A,
}

impl<'a, R: Repository, T: TaskConfigurations, E: Entities, A: Agents> Service<'a, R, T, E, A> {
    /// Compose application ports.
    pub fn new(repository: &'a R, configurations: &'a T, entities: &'a E, agents: &'a A) -> Self {
        Self {
            repository,
            configurations,
            entities,
            agents,
        }
    }

    /// Apply a template once, or resume its stored plan without rebuilding it.
    /// `calendar_days` is the applier's whole-day dates rollout; it shapes only
    /// a plan admitted now, never a stored one.
    #[tracing::instrument(skip_all, fields(template_id = %request.template_id, creation_id = %request.creation_id, calendar_days = calendar_days), err)]
    pub async fn apply(
        &self,
        user: &str,
        template: &ProjectTemplate,
        request: ApplyRequest,
        calendar_days: bool,
        attribution: &Attribution,
    ) -> Result<ApplyResponse, Error> {
        self.apply_or_resume(user, Some((template, calendar_days)), request, attribution)
            .await
    }

    /// Resume an already-authorized immutable plan without reading a mutable template.
    #[tracing::instrument(skip_all, fields(template_id = %request.template_id, creation_id = %request.creation_id))]
    pub async fn resume(
        &self,
        user: &str,
        request: ApplyRequest,
        attribution: &Attribution,
    ) -> Result<ApplyResponse, Error> {
        self.apply_or_resume(user, None, request, attribution).await
    }

    async fn apply_or_resume(
        &self,
        user: &str,
        template: Option<(&ProjectTemplate, bool)>,
        request: ApplyRequest,
        attribution: &Attribution,
    ) -> Result<ApplyResponse, Error> {
        let _lease = self
            .repository
            .acquire(request.creation_id)
            .await
            .map_err(port)?;
        let snapshot = if let Some(mut stored) = self
            .repository
            .find(request.creation_id)
            .await
            .map_err(port)?
        {
            stored.move_agents_out_of_assignees();
            stored
        } else {
            let (template, calendar_days) = template.ok_or(Error::NotAdmitted)?;
            let proposed = self
                .prepare(user, template, request.clone(), calendar_days)
                .await?;
            self.repository.admit(proposed).await.map_err(port)?
        };
        if snapshot.user != user || snapshot.request != request {
            return Err(Error::Conflict);
        }
        let mut project_created = snapshot.project_created;
        if !project_created
            && self
                .entities
                .create_project(&snapshot.project, attribution)
                .await
                .is_ok()
        {
            self.repository
                .record_project(request.creation_id)
                .await
                .map_err(port)?;
            project_created = true;
        }
        let mut completed: HashSet<Uuid> = snapshot.completed_tasks.into_iter().collect();
        if project_created {
            let pending: Vec<_> = snapshot
                .tasks
                .iter()
                .filter(|task| !completed.contains(&task.id))
                .cloned()
                .collect();
            for batch in pending.chunks(10) {
                let Ok(created) = self.entities.create_tasks(batch, attribution).await else {
                    continue;
                };
                let eligible: Vec<_> = created
                    .into_iter()
                    .filter(|id| batch.iter().any(|task| task.id == *id))
                    .collect();
                self.repository
                    .record_tasks(request.creation_id, &eligible)
                    .await
                    .map_err(port)?;
                completed.extend(eligible);
            }
        }
        Ok(ApplyResponse {
            project_id: snapshot.project.id,
            state: if project_created && completed.len() == snapshot.tasks.len() {
                ApplyState::Complete
            } else {
                ApplyState::PartialFailure
            },
            completed_tasks: completed.len(),
            total_tasks: snapshot.tasks.len(),
            project_created,
            created_task_ids: snapshot
                .tasks
                .iter()
                .filter(|task| completed.contains(&task.id))
                .map(|task| task.id)
                .collect(),
            template_revision: snapshot.request.revision,
            skipped_agents: snapshot.skipped_agents,
        })
    }

    async fn prepare(
        &self,
        user: &str,
        template: &ProjectTemplate,
        request: ApplyRequest,
        calendar_days: bool,
    ) -> Result<Snapshot, Error> {
        if request.template_id != template.id
            || request.revision != template.revision
            || request.revision < 1
        {
            return Err(Error::Conflict);
        }
        let zone: Tz = request.time_zone.parse().map_err(|_| Error::Invalid)?;
        let apply_date = Utc::now().with_timezone(&zone).date_naive();
        let config: &ProjectTemplateConfiguration = &template.configuration;
        if config.starter_tasks.len() > 100 || config.dates.as_ref().is_some_and(|d| !d.is_valid())
        {
            return Err(Error::Invalid);
        }
        let mut input = request.project.clone();
        if input.name.trim().is_empty() {
            input.name = config.title.clone().ok_or(Error::Invalid)?;
        }
        if input.description.is_none() && !config.description_markdown.is_empty() {
            input.description = Some(config.description_markdown.clone());
        }
        if input.share_with_team.is_none() {
            input.share_with_team = config.share_with_team;
        }
        let explicit: HashSet<_> = input
            .property_values
            .iter()
            .map(|value| value.property_definition_id)
            .collect();
        let cleared: HashSet<_> = request.cleared_property_ids.iter().copied().collect();
        input
            .property_values
            .retain(|value| !cleared.contains(&value.property_definition_id));
        for default in &config.defaults {
            if cleared.contains(&default.property_id)
                || (config.dates.is_some()
                    && [
                        SystemPropertyKey::START_DATE_UUID,
                        SystemPropertyKey::DUE_DATE_UUID,
                    ]
                    .contains(&default.property_id))
            {
                continue;
            }
            if !input
                .property_values
                .iter()
                .any(|v| v.property_definition_id == default.property_id)
            {
                input
                    .property_values
                    .push(initiative::domain::models::InitialPropertyValue {
                        property_definition_id: default.property_id,
                        value: default.value.clone(),
                    });
            }
        }
        let (start, due) = project_dates(
            &mut input,
            config.dates.as_ref(),
            apply_date,
            zone,
            calendar_days,
            &explicit,
            &cleared,
        )?;
        let project_id = macro_uuid::generate_uuid_v7();
        // Agents the applier may not use are left off rather than failing
        // every retry of the create; each is checked once.
        let mut verdicts: HashMap<String, bool> = HashMap::new();
        let mut skipped_agents = Vec::new();
        let mut project_agents = Vec::new();
        for value in &input.property_values {
            if value.property_definition_id != SystemPropertyKey::AGENT_UUID {
                continue;
            }
            let SetPropertyValue::EntityReference { reference } = &value.value else {
                continue;
            };
            if !self
                .usable(user, &reference.entity_id, &mut verdicts)
                .await?
            {
                project_agents.push(reference.entity_id.clone());
            }
        }
        if !project_agents.is_empty() {
            input.property_values.retain(|value| {
                !matches!(&value.value, SetPropertyValue::EntityReference { reference }
                    if value.property_definition_id == SystemPropertyKey::AGENT_UUID
                        && project_agents.contains(&reference.entity_id))
            });
            skipped_agents.extend(project_agents.into_iter().map(|agent| SkippedAgent {
                agent,
                task_id: None,
            }));
        }
        let mut tasks = Vec::with_capacity(config.starter_tasks.len());
        for starter in &config.starter_tasks {
            let resolved = match starter.task_template_id {
                Some(id) => self.configurations.resolve(user, id).await.map_err(port)?,
                None => None,
            };
            let mut configuration = resolved.unwrap_or_else(|| starter.configuration.clone());
            if configuration
                .title
                .as_ref()
                .is_none_or(|title| title.trim().is_empty())
            {
                configuration.title = starter.configuration.title.clone();
            }
            if configuration.dates.as_ref().is_some_and(|d| !d.is_valid())
                || configuration
                    .title
                    .as_ref()
                    .is_none_or(|s| s.trim().is_empty())
            {
                return Err(Error::Invalid);
            }
            if configuration.share_with_team.is_none() {
                configuration.share_with_team = input.share_with_team;
            }
            let task_anchor = start.unwrap_or(apply_date);
            let (task_start, task_due) = if let Some(dates) = configuration.dates.as_ref() {
                (
                    resolve_date(dates.start.as_ref(), task_anchor).map_err(|_| Error::Invalid)?,
                    resolve_date(dates.due.as_ref(), task_anchor).map_err(|_| Error::Invalid)?,
                )
            } else {
                (
                    configuration.defaults.iter().find_map(|value| {
                        property_day(
                            value.property_id,
                            &value.value,
                            SystemPropertyKey::START_DATE_UUID,
                            zone,
                        )
                    }),
                    configuration.defaults.iter().find_map(|value| {
                        property_day(
                            value.property_id,
                            &value.value,
                            SystemPropertyKey::DUE_DATE_UUID,
                            zone,
                        )
                    }),
                )
            };
            let task_id = macro_uuid::generate_uuid_v7();
            let mut agent = starter.agent.clone();
            if let Some(own) = &agent
                && !self.usable(user, own.as_ref(), &mut verdicts).await?
            {
                skipped_agents.push(SkippedAgent {
                    agent: own.to_string(),
                    task_id: Some(task_id),
                });
                agent = None;
            }
            tasks.push(PreparedTask {
                id: task_id,
                project_id,
                configuration,
                assignee: match &starter.assignee {
                    StarterAssignee::Lead => project_lead(&input)
                        .map(|user_id| StarterAssignee::Person { user_id })
                        .unwrap_or(StarterAssignee::Unassigned),
                    other => other.clone(),
                },
                agent,
                start: task_start,
                due: task_due,
                calendar_days,
            });
        }
        Ok(Snapshot {
            user: user.into(),
            request,
            project: PreparedProject {
                id: project_id,
                input,
                start,
                due,
            },
            tasks,
            project_created: false,
            completed_tasks: Vec::new(),
            skipped_agents,
        })
    }

    /// Whether `user` may use the agent `id` names, asked once per agent; an
    /// id that names no agent is not usable.
    async fn usable(
        &self,
        user: &str,
        id: &str,
        verdicts: &mut HashMap<String, bool>,
    ) -> Result<bool, Error> {
        if let Some(usable) = verdicts.get(id) {
            return Ok(*usable);
        }
        let usable = match BotIdStr::try_from(id.to_owned()) {
            Ok(agent) => self.agents.usable(user, &agent).await.map_err(port)?,
            Err(_) => false,
        };
        verdicts.insert(id.to_owned(), usable);
        Ok(usable)
    }
}

/// The Agent property value naming `agent`.
pub fn agent_value(agent: &BotIdStr<'static>) -> SetPropertyValue {
    SetPropertyValue::EntityReference {
        reference: EntityReference {
            entity_id: agent.to_string(),
            entity_type: EntityType::User,
            specific_message_id: None,
        },
    }
}

/// The project's first assigned person; agents are never a lead.
fn project_lead(input: &CreateInitiativeRequest) -> Option<String> {
    let person =
        |reference: &&EntityReference| BotIdStr::parse_from_str(&reference.entity_id).is_err();
    input
        .property_values
        .iter()
        .find(|value| value.property_definition_id == SystemPropertyKey::ASSIGNEES_UUID)
        .and_then(|value| match &value.value {
            SetPropertyValue::EntityReference { reference } => Some(reference)
                .filter(person)
                .map(|reference| reference.entity_id.clone()),
            SetPropertyValue::MultiEntityReference { references } => references
                .iter()
                .find(person)
                .map(|reference| reference.entity_id.clone()),
            _ => None,
        })
}

fn property_day(id: Uuid, value: &SetPropertyValue, expected: Uuid, zone: Tz) -> Option<NaiveDate> {
    if id != expected {
        return None;
    }
    match value {
        SetPropertyValue::Date {
            value, has_time, ..
        } => {
            let date = if *has_time {
                DateValue::with_time(*value)
            } else {
                DateValue::new(*value)
            };
            Some(date.day_in(zone))
        }
        _ => None,
    }
}

/// The instant a whole `day` is written at: 00:00 UTC of the day with the
/// whole-day dates rollout, which names that day for every viewer, or the
/// day's midnight in `zone` without it.
pub fn whole_day(day: NaiveDate, zone: Tz, calendar_days: bool) -> Result<DateTime<Utc>, Error> {
    let midnight = day.and_time(NaiveTime::MIN);
    if calendar_days {
        return Ok(midnight.and_utc());
    }
    zone.from_local_datetime(&midnight)
        .earliest()
        .map(|at| at.with_timezone(&Utc))
        .ok_or(Error::Invalid)
}

fn project_dates(
    input: &mut CreateInitiativeRequest,
    rules: Option<&TemplateDates>,
    today: NaiveDate,
    zone: Tz,
    calendar_days: bool,
    explicit: &HashSet<Uuid>,
    cleared: &HashSet<Uuid>,
) -> Result<(Option<NaiveDate>, Option<NaiveDate>), Error> {
    let read = |id| {
        input
            .property_values
            .iter()
            .find_map(|value| property_day(value.property_definition_id, &value.value, id, zone))
    };
    let mut start = read(SystemPropertyKey::START_DATE_UUID);
    let mut due = read(SystemPropertyKey::DUE_DATE_UUID);
    // Legacy values keep their exact instants; only tagged rules create calendar defaults.
    if rules.is_none() {
        return Ok((start, due));
    }
    if let Some(rules) = rules {
        if !explicit.contains(&SystemPropertyKey::START_DATE_UUID)
            && !cleared.contains(&SystemPropertyKey::START_DATE_UUID)
        {
            start = resolve_date(rules.start.as_ref(), today).map_err(|_| Error::Invalid)?;
        }
        if !explicit.contains(&SystemPropertyKey::DUE_DATE_UUID)
            && !cleared.contains(&SystemPropertyKey::DUE_DATE_UUID)
        {
            due = resolve_date(rules.due.as_ref(), start.unwrap_or(today))
                .map_err(|_| Error::Invalid)?;
        }
    }
    for (id, day) in [
        (SystemPropertyKey::START_DATE_UUID, start),
        (SystemPropertyKey::DUE_DATE_UUID, due),
    ] {
        if explicit.contains(&id) || cleared.contains(&id) {
            continue;
        }
        if let Some(day) = day {
            let value = whole_day(day, zone, calendar_days)?;
            input
                .property_values
                .retain(|property| property.property_definition_id != id);
            input
                .property_values
                .push(initiative::domain::models::InitialPropertyValue {
                    property_definition_id: id,
                    value: SetPropertyValue::Date {
                        value,
                        has_time: false,
                        time_zone: None,
                    },
                });
        }
    }
    Ok((start, due))
}

fn port(error: impl std::error::Error + Send + Sync + 'static) -> Error {
    Error::Port(Box::new(error))
}
