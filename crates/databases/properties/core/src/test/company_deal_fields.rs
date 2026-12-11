//! Legacy company deal writes remain frozen. Company property reads and
//! definition listings hide every field covered by the write freeze (the system
//! Stage, Owner and Revenue plus any team single-select Deal Stage), while
//! non-company entities and non-frozen fields keep their normal visibility.

use super::*;
use crate::PropertyTargetKey;
use crate::model::{EntityPropertiesKey, EntityPropertyInfo};
use chrono::Utc;
use entity_access_core::models::EntityType as AccessEntityType;
use properties_types::api::requests::SetPropertyValue;
use properties_types::service::entity_property::EntityProperty;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use system_properties_core::CRM_TEAM_STAGE_DEFINITION_NAME;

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

// Tasks have document access receipts; exercise their resolved storage type.
const TASK: &str = "01970000-0000-7000-8000-00000000a001";
const CONTACT: &str = "01970000-0000-7000-8000-00000000a002";

fn repo_for_team_stage_target(entity_type: EntityType) -> MockPropertiesRepo {
    let mut repo = repo_reading(team_stage());
    if entity_type == EntityType::Task {
        expect_task_storage(&mut repo, Uuid::parse_str(TASK).unwrap());
    }
    repo
}

#[tokio::test]
async fn a_teams_single_select_deal_stage_can_be_set_and_cleared_on_tasks_and_contacts() {
    for (entity_id, entity_type) in [(TASK, EntityType::Task), (CONTACT, EntityType::Contact)] {
        for option_id in [Some(Uuid::from_u128(0x52)), None] {
            let mut repo = repo_for_team_stage_target(entity_type);
            if option_id.is_some() {
                repo.expect_count_valid_property_options()
                    .times(1)
                    .returning(|_, _| Box::pin(async { Ok(1) }));
            }
            let expected_value = option_id.map(|id| PropertyValue::SelectOption(vec![id]));
            repo.expect_upsert_entity_property()
                .withf(move |id, kind, definition, value| {
                    id == entity_id
                        && *kind == entity_type
                        && *definition == team_stage().id
                        && *value == expected_value
                })
                .times(1)
                .returning(|id, kind, definition, value| {
                    let snapshot = entity_property_mutation(id, kind, definition, value);
                    Box::pin(async move { Ok(snapshot) })
                });
            let events = RecordingEventBroker::default();
            let service = service_with_event_broker(repo, events.clone());
            let result = service
                .set_entity_property(
                    &edit_receipt(entity_id, entity_type),
                    team_stage().id,
                    option_id.map(|option_id| SetPropertyValue::SelectOption { option_id }),
                )
                .await
                .unwrap();
            assert_eq!(result.property.entity_type, entity_type);
            assert_eq!(
                result.value,
                option_id.map(|id| PropertyValue::SelectOption(vec![id]))
            );
            assert_eq!(events.events().len(), 1);
        }
    }
}

