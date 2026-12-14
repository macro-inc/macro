use chrono::{DateTime, Utc};
use properties_types::service::{
    entity_property::EntityProperty,
    entity_property_with_definition::EntityPropertyWithDefinition,
    property_definition::PropertyDefinition,
    property_option::{PropertyOption, PropertyOptionValue},
    property_value::PropertyValue,
};
use properties_types::shared::{DataType, EntityType, PropertyOwner};
use uuid::Uuid;

use crate::{SoupProperty, SoupSelectedOption};

const STATUS: Uuid = Uuid::from_u128(1);
const DOING: Uuid = Uuid::from_u128(2);
const IN_PROGRESS: Uuid = Uuid::from_u128(3);
const REVIEW: Uuid = Uuid::from_u128(4);

fn option(id: Uuid, source: Option<Uuid>, color: Option<&str>) -> PropertyOption {
    PropertyOption {
        id,
        property_definition_id: STATUS,
        display_order: 1,
        value: PropertyOptionValue::String("Doing".into()),
        color: color.map(Into::into),
        group: Some("started".into()),
        owner: None,
        source_option_id: source,
        archived: false,
        created_at: DateTime::<Utc>::UNIX_EPOCH,
        updated_at: DateTime::<Utc>::UNIX_EPOCH,
    }
}

fn status_property(options: Vec<PropertyOption>) -> EntityPropertyWithDefinition {
    EntityPropertyWithDefinition {
        property: EntityProperty {
            id: Uuid::from_u128(9),
            entity_id: "task-1".into(),
            entity_type: EntityType::Document,
            property_definition_id: STATUS,
            created_at: DateTime::<Utc>::UNIX_EPOCH,
            updated_at: DateTime::<Utc>::UNIX_EPOCH,
        },
        definition: PropertyDefinition {
            id: STATUS,
            owner: PropertyOwner::System,
            display_name: "Status".into(),
            data_type: DataType::SelectString,
            is_multi_select: false,
            specific_entity_type: None,
            created_at: DateTime::<Utc>::UNIX_EPOCH,
            updated_at: DateTime::<Utc>::UNIX_EPOCH,
            is_system: true,
            is_metadata: false,
        },
        value: Some(PropertyValue::SelectOption(vec![DOING])),
        options: Some(options),
    }
}

#[test]
fn keeps_the_selected_option_with_its_color() {
    let property = SoupProperty::from(status_property(vec![
        option(DOING, Some(IN_PROGRESS), Some("#E5484D")),
        option(REVIEW, None, Some("#12A594")),
    ]));

    assert_eq!(
        property.selected_options,
        vec![SoupSelectedOption {
            id: DOING,
            group: Some("started".into()),
            source_option_id: Some(IN_PROGRESS),
            display_order: 1,
            color: Some("#E5484D".into()),
        }]
    );
}

#[test]
fn sends_selected_options_under_their_web_name() {
    let property = SoupProperty::from(status_property(vec![option(DOING, None, None)]));
    let json = serde_json::to_value(&property).unwrap();

    assert_eq!(json["selected_options"][0]["id"], DOING.to_string());
    assert!(json["selected_options"][0].get("color").is_none());
}
