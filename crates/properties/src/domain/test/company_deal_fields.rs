//! A company's own deal Stage, Owner and Revenue live on its pipeline
//! entries: every value mutator refuses them, and a customized team's "Deal
//! Stage", before touching storage, for every caller. The values companies
//! hold stay as they are until their copy into pipelines is verified.

use super::*;
use models_properties::api::requests::SetPropertyValue;
use system_properties::CRM_TEAM_STAGE_DEFINITION_NAME;

const COMPANY: &str = "01970000-0000-7000-8000-00000000c0de";

fn refused(error: PropertiesErr) -> bool {
    matches!(error, PropertiesErr::Validation(message) if message.starts_with("A company's deal stage"))
}

fn system_field(id: Uuid, data_type: DataType) -> PropertyDefinition {
    PropertyDefinition {
        owner: PropertyOwner::System,
        is_system: true,
        ..property_definition_for_event(id, "Stage", data_type, false)
    }
}

fn team_stage() -> PropertyDefinition {
    PropertyDefinition {
        owner: PropertyOwner::Team {
            team_id: Uuid::from_u128(0x7EA),
        },
        ..property_definition_for_event(
            Uuid::from_u128(0xD5),
            CRM_TEAM_STAGE_DEFINITION_NAME,
            DataType::SelectString,
            false,
        )
    }
}

fn repo_reading(definition: PropertyDefinition) -> MockPropertiesRepo {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_property_definition()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(definition)) }));
    repo
}

#[tokio::test]
async fn set_entity_property_refuses_a_companys_stage_owner_and_revenue() {
    for (definition, value) in [
        (
            system_field(SystemPropertyKey::STAGE_UUID, DataType::SelectString),
            SetPropertyValue::SelectOption {
                option_id: Uuid::from_u128(0x51),
            },
        ),
        (
            system_field(SystemPropertyKey::COMPANY_OWNER_UUID, DataType::Entity),
            SetPropertyValue::EntityReference {
                reference: models_properties::EntityReference {
                    entity_type: EntityType::User,
                    entity_id: caller_user_id().to_string(),
                    specific_message_id: None,
                },
            },
        ),
        (
            system_field(SystemPropertyKey::REVENUE_UUID, DataType::Number),
            SetPropertyValue::Number { value: 1200.0 },
        ),
        (
            team_stage(),
            SetPropertyValue::SelectOption {
                option_id: Uuid::from_u128(0x52),
            },
        ),
    ] {
        let id = definition.id;
        let event_broker = RecordingEventBroker::default();
        let service = service_with_event_broker(repo_reading(definition), event_broker.clone());

        let error = service
            .set_entity_property(&edit_receipt(COMPANY, EntityType::Company), id, Some(value))
            .await
            .unwrap_err();

        assert!(refused(error));
        assert!(event_broker.events().is_empty());
    }
}

#[tokio::test]
async fn clearing_a_companys_stage_is_refused_for_internal_callers_too() {
    let service =
        service_with_event_broker(repo_reading(team_stage()), RecordingEventBroker::default());

    let error = service
        .set_entity_property_with_source(
            &EditReceipt::dangerously_assert_internal_user(
                COMPANY,
                canonical_entity_type(EntityType::Company),
            ),
            team_stage().id,
            None,
            None,
        )
        .await
        .unwrap_err();

    assert!(refused(error));
}

#[tokio::test]
async fn remove_entity_property_option_refuses_a_companys_team_stage() {
    let mut repo = repo_reading(team_stage());
    repo.expect_remove_entity_property_option().times(0);
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    let error = service
        .remove_entity_property_option(
            &edit_receipt(COMPANY, EntityType::Company),
            team_stage().id,
            Uuid::from_u128(0x52),
        )
        .await
        .unwrap_err();

    assert!(refused(error));
}

