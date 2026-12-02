//! Shared field defaults for templates that create Macro entities.

#[cfg(test)]
mod test;

use crate::dates::TemplateDates;
use models_properties::api::SetPropertyValue;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use utoipa::ToSchema;
use uuid::Uuid;

/// Invalid or oversized reusable entity field configuration.
#[derive(Debug, thiserror::Error)]
#[error("invalid entity template configuration")]
pub struct InvalidConfiguration;

const MAX_PROPERTIES: usize = 64;
const MAX_DESCRIPTION_BYTES: usize = 16_384;
const MAX_CONFIGURATION_BYTES: usize = 32_768;

/// A reusable default using the task creation property's existing value contract.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PropertyDefault {
    /// Definition that receives the default.
    pub property_id: Uuid,
    /// Default value; absence from the configuration leaves the field blank.
    pub value: SetPropertyValue,
}

// Preserve the existing schema identity and documentation for deployed clients.
/// Selected fields, optional task title and sharing defaults, and description Markdown.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = TaskTemplateConfiguration)]
pub struct EntityTemplateConfiguration {
    /// Default task title, separate from the template name; absence leaves the task untitled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Default task sharing, independent of template ownership; absence preserves the current choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_with_team: Option<bool>,
    /// Relative calendar-day defaults; omission retains legacy absolute property values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dates: Option<TemplateDates>,
    /// Visible definition IDs, including fields without a default value.
    pub property_ids: Vec<Uuid>,
    /// Defaults for selected fields only.
    #[serde(default)]
    pub defaults: Vec<PropertyDefault>,
    /// Markdown inserted only when the current description is blank.
    pub description_markdown: String,
}

impl EntityTemplateConfiguration {
    /// Validate bounded property defaults, description, and date configuration.
    pub fn validate(&mut self) -> Result<(), InvalidConfiguration> {
        if self.property_ids.len() > MAX_PROPERTIES
            || self.defaults.len() > MAX_PROPERTIES
            || self.description_markdown.len() > MAX_DESCRIPTION_BYTES
            || self.dates.as_ref().is_some_and(|dates| !dates.is_valid())
        {
            return Err(InvalidConfiguration);
        }
        let mut ids = HashSet::new();
        self.property_ids.retain(|id| ids.insert(*id));
        let mut defaults = HashSet::new();
        if self
            .defaults
            .iter()
            .any(|item| !ids.contains(&item.property_id) || !defaults.insert(item.property_id))
            || serde_json::to_vec(self)
                .map_err(|_| InvalidConfiguration)?
                .len()
                > MAX_CONFIGURATION_BYTES
        {
            return Err(InvalidConfiguration);
        }
        Ok(())
    }
}