#[tokio::test]
async fn a_teams_single_select_deal_stage_uses_normal_option_validation_on_tasks_and_contacts() {
    for (entity_id, entity_type) in [(TASK, EntityType::Task), (CONTACT, EntityType::Contact)] {
        for operation in 0..3 {
            // Only the single-entity bulk API resolves task storage before
            // rejecting an invalid single-select delta.
            let repo = if operation == 1 {
                repo_for_team_stage_target(entity_type)
            } else {
                repo_reading(team_stage())
            };
            let events = RecordingEventBroker::default();
            let service = service_with_event_broker(repo, events.clone());
            let receipt = edit_receipt(entity_id, entity_type);
            let option_id = Uuid::from_u128(0x52);
            let error = match operation {
                0 => service
                    .add_entity_property_option(&receipt, team_stage().id, option_id)
                    .await
                    .unwrap_err(),
                1 => service
                    .bulk_update_entity_property_options(
                        &receipt,
                        vec![crate::model::EntityPropertyOptionUpdate {
                            property_definition_id: team_stage().id,
                            add_option_ids: vec![option_id],
                            remove_option_ids: vec![],
                        }],
                    )
                    .await
                    .unwrap_err(),
                _ => service
                    .bulk_update_entities_property_options(
                        &[receipt],
                        team_stage().id,
                        vec![option_id],
                        vec![],
                    )
                    .await
                    .unwrap_err(),
            };
            assert!(matches!(error, PropertiesErr::Validation(message)
                if message == "Option add/remove is only supported for multi-select properties"));
            assert!(events.events().is_empty());
        }
    }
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
                reference: properties_types::EntityReference {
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
            vec![crate::model::EntityPropertyOptionUpdate {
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
                Ok(Some(properties_types::EntityPropertyReference {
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
    let stage = team_stage();
    let stage_id = stage.id;
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_property_definition()
        .withf(move |id| *id == stage_id)
        .returning(move |_| {
            let stage = stage.clone();
            Box::pin(async move { Ok(Some(stage)) })
        });
    repo.expect_get_property_definitions()
        .withf(move |ids| ids == [stage_id])
        .returning(move |_| {
            let stage = team_stage();
            Box::pin(async move { Ok(vec![stage]) })
        });
    repo.expect_get_editable_property_definition_ids()
        .returning(|ids, _| {
            let ids = ids.to_vec();
            Box::pin(async move { Ok(ids) })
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
            .get_property_value(&receipt, team_stage().id)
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
                    SystemPropertyKey::REVENUE_UUID,
                    team_stage().id,
                ],
            )
            .await
            .unwrap()
            .is_empty()
    );
    // Internal company reads hide frozen team Deal Stage too.
    let internal = EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_internal_user(
        COMPANY,
        AccessEntityType::CrmCompany,
    );
    assert!(
        service
            .get_property_value(&internal, team_stage().id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        service
            .get_property_values(&internal, &[team_stage().id])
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
        .times(2)
        .returning(move |_, _, _| {
            let stored = stored.clone();
            Box::pin(async move { Ok(stored) })
        });
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    for (entity_id, entity_type) in [(COMPANY, EntityType::Company), ("task-1", EntityType::Task)] {
        let properties = service
            .get_entity_properties(&view_receipt(entity_id, entity_type))
            .await
            .unwrap();

        let ids: Vec<Uuid> = properties
            .iter()
            .map(|property| property.property_definition_id)
            .collect();
        assert_eq!(ids, vec![team_text_deal_stage().id]);
    }
}

#[tokio::test]
async fn an_uncopied_company_owner_is_hidden_unconditionally() {
    let owner = system_field(SystemPropertyKey::COMPANY_OWNER_UUID, DataType::Entity);
    let stage = system_field(SystemPropertyKey::STAGE_UUID, DataType::SelectString);
    let revenue = system_field(SystemPropertyKey::REVENUE_UUID, DataType::Number);
    let stored = vec![info(&owner), info(&stage), info(&revenue), info(&region())];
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
        .get_entity_properties(&view_receipt(COMPANY, EntityType::Company))
        .await
        .unwrap();
    assert_eq!(properties.len(), 1);
    assert_eq!(properties[0].property_definition_id, region().id);
}

#[tokio::test]
async fn bulk_and_with_definitions_reads_hide_frozen_deal_fields_only_on_companies() {
    let with_def = |entity_id: &str, entity_type: EntityType, definition: PropertyDefinition| {
        EntityPropertyWithDefinition {
            property: EntityProperty {
                id: Uuid::now_v7(),
                entity_id: entity_id.to_string(),
                entity_type,
                property_definition_id: definition.id,
                created_at: Utc::now(),
                updated_at: Utc::now(),
            },
            definition,
            value: None,
            options: None,
        }
    };
    let unrecorded_team_stage = PropertyDefinition {
        id: Uuid::from_u128(0xD9),
        ..team_stage()
    };
    let user_deal_stage = PropertyDefinition {
        owner: PropertyOwner::User {
            user_id: caller_user_id().to_string(),
        },
        ..property_definition_for_event(
            Uuid::from_u128(0xDA),
            CRM_TEAM_STAGE_DEFINITION_NAME,
            DataType::SelectString,
            false,
        )
    };
    let company_rows = vec![
        with_def(
            COMPANY,
            EntityType::Company,
            system_field(SystemPropertyKey::STAGE_UUID, DataType::SelectString),
        ),
        with_def(COMPANY, EntityType::Company, team_stage()),
        with_def(COMPANY, EntityType::Company, unrecorded_team_stage.clone()),
        with_def(COMPANY, EntityType::Company, user_deal_stage.clone()),
        with_def(COMPANY, EntityType::Company, region()),
    ];
    let contact_rows = vec![
        with_def(CONTACT, EntityType::Contact, unrecorded_team_stage.clone()),
        with_def(CONTACT, EntityType::Contact, region()),
    ];

    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_editable_property_definition_ids()
        .returning(|ids, _| {
            let ids = ids.to_vec();
            Box::pin(async move { Ok(ids) })
        });
    let company_rows_single = company_rows.clone();
    repo.expect_get_entity_properties_with_definitions()
        .times(1)
        .return_once(move |_, _, _| Box::pin(async move { Ok(company_rows_single) }));
    let company_key = EntityPropertiesKey {
        entity_id: COMPANY.to_string(),
        entity_type: EntityType::Company,
    };
    let contact_key = EntityPropertiesKey {
        entity_id: CONTACT.to_string(),
        entity_type: EntityType::Contact,
    };
    repo.expect_get_entity_properties_batch()
        .times(1)
        .return_once(move |_, _| {
            let mut map = HashMap::new();
            map.insert(company_key, company_rows);
            map.insert(contact_key, contact_rows);
            Box::pin(async move { Ok(map) })
        });
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    let single = service
        .get_entity_properties_with_definitions(&view_receipt(COMPANY, EntityType::Company))
        .await
        .unwrap();
    let single_ids: Vec<Uuid> = single.iter().map(|p| p.definition.id).collect();
    assert_eq!(single_ids, vec![user_deal_stage.id, region().id]);

    let company_receipt = view_receipt(COMPANY, EntityType::Company);
    let contact_receipt = view_receipt(CONTACT, EntityType::Contact);
    let bulk = service
        .get_bulk_entity_properties(&[company_receipt, contact_receipt], Vec::new())
        .await
        .unwrap();
    let bulk_company_ids: Vec<Uuid> = bulk
        .get(&PropertyTargetKey {
            entity_id: COMPANY.to_string(),
            entity_type: AccessEntityType::CrmCompany,
        })
        .unwrap()
        .iter()
        .map(|p| p.definition.id)
        .collect();
    assert_eq!(bulk_company_ids, vec![user_deal_stage.id, region().id]);

    let bulk_contact_ids: Vec<Uuid> = bulk
        .get(&PropertyTargetKey {
            entity_id: CONTACT.to_string(),
            entity_type: AccessEntityType::CrmContact,
        })
        .unwrap()
        .iter()
        .map(|p| p.definition.id)
        .collect();
    assert_eq!(
        bulk_contact_ids,
        vec![unrecorded_team_stage.id, region().id]
    );
}

#[tokio::test]
async fn a_teams_own_single_select_deal_stage_on_contacts_and_tasks_remains_readable() {
    let definition = team_stage();
    for (entity_id, entity_type) in [(CONTACT, EntityType::Contact), (TASK, EntityType::Task)] {
        let stored = vec![info(&definition)];
        let mut repo = MockPropertiesRepo::new();
        if entity_type == EntityType::Task {
            expect_task_storage(&mut repo, Uuid::parse_str(TASK).unwrap());
        }
        repo.expect_get_editable_property_definition_ids()
            .returning(|ids, _| {
                let ids = ids.to_vec();
                Box::pin(async move { Ok(ids) })
            });
        repo.expect_get_entity_properties()
            .return_once(move |_, _, _| Box::pin(async move { Ok(stored) }));
        let service = service_with_event_broker(repo, RecordingEventBroker::default());
        let properties = service
            .get_entity_properties(&view_receipt(entity_id, entity_type))
            .await
            .unwrap();
        assert_eq!(properties.len(), 1);
        assert_eq!(properties[0].property_definition_id, definition.id);
    }
}

#[tokio::test]
async fn definition_listings_hide_team_deal_stage_only_for_companies() {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_list_property_definitions()
        .returning(|_, _, _| Box::pin(async { Ok(vec![team_stage(), region()]) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    let company_listed = service
        .list_property_definitions(None, None, false, Some(EntityType::Company))
        .await
        .unwrap();
    assert_eq!(
        company_listed.iter().map(|d| d.id).collect::<Vec<_>>(),
        vec![region().id]
    );

    for kind in [EntityType::Contact, EntityType::Task] {
        let listed = service
            .list_property_definitions(None, None, false, Some(kind))
            .await
            .unwrap();
        assert_eq!(
            listed.iter().map(|d| d.id).collect::<Vec<_>>(),
            vec![team_stage().id, region().id]
        );
    }
}
