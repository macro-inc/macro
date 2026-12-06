//! Legacy company deal writes remain frozen. Reads hide only source values
//! proven copied, while unrelated fields keep their normal visibility.

use super::*;
use crate::domain::model::EntityPropertyInfo;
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
    if matches!(definition.owner, PropertyOwner::Team { .. }) {
        let id = definition.id;
        repo.expect_get_editable_property_definition_ids()
            .returning(move |_, _| Box::pin(async move { Ok(vec![id]) }));
    }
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
async fn removing_an_option_elsewhere_still_checks_definition_access() {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_property_definition().returning(|id| {
        Box::pin(async move {
            Ok(Some(property_definition_for_event(
                id,
                "Personal field",
                DataType::String,
                false,
            )))
        })
    });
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

/// A team's own "Deal Stage" text property, which is not the CRM's.
fn team_text_deal_stage() -> PropertyDefinition {
    PropertyDefinition {
        owner: PropertyOwner::Team {
            team_id: Uuid::from_u128(0x7EA),
        },
        ..property_definition_for_event(
            Uuid::from_u128(0xD8),
            CRM_TEAM_STAGE_DEFINITION_NAME,
            DataType::String,
            false,
        )
    }
}

#[tokio::test]
async fn a_teams_own_deal_stage_of_another_type_stays_writable() {
    let definition = team_text_deal_stage();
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

fn info(definition: &PropertyDefinition) -> EntityPropertyInfo {
    EntityPropertyInfo {
        property_definition_id: definition.id,
        owner: definition.owner.clone(),
        display_name: definition.display_name.clone(),
        data_type: definition.data_type,
        is_multi_select: definition.is_multi_select,
        is_system: definition.is_system,
        value: None,
        options: Vec::new(),
    }
}

fn deal_definitions() -> Vec<PropertyDefinition> {
    vec![
        system_field(SystemPropertyKey::STAGE_UUID, DataType::SelectString),
        system_field(SystemPropertyKey::COMPANY_OWNER_UUID, DataType::Entity),
        system_field(SystemPropertyKey::REVENUE_UUID, DataType::Number),
        team_stage(),
    ]
}

fn region() -> PropertyDefinition {
    PropertyDefinition {
        owner: PropertyOwner::Team {
            team_id: Uuid::from_u128(0x7EA),
        },
        ..property_definition_for_event(
            Uuid::from_u128(0xD7),
            "Region",
            DataType::SelectString,
            false,
        )
    }
}

#[tokio::test]
async fn a_companys_properties_leave_out_its_deal_fields() {
    let mut stored: Vec<EntityPropertyInfo> = deal_definitions().iter().map(info).collect();
    stored.push(info(&region()));
    let mut repo = MockPropertiesRepo::new();
    repo.expect_copied_company_deal_properties().returning(|_| {
        Box::pin(async {
            Ok(deal_definitions()
                .into_iter()
                .map(|d| (Uuid::parse_str(COMPANY).unwrap(), d.id))
                .collect())
        })
    });
    repo.expect_get_editable_property_definition_ids()
        .returning(|ids, _| {
            let ids = ids.to_vec();
            Box::pin(async move { Ok(ids) })
        });
    repo.expect_get_entity_properties()
        .times(1)
        .return_once(move |_, _, _| Box::pin(async move { Ok(stored) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    let properties = service
        .get_entity_properties(&view_receipt(COMPANY, EntityType::Company))
        .await
        .unwrap();

    let ids: Vec<Uuid> = properties
        .iter()
        .map(|property| property.property_definition_id)
        .collect();
    assert_eq!(ids, vec![region().id]);
}

#[tokio::test]
async fn reading_a_companys_stage_by_id_reads_nothing() {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_copied_company_deal_properties().returning(|_| {
        Box::pin(async {
            Ok(deal_definitions()
                .into_iter()
                .map(|d| (Uuid::parse_str(COMPANY).unwrap(), d.id))
                .collect())
        })
    });
    repo.expect_get_entity_property_value().times(0);
    repo.expect_get_entity_property_values().times(0);
    let service = service_with_event_broker(repo, RecordingEventBroker::default());
    let receipt = view_receipt(COMPANY, EntityType::Company);

    assert!(
        service
            .get_property_value(&receipt, SystemPropertyKey::STAGE_UUID)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        service
            .get_property_values(
                &receipt,
                &[
                    SystemPropertyKey::COMPANY_OWNER_UUID,
                    SystemPropertyKey::REVENUE_UUID
                ],
            )
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn definition_listings_leave_out_the_deal_fields() {
    let mut definitions = deal_definitions();
    definitions.push(region());
    let mut repo = MockPropertiesRepo::new();
    repo.expect_retired_company_deal_definitions()
        .returning(|_| {
            Box::pin(async { Ok(deal_definitions().into_iter().map(|d| d.id).collect()) })
        });
    repo.expect_list_property_definitions()
        .times(1)
        .return_once(move |_, _, _| Box::pin(async move { Ok(definitions) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    let listed = service
        .list_property_definitions(None, None, true, Some(EntityType::Company))
        .await
        .unwrap();

    let ids: Vec<Uuid> = listed.iter().map(|definition| definition.id).collect();
    assert_eq!(ids, vec![region().id]);
}

#[tokio::test]
async fn a_teams_own_deal_stage_of_another_type_stays_readable() {
    let stored = vec![info(&team_text_deal_stage())];
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_editable_property_definition_ids()
        .returning(|ids, _| {
            let ids = ids.to_vec();
            Box::pin(async move { Ok(ids) })
        });
    repo.expect_get_entity_properties()
        .times(1)
        .return_once(move |_, _, _| Box::pin(async move { Ok(stored) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    let properties = service
        .get_entity_properties(&view_receipt("task-1", EntityType::Task))
        .await
        .unwrap();

    let ids: Vec<Uuid> = properties
        .iter()
        .map(|property| property.property_definition_id)
        .collect();
    assert_eq!(ids, vec![team_text_deal_stage().id]);
}

#[tokio::test]
async fn an_uncopied_company_owner_remains_readable() {
    let definition = system_field(SystemPropertyKey::COMPANY_OWNER_UUID, DataType::Entity);
    let stored = vec![info(&definition)];
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_entity_properties()
        .return_once(move |_, _, _| Box::pin(async move { Ok(stored) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());
    let properties = service
        .get_entity_properties(&view_receipt(COMPANY, EntityType::Company))
        .await
        .unwrap();
    assert_eq!(properties.len(), 1);
    assert_eq!(properties[0].property_definition_id, definition.id);
}

#[tokio::test]
async fn a_teams_own_single_select_deal_stage_on_a_contact_remains_readable() {
    let definition = team_stage();
    let stored = vec![info(&definition)];
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_editable_property_definition_ids()
        .returning(|ids, _| {
            let ids = ids.to_vec();
            Box::pin(async move { Ok(ids) })
        });
    repo.expect_get_entity_properties()
        .return_once(move |_, _, _| Box::pin(async move { Ok(stored) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());
    let properties = service
        .get_entity_properties(&view_receipt("contact-1", EntityType::Contact))
        .await
        .unwrap();
    assert_eq!(properties.len(), 1);
    assert_eq!(properties[0].property_definition_id, definition.id);
}

#[tokio::test]
async fn definition_listings_keep_unrecorded_single_select_deal_stage() {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_list_property_definitions()
        .returning(|_, _, _| Box::pin(async { Ok(vec![team_stage()]) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());
    for kind in [EntityType::Company, EntityType::Contact, EntityType::Task] {
        let listed = service
            .list_property_definitions(None, None, false, Some(kind))
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, team_stage().id);
    }
}
