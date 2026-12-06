use super::*;

fn configuration(assignee: StarterAssignee) -> ProjectTemplateConfiguration {
    ProjectTemplateConfiguration {
        title: None,
        share_with_team: None,
        dates: None,
        property_ids: Vec::new(),
        defaults: Vec::new(),
        description_markdown: String::new(),
        starter_tasks: vec![StarterTask {
            task_template_id: None,
            configuration: TaskTemplateConfiguration {
                title: Some("Draft the brief".into()),
                share_with_team: None,
                dates: None,
                property_ids: Vec::new(),
                defaults: Vec::new(),
                description_markdown: String::new(),
            },
            assignee,
            agent: None,
        }],
    }
}

fn person(user_id: &str) -> StarterAssignee {
    StarterAssignee::Person {
        user_id: user_id.into(),
    }
}

/// A starter task's agent goes in its `agent`, never its assignee; saying so
/// names that field.
#[test]
fn a_starter_assigned_to_an_agent_is_refused_naming_its_agent_field() {
    let refused = configuration(person("bot|01928f3e-6a2b-7c3d-8e4f-00000000a001")).validate();
    assert!(
        matches!(refused, Err(Error::AgentAsAssignee)),
        "{refused:?}"
    );
    assert!(Error::AgentAsAssignee.to_string().contains("`agent`"));

    for assignee in [
        person("macro|ana@example.com"),
        // A hosted agent teammate is a person-like user.
        person("macro|teammate@example.invalid"),
        StarterAssignee::Lead,
        StarterAssignee::Unassigned,
    ] {
        configuration(assignee).validate().unwrap();
    }
}

pub(crate) const PROJECT_AGENT: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a001";
pub(crate) const TASK_AGENT: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a002";
pub(crate) const OTHER_AGENT: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a003";
pub(crate) const OWNER: &str = "macro|ana@example.com";
pub(crate) const PERSON: &str = "macro|bo@example.com";

fn user(id: &str) -> models_properties::EntityReference {
    models_properties::EntityReference::new(id, models_properties::EntityType::User)
}

fn starter_json(title: &str, assignee: &str) -> serde_json::Value {
    serde_json::json!({
        "configuration": {
            "title": title,
            "propertyIds": [],
            "descriptionMarkdown": "",
        },
        "assignee": { "kind": "person", "user_id": assignee },
    })
}

/// A template as stored before the Agent field: agents sat in the project's
/// Assignees default and a starter's first assignee was often an agent.
pub(crate) fn legacy_template() -> ProjectTemplate {
    let assignees = SetPropertyValue::MultiEntityReference {
        references: vec![user(PROJECT_AGENT), user(PERSON), user(OTHER_AGENT)],
    };
    let configuration = serde_json::json!({
        "title": "Launch",
        "propertyIds": [SystemPropertyKey::ASSIGNEES_UUID],
        "defaults": [{
            "propertyId": SystemPropertyKey::ASSIGNEES_UUID,
            "value": assignees,
        }],
        "descriptionMarkdown": "",
        "starterTasks": [
            starter_json("Own agent", TASK_AGENT),
            starter_json("Project's agent", PROJECT_AGENT),
            starter_json("A person's", PERSON),
        ],
    });
    ProjectTemplate {
        id: Uuid::nil(),
        user_id: Some(OWNER.into()),
        team_id: None,
        creator_id: Some(OWNER.into()),
        name: "Launch".into(),
        configuration: serde_json::from_value(configuration).unwrap(),
        revision: 1,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        can_manage: false,
    }
}

/// One stored template, replaced by updates at the expected revision.
pub(crate) struct Stored(pub(crate) std::sync::Mutex<ProjectTemplate>);

#[derive(Debug, thiserror::Error)]
#[error("unused port")]
pub(crate) struct Unused;

impl Repository for Stored {
    type Err = Unused;
    async fn list(
        &self,
        _: &str,
        _: Option<Uuid>,
        _: Option<Uuid>,
    ) -> Result<Vec<ProjectTemplate>, Unused> {
        Ok(vec![self.0.lock().unwrap().clone()])
    }
    async fn get(&self, id: Uuid) -> Result<Option<ProjectTemplate>, Unused> {
        let template = self.0.lock().unwrap().clone();
        Ok((template.id == id).then_some(template))
    }
    async fn create(&self, _: &ProjectTemplate) -> Result<bool, Unused> {
        Err(Unused)
    }
    async fn update(&self, template: &ProjectTemplate, expected: i64) -> Result<bool, Unused> {
        let mut stored = self.0.lock().unwrap();
        if stored.revision != expected {
            return Ok(false);
        }
        *stored = ProjectTemplate {
            revision: expected + 1,
            ..template.clone()
        };
        Ok(true)
    }
    async fn delete(&self, _: &ProjectTemplate, _: i64) -> Result<bool, Unused> {
        Err(Unused)
    }
}

