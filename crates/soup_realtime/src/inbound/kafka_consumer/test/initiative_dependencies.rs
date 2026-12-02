use super::*;
use databases::domain::models::DatabaseId;

struct TaskInInitiative(Uuid);

impl TaskInitiativeLookup for TaskInInitiative {
    async fn initiative_of(&self, task_id: &str) -> Result<Option<String>, Report> {
        assert_eq!(task_id, DOCUMENT_ID);
        Ok(Some(self.0.to_string()))
    }
}

#[tokio::test]
async fn changing_task_completion_refreshes_the_initiative_for_its_viewers() {
    let initiative = Uuid::from_u128(42);
    for (before, after) in [
        (StatusOption::InProgress, StatusOption::Completed),
        (StatusOption::Completed, StatusOption::InReview),
        (StatusOption::NotStarted, StatusOption::InProgress),
    ] {
        let event = DeclaredMacroEvent::PropertyMacroEvent(
            PropertyMacroEvent::entity_property_updated(EntityPropertyUpdatedMetadata {
                inherited_from_project: None,
                entity_property_id: Uuid::now_v7(),
                entity_id: DOCUMENT_ID.to_string(),
                entity_type: PropertyEntityType::Task,
                property_definition_id: SystemPropertyKey::STATUS_UUID,
                actor_user_id: Some(user()),
                actor: None,
                on_behalf_of: None,
                source: None,
                value: Some(PropertyValue::SelectOption(vec![after.uuid()])),
                previous_value: Some(PropertyValue::SelectOption(vec![before.uuid()])),
                updated_at: Utc::now(),
            }),
        );
        let service = flaky_service(0);

        process_event(
            &service,
            &NoPullRequestSessions,
            &TaskInInitiative(initiative),
            &event,
            || {},
        )
        .await;

        let patches = service.patches.lock().unwrap();
        let project_patch = update(EntityType::Initiative, initiative);
        if before == StatusOption::Completed || after == StatusOption::Completed {
            assert_eq!(
                *patches,
                vec![update(EntityType::Document, DOCUMENT_ID), project_patch]
            );
        } else {
            assert_eq!(*patches, vec![update(EntityType::Document, DOCUMENT_ID)]);
        }
    }
}

#[tokio::test]
async fn a_projects_cell_replacement_refreshes_each_named_initiative() {
    let from = Uuid::from_u128(41);
    let to = Uuid::from_u128(42);
    let event = DeclaredMacroEvent::DatabaseMacroEvent(DatabaseMacroEvent::new(
        Uuid::from_u128(1).to_string(),
        DatabaseTopicEvent::ProjectReferencesChanged {
            database_id: DatabaseId::from_uuid(Uuid::from_u128(1)),
            initiative_ids: vec![from, to],
        },
    ));
    let service = flaky_service(0);

    process_event(
        &service,
        &NoPullRequestSessions,
        &NoTaskInitiative,
        &event,
        || {},
    )
    .await;

    assert_eq!(
        *service.patches.lock().unwrap(),
        [
            update(EntityType::Initiative, from),
            update(EntityType::Initiative, to),
        ]
    );
}
