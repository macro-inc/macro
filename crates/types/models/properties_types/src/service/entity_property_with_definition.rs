//! Service layer composite entity property with definition model.

use serde::{Deserialize, Serialize};

use super::entity_property::EntityProperty;
use super::property_definition::PropertyDefinition;
use super::property_option::PropertyOption;
use super::property_value::PropertyValue;

/// Entity property with its definition, value, and options (service representation).
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct EntityPropertyWithDefinition {
    pub property: EntityProperty,
    pub definition: PropertyDefinition,
    pub value: Option<PropertyValue>,
    /// The definition's options on reads. A task Status write carries only
    /// the option it stored.
    pub options: Option<Vec<PropertyOption>>,
}

impl EntityPropertyWithDefinition {
    /// The selected options among the attached ones, in value order; `None`
    /// when the property carries no options.
    pub fn selected_options(&self) -> Option<Vec<&PropertyOption>> {
        let options = self.options.as_ref()?;
        let selected = match &self.value {
            Some(PropertyValue::SelectOption(selected)) => selected.as_slice(),
            _ => &[],
        };
        Some(
            selected
                .iter()
                .filter_map(|id| options.iter().find(|option| option.id == *id))
                .collect(),
        )
    }

    /// Whether a selected option is in `group`.
    pub fn has_selected_group(&self, group: &str) -> bool {
        self.selected_options()
            .into_iter()
            .flatten()
            .any(|option| option.group.as_deref() == Some(group))
    }
}

// ===== Conversions =====

impl From<EntityPropertyWithDefinition> for crate::api::EntityPropertyWithDefinitionResponse {
    fn from(svc: EntityPropertyWithDefinition) -> Self {
        Self {
            property: svc.property.into(),
            definition: svc.definition.into(),
            value: svc.value.map(Into::into),
            options: svc
                .options
                .map(|opts| opts.into_iter().map(Into::into).collect()),
        }
    }
}