#[tokio::test]
async fn option_writes_refuse_a_companys_team_stage() {
    let receipt = edit_receipt(COMPANY, EntityType::Company);
    let service =
        service_with_event_broker(repo_reading(team_stage()), RecordingEventBroker::default());
    let error = service
        .add_entity_property_option(&receipt, team_stage().id, Uuid::from_u128(0x52))
        .await
        .unwrap_err();
    assert!(refused(error));

    let service =
        service_with_event_broker(repo_reading(team_stage()), RecordingEventBroker::default());
    let error = service
        .bulk_update_entity_property_options(
            &receipt,
            vec![crate::domain::model::EntityPropertyOptionUpdate {
                property_definition_id: team_stage().id,
                add_option_ids: vec![Uuid::from_u128(0x52)],
                remove_option_ids: vec![],
            }],
        )
        .await
        .unwrap_err();
    assert!(refused(error));

    let service =
        service_with_event_broker(repo_reading(team_stage()), RecordingEventBroker::default());
    let error = service
        .bulk_update_entities_property_options(
            std::slice::from_ref(&receipt),
            team_stage().id,
            vec![Uuid::from_u128(0x52)],
            vec![],
        )
        .await
        .unwrap_err();
    assert!(refused(error));
}

#[tokio::test]
async fn removing_an_option_elsewhere_reads_no_definition() {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_property_definition().times(0);
    repo.expect_remove_entity_property_option()
        .times(1)
        .returning(|_, _, _, _| Box::pin(async { Ok(None) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    service
        .remove_entity_property_option(
            &edit_receipt("document-1", EntityType::Document),
            Uuid::from_u128(0xA1),
            Uuid::from_u128(0x51),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn delete_entity_property_refuses_a_companys_stage() {
    let entity_property_id = Uuid::from_u128(0xC7);
    let mut repo = repo_reading(system_field(
        SystemPropertyKey::STAGE_UUID,
        DataType::SelectString,
    ));
    repo.expect_lookup_entity_property()
        .times(1)
        .returning(move |_| {
            Box::pin(async move {
                Ok(Some(models_properties::EntityPropertyReference {
                    entity_id: COMPANY.to_string(),
                    entity_type: EntityType::Company,
                    property_definition_id: SystemPropertyKey::STAGE_UUID,
                }))
            })
        });
    repo.expect_delete_entity_property().times(0);
    let event_broker = RecordingEventBroker::default();
    let service = service_with_event_broker(repo, event_broker.clone());

    let error = service
        .delete_entity_property(
            &edit_receipt(COMPANY, EntityType::Company),
            entity_property_id,
        )
        .await
        .unwrap_err();

    assert!(refused(error));
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn a_users_own_property_named_deal_stage_stays_writable() {
    let definition = property_definition_for_event(
        Uuid::from_u128(0xD6),
        CRM_TEAM_STAGE_DEFINITION_NAME,
        DataType::SelectString,
        false,
    );
    let mut repo = repo_reading(definition.clone());
    repo.expect_remove_entity_property_option()
        .times(1)
        .returning(|_, _, _, _| Box::pin(async { Ok(None) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    service
        .remove_entity_property_option(
            &edit_receipt(COMPANY, EntityType::Company),
            definition.id,
            Uuid::from_u128(0x51),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_teams_own_deal_stage_of_another_type_stays_writable() {
    let definition = PropertyDefinition {
        owner: PropertyOwner::Team {
            team_id: Uuid::from_u128(0x7EA),
        },
        ..property_definition_for_event(
            Uuid::from_u128(0xD7),
            CRM_TEAM_STAGE_DEFINITION_NAME,
            DataType::String,
            false,
        )
    };
    let mut repo = repo_reading(definition.clone());
    repo.expect_upsert_entity_property()
        .times(1)
        .returning(|id, kind, definition, value| {
            let snapshot = entity_property_mutation(id, kind, definition, value);
            Box::pin(async move { Ok(snapshot) })
        });
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    service
        .set_entity_property(
            &edit_receipt("task-1", EntityType::Task),
            definition.id,
            Some(SetPropertyValue::String {
                value: "Discovery".to_string(),
            }),
        )
        .await
        .unwrap();
}
