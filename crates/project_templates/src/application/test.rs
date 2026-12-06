use super::*;
use crate::domain::PropertyDefault;
use entity_templates::dates::TemplateDate;
use initiative::domain::models::InitialPropertyValue;

const LOS_ANGELES: Tz = chrono_tz::America::Los_Angeles;
const AUCKLAND: Tz = chrono_tz::Pacific::Auckland;
const START: Uuid = SystemPropertyKey::START_DATE_UUID;
const DUE: Uuid = SystemPropertyKey::DUE_DATE_UUID;

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn whole(text: &str) -> SetPropertyValue {
    SetPropertyValue::Date {
        value: at(text),
        has_time: false,
        time_zone: None,
    }
}

fn written(input: &CreateInitiativeRequest, id: Uuid) -> Option<DateTime<Utc>> {
    input
        .property_values
        .iter()
        .find(|value| value.property_definition_id == id)
        .and_then(|value| match &value.value {
            SetPropertyValue::Date { value, .. } => Some(*value),
            _ => None,
        })
}

fn plan(
    input: &mut CreateInitiativeRequest,
    rules: &TemplateDates,
    zone: Tz,
    calendar_days: bool,
) -> (Option<NaiveDate>, Option<NaiveDate>) {
    let explicit = input
        .property_values
        .iter()
        .map(|value| value.property_definition_id)
        .collect();
    project_dates(
        input,
        Some(rules),
        day("2026-12-04"),
        zone,
        calendar_days,
        &explicit,
        &HashSet::new(),
    )
    .unwrap()
}

#[test]
fn a_whole_day_is_written_at_utc_midnight_with_the_rollout() {
    for zone in [LOS_ANGELES, AUCKLAND] {
        assert_eq!(
            whole_day(day("2026-12-11"), zone, true).unwrap(),
            at("2026-12-11T00:00:00Z")
        );
    }
}

#[test]
fn a_whole_day_is_written_at_local_midnight_without_the_rollout() {
    assert_eq!(
        whole_day(day("2026-12-11"), LOS_ANGELES, false).unwrap(),
        at("2026-12-11T08:00:00Z")
    );
    assert_eq!(
        whole_day(day("2026-12-11"), AUCKLAND, false).unwrap(),
        at("2026-12-10T11:00:00Z")
    );
}

#[test]
fn template_project_dates_follow_the_appliers_rollout() {
    let rules = TemplateDates {
        start: Some(TemplateDate::Fixed {
            date: day("2026-12-07"),
        }),
        due: Some(TemplateDate::Relative { days: 4 }),
    };
    for (calendar_days, start, due) in [
        (true, "2026-12-07T00:00:00Z", "2026-12-11T00:00:00Z"),
        (false, "2026-12-07T08:00:00Z", "2026-12-11T08:00:00Z"),
    ] {
        let mut input = CreateInitiativeRequest::default();
        let days = plan(&mut input, &rules, LOS_ANGELES, calendar_days);
        assert_eq!(days, (Some(day("2026-12-07")), Some(day("2026-12-11"))));
        assert_eq!(written(&input, START), Some(at(start)));
        assert_eq!(written(&input, DUE), Some(at(due)));
    }
}

#[test]
fn an_explicit_start_held_at_utc_midnight_anchors_the_due_on_its_own_day() {
    let rules = TemplateDates {
        start: None,
        due: Some(TemplateDate::Relative { days: 4 }),
    };
    let mut input = CreateInitiativeRequest {
        property_values: vec![InitialPropertyValue {
            property_definition_id: START,
            value: whole("2026-12-07T00:00:00Z"),
        }],
        ..Default::default()
    };
    let days = plan(&mut input, &rules, LOS_ANGELES, true);
    assert_eq!(days, (Some(day("2026-12-07")), Some(day("2026-12-11"))));
    assert_eq!(written(&input, START), Some(at("2026-12-07T00:00:00Z")));
    assert_eq!(written(&input, DUE), Some(at("2026-12-11T00:00:00Z")));
}

