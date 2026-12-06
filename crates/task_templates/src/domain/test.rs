use super::*;
use models_properties::api::SetPropertyValue;
use models_properties::{EntityReference, EntityType};
use system_properties::SystemPropertyKey;

const OWNER: &str = "macro|ana@example.com";
const PERSON: &str = "macro|bo@example.com";
const AGENT: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a001";
const OTHER_AGENT: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a002";

#[derive(Debug, thiserror::Error)]
#[error("unused port")]
struct Unused;

/// One template as stored before the Agent field, when agents sat in the
/// Assignees default.
struct Legacy;

fn legacy() -> TaskTemplate {
    let assignees = SetPropertyValue::MultiEntityReference {
        references: [AGENT, PERSON, OTHER_AGENT]
            .map(|id| EntityReference::new(id, EntityType::User))
            .into(),
    };
    let configuration = serde_json::json!({
        "propertyIds": [SystemPropertyKey::ASSIGNEES_UUID],
        "defaults": [{
            "propertyId": SystemPropertyKey::ASSIGNEES_UUID,
            "value": assignees,
        }],
        "descriptionMarkdown": "",
    });
    TaskTemplate {
        id: Uuid::nil(),
        user_id: Some(OWNER.into()),
        team_id: None,
        creator_id: Some(OWNER.into()),
        name: "Weekly review".into(),
        configuration: serde_json::from_value(configuration).unwrap(),
        revision: 1,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        can_manage: false,
    }
}

impl Repository for Legacy {
    type Err = Unused;
    async fn list(&self, _: &str, _: Option<Uuid>) -> Result<Vec<TaskTemplate>, Unused> {
        Ok(vec![legacy()])
    }
    async fn get(&self, _: Uuid) -> Result<Option<TaskTemplate>, Unused> {
        Ok(Some(legacy()))
    }
    async fn create(&self, _: &TaskTemplate) -> Result<bool, Unused> {
        Err(Unused)
    }
    async fn update(&self, _: &TaskTemplate, _: i64) -> Result<bool, Unused> {
        Err(Unused)
    }
    async fn delete(&self, _: &TaskTemplate, _: i64) -> Result<bool, Unused> {
        Err(Unused)
    }
}

impl Membership for Unused {
    type Err = Unused;
    async fn access(&self, _: &str, _: Uuid) -> Result<Option<TeamAccess>, Unused> {
        Err(Unused)
    }
}

fn default_ids(configuration: &TaskTemplateConfiguration, property: Uuid) -> Option<Vec<String>> {
    configuration
        .defaults
        .iter()
        .find(|default| default.property_id == property)
        .map(|default| match &default.value {
            SetPropertyValue::MultiEntityReference { references } => references
                .iter()
                .map(|reference| reference.entity_id.clone())
                .collect(),
            SetPropertyValue::EntityReference { reference } => vec![reference.entity_id.clone()],
            other => panic!("unexpected default {other:?}"),
        })
}

/// A task template saved with agents in its Assignees default reads with the
/// first agent as its Agent default and only people in Assignees, so the
/// composer submits a task the server accepts.
#[tokio::test]
async fn a_legacy_templates_agents_read_as_its_agent_default() {
    let service = Service::new(Legacy, Unused);
    let read = service.get(OWNER, Uuid::nil()).await.unwrap();
    let listed = service.list(OWNER, None).await.unwrap();
    for configuration in [&read.configuration, &listed[0].configuration] {
        assert_eq!(
            default_ids(configuration, SystemPropertyKey::ASSIGNEES_UUID),
            Some(vec![PERSON.to_owned()])
        );
        assert_eq!(
            default_ids(configuration, SystemPropertyKey::AGENT_UUID),
            Some(vec![AGENT.to_owned()])
        );
        assert!(
            configuration
                .property_ids
                .contains(&SystemPropertyKey::AGENT_UUID)
        );
        // What the editor reads back saves again.
        configuration.clone().validate().unwrap();
    }
}
