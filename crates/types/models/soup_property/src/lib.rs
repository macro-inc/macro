//! Soup property model - simplified property representation for the Soup API.

use properties_types::service::{
    entity_property_with_definition::EntityPropertyWithDefinition,
    property_definition::PropertyDefinition, property_option::PropertyOption,
    property_value::PropertyValue,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A selected option as a Soup item shows it: enough to draw it without the
/// definition's option list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct SoupSelectedOption {
    /// The option's id.
    pub id: Uuid,

    /// The option's group; for Status, its category.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,

    /// The option this catalog copy was made from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_option_id: Option<Uuid>,

    /// Ordering within the definition's options.
    pub display_order: i32,

    /// The option's own color; absent uses its group's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

impl From<&PropertyOption> for SoupSelectedOption {
    fn from(option: &PropertyOption) -> Self {
        Self {
            id: option.id,
            group: option.group.clone(),
            source_option_id: option.source_option_id,
            display_order: option.display_order,
            color: option.color.clone(),
        }
    }
}

/// A property attached to a Soup item.
///
/// This is a simplified representation: the definition, the value, and the
/// selected options, without the assignment metadata or the full option list.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct SoupProperty {
    /// Globally unique id of the assignment attaching this property to an entity.
    pub id: Uuid,

    /// The property definition
    pub definition: PropertyDefinition,

    /// The property value, if set
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<PropertyValue>,

    /// The options the value selects, in value order, so a reader can draw a
    /// Status's category and color.
    #[serde(
        default,
        rename = "selected_options",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub selected_options: Vec<SoupSelectedOption>,
}

impl From<EntityPropertyWithDefinition> for SoupProperty {
    /// Converts from the full entity property representation, keeping only
    /// the selected options of its option list.
    fn from(prop: EntityPropertyWithDefinition) -> Self {
        let selected_options = prop
            .selected_options()
            .into_iter()
            .flatten()
            .map(SoupSelectedOption::from)
            .collect();
        Self {
            id: prop.property.id,
            definition: prop.definition,
            value: prop.value,
            selected_options,
        }
    }
}

#[cfg(test)]
mod test;