#[test]
fn an_explicit_date_names_the_day_it_is_read_as() {
    assert_eq!(
        property_day(DUE, &whole("2026-12-11T00:00:00Z"), DUE, LOS_ANGELES),
        Some(day("2026-12-11"))
    );
    assert_eq!(
        property_day(DUE, &whole("2026-12-11T08:00:00Z"), DUE, LOS_ANGELES),
        Some(day("2026-12-11"))
    );
    let timed = SetPropertyValue::Date {
        value: at("2026-12-11T00:00:00Z"),
        has_time: true,
        time_zone: None,
    };
    assert_eq!(
        property_day(DUE, &timed, DUE, LOS_ANGELES),
        Some(day("2026-12-10"))
    );
}

#[test]
fn an_explicit_local_midnight_start_is_kept_and_anchors_the_due() {
    let rules = TemplateDates {
        start: None,
        due: Some(TemplateDate::Relative { days: 4 }),
    };
    let mut input = CreateInitiativeRequest {
        property_values: vec![InitialPropertyValue {
            property_definition_id: START,
            value: whole("2026-12-07T08:00:00Z"),
        }],
        ..Default::default()
    };
    let days = plan(&mut input, &rules, LOS_ANGELES, true);
    assert_eq!(days, (Some(day("2026-12-07")), Some(day("2026-12-11"))));
    assert_eq!(written(&input, START), Some(at("2026-12-07T08:00:00Z")));
    assert_eq!(written(&input, DUE), Some(at("2026-12-11T00:00:00Z")));
}

#[test]
fn a_task_planned_before_the_rollout_keeps_local_midnight() {
    let task = PreparedTask {
        id: Uuid::nil(),
        project_id: Uuid::nil(),
        configuration: TaskTemplateConfiguration {
            title: Some("Kickoff".into()),
            share_with_team: None,
            dates: None,
            property_ids: Vec::new(),
            defaults: Vec::new(),
            description_markdown: String::new(),
        },
        assignee: StarterAssignee::Unassigned,
        agent: None,
        start: None,
        due: Some(day("2026-12-11")),
        calendar_days: true,
    };
    let mut stored = serde_json::to_value(&task).unwrap();
    stored.as_object_mut().unwrap().remove("calendar_days");
    let read: PreparedTask = serde_json::from_value(stored).unwrap();
    assert!(!read.calendar_days);
}

/// Ports `prepare` never reaches, beside a task-template lookup that finds
/// nothing, so starters keep their inline fields.
struct Unused;

#[derive(Debug, thiserror::Error)]
#[error("unused port")]
struct UnusedPort;

impl Repository for Unused {
    type Err = UnusedPort;
    type Lease = ();
    async fn acquire(&self, _: Uuid) -> Result<(), UnusedPort> {
        Err(UnusedPort)
    }
    async fn find(&self, _: Uuid) -> Result<Option<Snapshot>, UnusedPort> {
        Err(UnusedPort)
    }
    async fn admit(&self, _: Snapshot) -> Result<Snapshot, UnusedPort> {
        Err(UnusedPort)
    }
    async fn record_project(&self, _: Uuid) -> Result<(), UnusedPort> {
        Err(UnusedPort)
    }
    async fn record_tasks(&self, _: Uuid, _: &[Uuid]) -> Result<(), UnusedPort> {
        Err(UnusedPort)
    }
}

impl TaskConfigurations for Unused {
    type Err = UnusedPort;
    async fn resolve(
        &self,
        _: &str,
        _: Uuid,
    ) -> Result<Option<TaskTemplateConfiguration>, UnusedPort> {
        Ok(None)
    }
}

impl Entities for Unused {
    type Err = UnusedPort;
    async fn create_project(&self, _: &PreparedProject, _: &Attribution) -> Result<(), UnusedPort> {
        Err(UnusedPort)
    }
    async fn create_tasks(
        &self,
        _: &[PreparedTask],
        _: &Attribution,
    ) -> Result<Vec<Uuid>, UnusedPort> {
        Err(UnusedPort)
    }
}

const PROJECT_AGENT: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a001";
const TASK_AGENT: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a002";
const AGENT: Uuid = SystemPropertyKey::AGENT_UUID;

fn agent(id: &str) -> BotIdStr<'static> {
    BotIdStr::try_from(id.to_owned()).unwrap()
}

