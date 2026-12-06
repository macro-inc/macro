//! Attaching a property without a value only where the entity lacks it.

use super::*;

fn assignees_definition() -> PropertyDefinition {
    PropertyDefinition {
        id: SystemPropertyKey::ASSIGNEES_UUID,
        owner: PropertyOwner::System,
        display_name: "Assignees".into(),
        data_type: DataType::Entity,
        is_multi_select: true,
        specific_entity_type: Some(EntityType::User),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        is_system: true,
        is_metadata: false,
    }
}

#[tokio::test]
async fn attaching_writes_only_where_absent_and_publishes_nothing() {
    for already_stored in [false, true] {
        let task_id = Uuid::from_u128(0x7A5C);
        let mut repo = MockPropertiesRepo::new();
        repo.expect_get_document_sub_types().returning(move |_| {
            Box::pin(async move { Ok(HashMap::from([(task_id, DocumentSubType::Task)])) })
        });
        repo.expect_get_property_definition()
            .returning(|_| Box::pin(async { Ok(Some(assignees_definition())) }));
        repo.expect_upsert_entity_property().never();
        repo.expect_attach_entity_property_if_absent()
            .once()
            .withf(move |id, kind, property| {
                id == task_id.to_string()
                    && *kind == EntityType::Task
                    && *property == SystemPropertyKey::ASSIGNEES_UUID
            })
            .return_once(move |_, _, _| Box::pin(async move { Ok(!already_stored) }));
        let events = RecordingEventBroker::default();
        let service = service_with_event_broker(repo, events.clone());
        service
            .attach_entity_property(
                &edit_receipt(&task_id.to_string(), EntityType::Document),
                SystemPropertyKey::ASSIGNEES_UUID,
            )
            .await
            .unwrap();
        assert!(events.events().is_empty());
    }
}

#[tokio::test]
async fn attaching_checks_the_property_like_a_write() {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_attach_entity_property_if_absent().never();
    let service = service_with_event_broker(repo, RecordingEventBroker::default());
    let result = service
        .attach_entity_property(
            &edit_receipt("row", EntityType::DatabaseRow),
            SystemPropertyKey::ASSIGNEES_UUID,
        )
        .await;
    assert!(matches!(result, Err(PropertiesErr::Validation(_))));
}
