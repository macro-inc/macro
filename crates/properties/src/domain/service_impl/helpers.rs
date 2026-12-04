//! Helper functions for property service implementation.

use entity_access::domain::models::EntityAccessAuth;
use models_properties::service::entity_property_with_definition::EntityPropertyWithDefinition;
use models_properties::service::property_definition::PropertyDefinition;
use models_properties::service::property_value::PropertyValue;
use models_properties::{DataType, EntityType, PropertyOwner};

use crate::domain::error::PropertiesErr;
use system_properties::{CRM_TEAM_STAGE_DEFINITION_NAME, SystemPropertyKey};
use uuid::Uuid;

/// Whether a tag-typed property with the given owner is visible to the caller.
/// A user-owned tag set (personal labels) is visible only to its owner, so
/// personal tags stay private even on a shared entity. Team- and system-owned
/// tags are the shared vocabulary and are always visible. Internal (machine)
/// callers see everything.
fn tag_visible_to(owner: &PropertyOwner, auth: &EntityAccessAuth) -> bool {
    match owner {
        PropertyOwner::User { user_id } => match auth {
            EntityAccessAuth::Authenticated(caller) => user_id == caller.as_ref(),
            EntityAccessAuth::Bot(_) => false,
            EntityAccessAuth::Unauthenticated => false,
            EntityAccessAuth::Internal => true,
        },
        // Database columns are visible to whoever can see the row they sit on.
        PropertyOwner::Team { .. } | PropertyOwner::Database { .. } | PropertyOwner::System => true,
    }
}

/// Drops tag-typed properties the caller may not see. Non-tag properties are
/// unaffected.
pub fn retain_caller_visible_tags(
    properties: &mut Vec<EntityPropertyWithDefinition>,
    auth: &EntityAccessAuth,
) {
    properties.retain(|property| {
        property.definition.data_type != DataType::Tag
            || tag_visible_to(&property.definition.owner, auth)
    });
}

/// Extract option IDs from a PropertyValue.
pub fn extract_option_ids_from_property_value(value: &Option<PropertyValue>) -> Vec<Uuid> {
    match value {
        Some(PropertyValue::SelectOption(ids)) => ids.clone(),
        _ => Vec::new(),
    }
}

/// Refuse a value write of a property no caller sets: Time logged is the sum
/// of the task's time entries, and only time tracking writes it.
pub fn reject_derived_property(property_id: Uuid) -> Result<(), PropertiesErr> {
    if property_id == SystemPropertyKey::TIME_LOGGED_UUID {
        return Err(PropertiesErr::Validation(
            "Time logged is the sum of the task's time entries; log time on the task instead"
                .to_string(),
        ));
    }
    Ok(())
}

/// Whether `property_id` is a company's own Stage, Owner or Revenue.
pub fn is_system_company_deal_field(property_id: Uuid) -> bool {
    SystemPropertyKey::COMPANY_DEAL_FIELD_UUIDS.contains(&property_id)
}

/// Whether a definition is the team "Deal Stage" customized teams' companies
/// hold their Stage on: team-owned, single-select text, as the copy into
/// pipelines reads it. A team's own "Deal Stage" of another type is not it.
pub fn is_team_deal_stage(
    owner: &PropertyOwner,
    display_name: &str,
    data_type: DataType,
    is_multi_select: bool,
) -> bool {
    matches!(owner, PropertyOwner::Team { .. })
        && display_name == CRM_TEAM_STAGE_DEFINITION_NAME
        && data_type == DataType::SelectString
        && !is_multi_select
}

/// Whether a definition is one companies held their own deal on: the system
/// Stage, Owner or Revenue, or the team "Deal Stage" ([`is_team_deal_stage`]).
/// Deals live on the companies' pipeline entries: these are neither listed,
/// read nor written, and the values companies still hold stay unchanged until
/// their copy into pipelines is verified, and are deleted only then.
pub fn is_company_deal_definition(
    id: Uuid,
    owner: &PropertyOwner,
    display_name: &str,
    data_type: DataType,
    is_multi_select: bool,
) -> bool {
    is_system_company_deal_field(id)
        || is_team_deal_stage(owner, display_name, data_type, is_multi_select)
}

/// Whether `definition` is an [`is_company_deal_definition`] definition.
pub fn is_company_deal_property(definition: &PropertyDefinition) -> bool {
    is_company_deal_definition(
        definition.id,
        &definition.owner,
        &definition.display_name,
        definition.data_type,
        definition.is_multi_select,
    )
}

/// Drop the values of [`is_company_deal_definition`] definitions from a read.
pub fn retain_non_deal_properties(properties: &mut Vec<EntityPropertyWithDefinition>) {
    properties.retain(|property| !is_company_deal_property(&property.definition));
}

/// Refuse a value write of an [`is_company_deal_definition`] definition.
pub fn reject_company_deal_field(definition: &PropertyDefinition) -> Result<(), PropertiesErr> {
    if is_company_deal_property(definition) {
        return Err(PropertiesErr::Validation(
            "A company's deal stage, owner and revenue live on its pipeline entries; edit them there"
                .to_string(),
        ));
    }
    Ok(())
}

/// Check if a property can be attached to the given entity type.
pub fn is_property_applicable_to(property_id: Uuid, entity_type: EntityType) -> bool {
    // Task-only properties: hierarchy, dependencies, Project and Time logged
    if property_id == SystemPropertyKey::PARENT_TASK_UUID
        || property_id == SystemPropertyKey::SUBTASKS_UUID
        || property_id == SystemPropertyKey::DEPENDS_ON_UUID
        || property_id == SystemPropertyKey::BLOCKING_UUID
        || property_id == SystemPropertyKey::PROJECT_UUID
        || property_id == SystemPropertyKey::TIME_LOGGED_UUID
    {
        return entity_type == EntityType::Task;
    }

    // A company's own Stage, Owner and Revenue: deals live on pipeline
    // entries now, and nothing else ever held them.
    if is_system_company_deal_field(property_id) {
        return false;
    }

    true
}