fn starter(title: &str, agent: Option<BotIdStr<'static>>) -> crate::domain::StarterTask {
    crate::domain::StarterTask {
        task_template_id: None,
        configuration: TaskTemplateConfiguration {
            title: Some(title.into()),
            share_with_team: None,
            dates: None,
            property_ids: Vec::new(),
            defaults: Vec::new(),
            description_markdown: String::new(),
        },
        assignee: StarterAssignee::Lead,
        agent,
    }
}

fn template(agent: Option<BotIdStr<'static>>) -> ProjectTemplate {
    ProjectTemplate {
        id: Uuid::nil(),
        user_id: Some("macro|ana@example.com".into()),
        team_id: None,
        creator_id: None,
        name: "Launch".into(),
        configuration: ProjectTemplateConfiguration {
            title: Some("Launch".into()),
            share_with_team: None,
            dates: None,
            property_ids: vec![AGENT],
            // The project's agent is an ordinary project default.
            defaults: agent
                .map(|agent| PropertyDefault {
                    property_id: AGENT,
                    value: agent_value(&agent),
                })
                .into_iter()
                .collect(),
            description_markdown: String::new(),
            starter_tasks: vec![
                starter("Own agent", Some(self::agent(TASK_AGENT))),
                starter("Project's agent", None),
            ],
        },
        revision: 1,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        can_manage: true,
    }
}

fn request(project: CreateInitiativeRequest, cleared: Vec<Uuid>) -> ApplyRequest {
    ApplyRequest {
        creation_id: Uuid::nil(),
        template_id: Uuid::nil(),
        revision: 1,
        project,
        time_zone: "UTC".into(),
        cleared_property_ids: cleared,
    }
}

fn agent_written(input: &CreateInitiativeRequest) -> Vec<String> {
    input
        .property_values
        .iter()
        .filter(|value| value.property_definition_id == AGENT)
        .filter_map(|value| match &value.value {
            SetPropertyValue::EntityReference { reference } => Some(reference.entity_id.clone()),
            _ => None,
        })
        .collect()
}

/// The agents the applier may use; every other agent is someone else's.
struct Usable(&'static [&'static str]);

impl Agents for Usable {
    type Err = UnusedPort;
    async fn usable(&self, user: &str, agent: &BotIdStr<'static>) -> Result<bool, UnusedPort> {
        assert_eq!(user, "macro|ana@example.com");
        Ok(self.0.contains(&agent.as_ref()))
    }
}

const EVERY_AGENT: Usable = Usable(&[PROJECT_AGENT, TASK_AGENT]);

async fn prepared_with(
    agents: &Usable,
    template: &ProjectTemplate,
    request: ApplyRequest,
) -> Snapshot {
    Service::new(&Unused, &Unused, &Unused, agents)
        .prepare("macro|ana@example.com", template, request, false)
        .await
        .unwrap()
}

async fn prepared(template: &ProjectTemplate, request: ApplyRequest) -> Snapshot {
    prepared_with(&EVERY_AGENT, template, request).await
}

#[tokio::test]
async fn a_template_gives_the_project_its_agent_and_each_starter_its_own() {
    let snapshot = prepared(
        &template(Some(agent(PROJECT_AGENT))),
        request(CreateInitiativeRequest::default(), Vec::new()),
    )
    .await;
    assert_eq!(agent_written(&snapshot.project.input), vec![PROJECT_AGENT]);
    let agents: Vec<_> = snapshot
        .tasks
        .iter()
        .map(|task| task.agent.as_ref().map(ToString::to_string))
        .collect();
    // The second starter takes the project's agent by joining the project.
    assert_eq!(agents, vec![Some(TASK_AGENT.to_owned()), None]);
}

#[tokio::test]
async fn the_draft_overrides_or_clears_the_templates_project_agent() {
    let template = template(Some(agent(PROJECT_AGENT)));
    let chosen = CreateInitiativeRequest {
        property_values: vec![InitialPropertyValue {
            property_definition_id: AGENT,
            value: application_agent(TASK_AGENT),
        }],
        ..Default::default()
    };
    let snapshot = prepared(&template, request(chosen, Vec::new())).await;
    assert_eq!(agent_written(&snapshot.project.input), vec![TASK_AGENT]);

    let snapshot = prepared(
        &template,
        request(CreateInitiativeRequest::default(), vec![AGENT]),
    )
    .await;
    assert!(agent_written(&snapshot.project.input).is_empty());
}

