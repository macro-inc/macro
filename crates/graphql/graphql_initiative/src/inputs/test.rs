use async_graphql::ID;
use graphql_properties::GraphqlSetPropertyValue;
use properties_types::api::requests::SetPropertyValue;
use uuid::Uuid;
use {project_core::models::CreateInitiativeRequest, project_core::models::InitialPropertyValue};

use super::{CreateInitiativeInput, InitialPropertyValueInput};

fn input(property_values: Vec<InitialPropertyValueInput>) -> CreateInitiativeInput {
    CreateInitiativeInput {
        name: "Launch".into(),
        description: None,
        member_ids: None,
        share_with_team: Some(false),
        property_values: Some(property_values),
        parent_folder_id: None,
    }
}

#[test]
fn initial_values_convert_to_the_domain_request() {
    let status = Uuid::from_u128(1);
    let in_progress = Uuid::from_u128(2);
    let due = Uuid::from_u128(3);
    let request = CreateInitiativeRequest::try_from(input(vec![
        InitialPropertyValueInput {
            property_definition_id: ID(status.to_string()),
            value: GraphqlSetPropertyValue::SelectOption(ID(in_progress.to_string())),
        },
        InitialPropertyValueInput {
            property_definition_id: ID(due.to_string()),
            value: GraphqlSetPropertyValue::Date("2026-10-01T00:00:00Z".into()),
        },
    ]))
    .expect("valid input");

    assert_eq!(request.share_with_team, Some(false));
    assert_eq!(
        request.property_values,
        vec![
            InitialPropertyValue {
                property_definition_id: status,
                value: SetPropertyValue::SelectOption {
                    option_id: in_progress,
                },
            },
            InitialPropertyValue {
                property_definition_id: due,
                value: SetPropertyValue::Date {
                    value: "2026-10-01T00:00:00Z".parse().unwrap(),
                    has_time: false,
                    time_zone: None,
                },
            },
        ]
    );
}

#[test]
fn malformed_initial_values_fail_before_the_service_is_called() {
    for value in [
        InitialPropertyValueInput {
            property_definition_id: ID("not-a-uuid".into()),
            value: GraphqlSetPropertyValue::Boolean(true),
        },
        InitialPropertyValueInput {
            property_definition_id: ID(Uuid::from_u128(1).to_string()),
            value: GraphqlSetPropertyValue::Date("yesterday".into()),
        },
    ] {
        assert!(CreateInitiativeRequest::try_from(input(vec![value])).is_err());
    }
}

#[test]
fn parent_folder_id_converts_losslessly_on_create_and_update() {
    use super::UpdateInitiativeInput;
    use async_graphql::MaybeUndefined;
    use initiative::domain::models::UpdateInitiativeRequest;

    let folder = Uuid::from_u128(0x42);
    let mut create = input(vec![]);
    create.parent_folder_id = Some(ID(folder.to_string()));
    let create_req = CreateInitiativeRequest::try_from(create).expect("valid parent folder");
    assert_eq!(create_req.parent_folder_id, Some(folder));

    let omit = UpdateInitiativeRequest::try_from(UpdateInitiativeInput {
        name: None,
        member_ids: None,
        share_permission: None,
        parent_folder_id: MaybeUndefined::Undefined,
    })
    .unwrap();
    assert_eq!(omit.parent_folder_id, None);

    let clear = UpdateInitiativeRequest::try_from(UpdateInitiativeInput {
        name: None,
        member_ids: None,
        share_permission: None,
        parent_folder_id: MaybeUndefined::Null,
    })
    .unwrap();
    assert_eq!(clear.parent_folder_id, Some(None));

    let set = UpdateInitiativeRequest::try_from(UpdateInitiativeInput {
        name: None,
        member_ids: None,
        share_permission: None,
        parent_folder_id: MaybeUndefined::Value(ID(folder.to_string())),
    })
    .unwrap();
    assert_eq!(set.parent_folder_id, Some(Some(folder)));

    assert!(
        UpdateInitiativeRequest::try_from(UpdateInitiativeInput {
            name: None,
            member_ids: None,
            share_permission: None,
            parent_folder_id: MaybeUndefined::Value(ID("not-a-uuid".into())),
        })
        .is_err()
    );
}