impl Membership for Unused {
    type Err = Unused;
    async fn access(&self, _: &str, _: Uuid) -> Result<Option<TeamAccess>, Unused> {
        Err(Unused)
    }
}

pub(crate) fn templates(template: ProjectTemplate) -> Service<Stored, Unused> {
    Service::new(Stored(std::sync::Mutex::new(template)), Unused)
}

fn agent_default(configuration: &ProjectTemplateConfiguration) -> Option<String> {
    configuration
        .defaults
        .iter()
        .find(|default| default.property_id == SystemPropertyKey::AGENT_UUID)
        .and_then(|default| agent_id(&default.value))
}

fn assignees_default(configuration: &ProjectTemplateConfiguration) -> Option<Vec<String>> {
    configuration
        .defaults
        .iter()
        .find(|default| default.property_id == SystemPropertyKey::ASSIGNEES_UUID)
        .map(|default| match &default.value {
            SetPropertyValue::MultiEntityReference { references } => references
                .iter()
                .map(|reference| reference.entity_id.clone())
                .collect(),
            other => panic!("unexpected Assignees default {other:?}"),
        })
}

/// A template saved before the Agent field reads with its agents in the Agent
/// default and starters' own `agent`, never in Assignees.
#[tokio::test]
async fn a_legacy_template_reads_with_its_agents_out_of_assignees() {
    let service = templates(legacy_template());
    let read = service.get(OWNER, Uuid::nil()).await.unwrap();
    let listed = service.list(OWNER, None, None).await.unwrap();
    for configuration in [&read.configuration, &listed[0].configuration] {
        // The first agent is the project's; the field holds one.
        assert_eq!(agent_default(configuration).as_deref(), Some(PROJECT_AGENT));
        assert_eq!(
            assignees_default(configuration),
            Some(vec![PERSON.to_owned()])
        );
        assert!(
            configuration
                .property_ids
                .contains(&SystemPropertyKey::AGENT_UUID)
        );
        let starters: Vec<_> = configuration
            .starter_tasks
            .iter()
            .map(|task| {
                (
                    match &task.assignee {
                        StarterAssignee::Person { user_id } => Some(user_id.as_str()),
                        _ => None,
                    },
                    task.agent.as_ref().map(ToString::to_string),
                )
            })
            .collect();
        assert_eq!(
            starters,
            [
                (None, Some(TASK_AGENT.to_owned())),
                // The project's agent comes with the project.
                (None, None),
                (Some(PERSON), None),
            ]
        );
    }
}

/// An Assignees default holding only agents goes; a starter keeps the agent
/// it already has.
#[test]
fn an_agent_only_assignees_default_goes_and_a_starters_own_agent_stays() {
    let mut template = legacy_template();
    template.configuration.defaults[0].value = SetPropertyValue::EntityReference {
        reference: user(OTHER_AGENT),
    };
    template.configuration.starter_tasks[0].agent =
        Some(BotIdStr::try_from(PROJECT_AGENT.to_owned()).unwrap());
    template.configuration.move_agents_out_of_assignees();
    let configuration = &template.configuration;
    assert_eq!(assignees_default(configuration), None);
    assert_eq!(agent_default(configuration).as_deref(), Some(OTHER_AGENT));
    let first = &configuration.starter_tasks[0];
    assert!(matches!(first.assignee, StarterAssignee::Unassigned));
    assert_eq!(
        first.agent.as_ref().map(ToString::to_string).as_deref(),
        Some(PROJECT_AGENT)
    );
}

/// Opening a legacy template in the editor and saving it again works; new
/// writes naming an agent as an assignee are still refused.
#[tokio::test]
async fn a_legacy_template_saves_again_as_read() {
    let service = templates(legacy_template());
    let read = service.get(OWNER, Uuid::nil()).await.unwrap();
    let saved = service
        .update(
            OWNER,
            Uuid::nil(),
            UpdateProjectTemplateRequest {
                revision: read.revision,
                name: read.name.clone(),
                configuration: read.configuration.clone(),
            },
        )
        .await
        .unwrap();
    assert_eq!(saved.revision, 2);
    assert_eq!(
        agent_default(&saved.configuration).as_deref(),
        Some(PROJECT_AGENT)
    );

    let refused = service
        .update(
            OWNER,
            Uuid::nil(),
            UpdateProjectTemplateRequest {
                revision: saved.revision,
                name: saved.name.clone(),
                configuration: legacy_template().configuration,
            },
        )
        .await;
    assert!(
        matches!(refused, Err(Error::AgentAsAssignee)),
        "{refused:?}"
    );
}