#[tokio::test]
async fn an_agent_is_never_a_starters_lead() {
    let lead = CreateInitiativeRequest {
        property_values: vec![InitialPropertyValue {
            property_definition_id: SystemPropertyKey::ASSIGNEES_UUID,
            value: SetPropertyValue::MultiEntityReference {
                references: [PROJECT_AGENT, "macro|ana@example.com"]
                    .map(|id| EntityReference {
                        entity_id: id.into(),
                        entity_type: EntityType::User,
                        specific_message_id: None,
                    })
                    .into(),
            },
        }],
        ..Default::default()
    };
    let snapshot = prepared(&template(None), request(lead, Vec::new())).await;
    assert!(snapshot.tasks.iter().all(|task| matches!(
        &task.assignee,
        StarterAssignee::Person { user_id } if user_id == "macro|ana@example.com"
    )));
    assert!(agent_written(&snapshot.project.input).is_empty());
}

#[test]
fn a_plan_stored_before_agents_reads_without_one() {
    let mut stored = serde_json::to_value(PreparedTask {
        id: Uuid::nil(),
        project_id: Uuid::nil(),
        configuration: starter("Kickoff", None).configuration,
        assignee: StarterAssignee::Unassigned,
        agent: None,
        start: None,
        due: None,
        calendar_days: false,
    })
    .unwrap();
    stored.as_object_mut().unwrap().remove("agent");
    let read: PreparedTask = serde_json::from_value(stored).unwrap();
    assert!(read.agent.is_none());
}

fn application_agent(id: &str) -> SetPropertyValue {
    agent_value(&agent(id))
}

#[tokio::test]
async fn agents_the_applier_may_not_use_are_left_off_and_reported() {
    let template = template(Some(agent(PROJECT_AGENT)));
    let snapshot = prepared_with(
        &Usable(&[]),
        &template,
        request(CreateInitiativeRequest::default(), Vec::new()),
    )
    .await;
    assert!(agent_written(&snapshot.project.input).is_empty());
    assert!(snapshot.tasks.iter().all(|task| task.agent.is_none()));
    assert_eq!(
        snapshot.skipped_agents,
        [
            SkippedAgent {
                agent: PROJECT_AGENT.into(),
                task_id: None,
            },
            SkippedAgent {
                agent: TASK_AGENT.into(),
                task_id: Some(snapshot.tasks[0].id),
            },
        ]
    );

    // Only the one the applier may not use is left off.
    let snapshot = prepared_with(
        &Usable(&[TASK_AGENT]),
        &template,
        request(CreateInitiativeRequest::default(), Vec::new()),
    )
    .await;
    assert!(agent_written(&snapshot.project.input).is_empty());
    assert_eq!(
        snapshot.tasks[0].agent.as_ref().map(ToString::to_string),
        Some(TASK_AGENT.to_owned())
    );
    assert_eq!(
        snapshot.skipped_agents,
        [SkippedAgent {
            agent: PROJECT_AGENT.into(),
            task_id: None,
        }]
    );
}

#[test]
fn a_plan_stored_before_skipped_agents_reads_with_none() {
    let stored = serde_json::json!({
        "user": "macro|ana@example.com",
        "request": request(CreateInitiativeRequest::default(), Vec::new()),
        "project": {
            "id": Uuid::nil(),
            "input": CreateInitiativeRequest::default(),
            "start": null,
            "due": null,
        },
        "tasks": [],
        "project_created": false,
        "completed_tasks": [],
    });
    let read: Snapshot = serde_json::from_value(stored).unwrap();
    assert!(read.skipped_agents.is_empty());
}

/// An in-memory ledger and entity store that refuses agents in Assignees, as
/// the initiative and task services do.
#[derive(Default)]
struct Ledger {
    snapshot: std::sync::Mutex<Option<Snapshot>>,
    project: std::sync::Mutex<Option<CreateInitiativeRequest>>,
    tasks: std::sync::Mutex<Vec<PreparedTask>>,
}

