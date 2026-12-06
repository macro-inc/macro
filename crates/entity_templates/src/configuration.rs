//! Shared field defaults for templates that create Macro entities.

use crate::dates::TemplateDates;
use bot_id::BotIdStr;
use models_properties::EntityType;
use models_properties::api::SetPropertyValue;
use models_properties::shared::EntityReference;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use system_properties::SystemPropertyKey;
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
    /// Move in-app agents out of a legacy Assignees default; see
    /// [`move_agents_out_of_assignees`].
    pub fn move_agents_out_of_assignees(&mut self) {
        move_agents_out_of_assignees(&mut self.property_ids, &mut self.defaults);
    }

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

/// Split a legacy Assignees value that names in-app agents (`bot|` users):
/// its people, or `None` when none are left, and an Agent value naming its
/// first agent (the field holds one; others are dropped). `None` when the
/// value names no agent.
pub fn split_agents_from_assignees(
    value: &SetPropertyValue,
) -> Option<(Option<SetPropertyValue>, SetPropertyValue)> {
    let references = match value {
        SetPropertyValue::MultiEntityReference { references } => references.as_slice(),
        SetPropertyValue::EntityReference { reference } => std::slice::from_ref(reference),
        _ => return None,
    };
    let (agents, people): (Vec<_>, Vec<_>) = references
        .iter()
        .cloned()
        .partition(|reference| BotIdStr::parse_from_str(&reference.entity_id).is_ok());
    let agent = agents.into_iter().next()?;
    let people = (!people.is_empty())
        .then_some(SetPropertyValue::MultiEntityReference { references: people });
    let agent = SetPropertyValue::EntityReference {
        reference: EntityReference {
            entity_id: agent.entity_id,
            entity_type: EntityType::User,
            specific_message_id: None,
        },
    };
    Some((people, agent))
}

/// Bring defaults saved before the Agent field up to date when they are read:
/// in-app agents once sat in Assignees, which now refuses them. The first
/// agent becomes the Agent default unless one is already set
/// ([`split_agents_from_assignees`]) and Assignees keeps only its people, or
/// goes when none are left. New writes are still validated as they come; this
/// only keeps stored templates usable.
pub fn move_agents_out_of_assignees(
    property_ids: &mut Vec<Uuid>,
    defaults: &mut Vec<PropertyDefault>,
) {
    let Some(index) = defaults
        .iter()
        .position(|default| default.property_id == SystemPropertyKey::ASSIGNEES_UUID)
    else {
        return;
    };
    let Some((people, agent)) = split_agents_from_assignees(&defaults[index].value) else {
        return;
    };
    match people {
        Some(people) => defaults[index].value = people,
        None => {
            defaults.remove(index);
        }
    }
    let has_agent = defaults
        .iter()
        .any(|default| default.property_id == SystemPropertyKey::AGENT_UUID);
    let shown = property_ids.contains(&SystemPropertyKey::AGENT_UUID);
    // A template already at the field limit loses the agent rather than
    // failing to save again.
    if has_agent || (!shown && property_ids.len() >= MAX_PROPERTIES) {
        return;
    }
    if !shown {
        property_ids.push(SystemPropertyKey::AGENT_UUID);
    }
    defaults.push(PropertyDefault {
        property_id: SystemPropertyKey::AGENT_UUID,
        value: agent,
    });
}