impl Repository for Ledger {
    type Err = UnusedPort;
    type Lease = ();
    async fn acquire(&self, _: Uuid) -> Result<(), UnusedPort> {
        Ok(())
    }
    async fn find(&self, _: Uuid) -> Result<Option<Snapshot>, UnusedPort> {
        Ok(self.snapshot.lock().unwrap().clone())
    }
    async fn admit(&self, proposed: Snapshot) -> Result<Snapshot, UnusedPort> {
        Ok(self
            .snapshot
            .lock()
            .unwrap()
            .get_or_insert(proposed)
            .clone())
    }
    async fn record_project(&self, _: Uuid) -> Result<(), UnusedPort> {
        if let Some(snapshot) = self.snapshot.lock().unwrap().as_mut() {
            snapshot.project_created = true;
        }
        Ok(())
    }
    async fn record_tasks(&self, _: Uuid, completed: &[Uuid]) -> Result<(), UnusedPort> {
        if let Some(snapshot) = self.snapshot.lock().unwrap().as_mut() {
            snapshot.completed_tasks.extend_from_slice(completed);
        }
        Ok(())
    }
}

fn names_an_agent(value: &SetPropertyValue) -> bool {
    match value {
        SetPropertyValue::EntityReference { reference } => {
            BotIdStr::parse_from_str(&reference.entity_id).is_ok()
        }
        SetPropertyValue::MultiEntityReference { references } => references
            .iter()
            .any(|reference| BotIdStr::parse_from_str(&reference.entity_id).is_ok()),
        _ => false,
    }
}

impl Entities for Ledger {
    type Err = UnusedPort;
    async fn create_project(
        &self,
        project: &PreparedProject,
        _: &Attribution,
    ) -> Result<(), UnusedPort> {
        if project.input.property_values.iter().any(|value| {
            value.property_definition_id == SystemPropertyKey::ASSIGNEES_UUID
                && names_an_agent(&value.value)
        }) {
            return Err(UnusedPort);
        }
        *self.project.lock().unwrap() = Some(project.input.clone());
        Ok(())
    }
    async fn create_tasks(
        &self,
        tasks: &[PreparedTask],
        _: &Attribution,
    ) -> Result<Vec<Uuid>, UnusedPort> {
        let mut created = Vec::new();
        for task in tasks {
            if matches!(&task.assignee, StarterAssignee::Person { user_id }
                if BotIdStr::parse_from_str(user_id).is_ok())
            {
                continue;
            }
            self.tasks.lock().unwrap().push(task.clone());
            created.push(task.id);
        }
        Ok(created)
    }
}

fn assignees_written(input: &CreateInitiativeRequest) -> Vec<String> {
    input
        .property_values
        .iter()
        .filter(|value| value.property_definition_id == SystemPropertyKey::ASSIGNEES_UUID)
        .flat_map(|value| match &value.value {
            SetPropertyValue::MultiEntityReference { references } => references
                .iter()
                .map(|reference| reference.entity_id.clone())
                .collect(),
            SetPropertyValue::EntityReference { reference } => vec![reference.entity_id.clone()],
            _ => Vec::new(),
        })
        .collect()
}

fn task_people(ledger: &Ledger) -> Vec<(Option<String>, Option<String>)> {
    ledger
        .tasks
        .lock()
        .unwrap()
        .iter()
        .map(|task| {
            (
                match &task.assignee {
                    StarterAssignee::Person { user_id } => Some(user_id.clone()),
                    _ => None,
                },
                task.agent.as_ref().map(ToString::to_string),
            )
        })
        .collect()
}

/// The ledger fakes ignore who acts.
fn attribution() -> Attribution {
    Attribution::direct(activity::Actor::new_from_bot(agent(TASK_AGENT).bot_id()))
}

async fn apply_legacy(agents: &Usable) -> (Ledger, ApplyResponse) {
    use crate::domain::test::{OWNER, legacy_template, templates};
    let template = templates(legacy_template())
        .get(OWNER, Uuid::nil())
        .await
        .unwrap();
    let ledger = Ledger::default();
    let response = Service::new(&ledger, &Unused, &ledger, agents)
        .apply(
            OWNER,
            &template,
            request(CreateInitiativeRequest::default(), Vec::new()),
            false,
            &attribution(),
        )
        .await
        .unwrap();
    (ledger, response)
}

/// Applying a template saved before the Agent field creates the project and
/// every starter, with agents in Agent and only people in Assignees.
#[tokio::test]
async fn a_legacy_template_applies_with_its_agents_in_agent() {
    use crate::domain::test::{OTHER_AGENT, PERSON, PROJECT_AGENT, TASK_AGENT};
    let (ledger, response) = apply_legacy(&Usable(&[PROJECT_AGENT, TASK_AGENT, OTHER_AGENT])).await;
    assert_eq!(response.state, ApplyState::Complete, "{response:?}");
    assert_eq!(response.completed_tasks, 3);
    assert!(response.skipped_agents.is_empty());
    let project = ledger.project.lock().unwrap().clone().unwrap();
    assert_eq!(agent_written(&project), vec![PROJECT_AGENT]);
    assert_eq!(assignees_written(&project), vec![PERSON]);
    assert_eq!(
        task_people(&ledger),
        [
            (None, Some(TASK_AGENT.to_owned())),
            (None, None),
            (Some(PERSON.to_owned()), None),
        ]
    );
}

/// Agents of a legacy template the applier may not use are left off and
/// reported, like any template's.
#[tokio::test]
async fn a_legacy_templates_agents_the_applier_may_not_use_are_skipped() {
    use crate::domain::test::{PERSON, PROJECT_AGENT, TASK_AGENT};
    let (ledger, response) = apply_legacy(&Usable(&[])).await;
    assert_eq!(response.state, ApplyState::Complete, "{response:?}");
    let project = ledger.project.lock().unwrap().clone().unwrap();
    assert!(agent_written(&project).is_empty());
    assert_eq!(assignees_written(&project), vec![PERSON]);
    assert_eq!(
        response
            .skipped_agents
            .iter()
            .map(|skipped| skipped.agent.as_str())
            .collect::<Vec<_>>(),
        [PROJECT_AGENT, TASK_AGENT]
    );
    assert!(
        task_people(&ledger)
            .iter()
            .all(|(_, agent)| agent.is_none())
    );
}

/// A plan admitted before the Agent field, with agents in Assignees, still
/// finishes when resumed.
#[tokio::test]
async fn a_legacy_plan_resumes_with_its_agents_in_agent() {
    use crate::domain::test::{OWNER, PERSON, PROJECT_AGENT, TASK_AGENT};
    let assignee = |id: &str| StarterAssignee::Person { user_id: id.into() };
    let task = |assignee| PreparedTask {
        id: macro_uuid::generate_uuid_v7(),
        project_id: Uuid::nil(),
        configuration: starter("Kickoff", None).configuration,
        assignee,
        agent: None,
        start: None,
        due: None,
        calendar_days: false,
    };
    let legacy = Snapshot {
        user: OWNER.into(),
        request: request(CreateInitiativeRequest::default(), Vec::new()),
        project: PreparedProject {
            id: Uuid::nil(),
            input: CreateInitiativeRequest {
                property_values: vec![InitialPropertyValue {
                    property_definition_id: SystemPropertyKey::ASSIGNEES_UUID,
                    value: SetPropertyValue::MultiEntityReference {
                        references: [PROJECT_AGENT, PERSON]
                            .map(|id| EntityReference::new(id, EntityType::User))
                            .into(),
                    },
                }],
                ..Default::default()
            },
            start: None,
            due: None,
        },
        tasks: vec![
            task(assignee(TASK_AGENT)),
            task(assignee(PROJECT_AGENT)),
            task(assignee(PERSON)),
        ],
        project_created: false,
        completed_tasks: Vec::new(),
        skipped_agents: Vec::new(),
    };
    let ledger = Ledger {
        snapshot: std::sync::Mutex::new(Some(legacy)),
        ..Default::default()
    };
    let response = Service::new(&ledger, &Unused, &ledger, &EVERY_AGENT)
        .resume(
            OWNER,
            request(CreateInitiativeRequest::default(), Vec::new()),
            &attribution(),
        )
        .await
        .unwrap();
    assert_eq!(response.state, ApplyState::Complete, "{response:?}");
    let project = ledger.project.lock().unwrap().clone().unwrap();
    assert_eq!(agent_written(&project), vec![PROJECT_AGENT]);
    assert_eq!(assignees_written(&project), vec![PERSON]);
    assert_eq!(
        task_people(&ledger),
        [
            (None, Some(TASK_AGENT.to_owned())),
            (None, None),
            (Some(PERSON.to_owned()), None),
        ]
    );
}
