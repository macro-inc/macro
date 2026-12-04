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
    property_id == SystemPropertyKey::STAGE_UUID
        || property_id == SystemPropertyKey::COMPANY_OWNER_UUID
        || property_id == SystemPropertyKey::REVENUE_UUID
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

/// Refuse a value write of a company's own deal Stage, Owner or Revenue, or
/// of a team's "Deal Stage" ([`is_team_deal_stage`]). Deals live on the
/// company's pipeline entries; the values companies still hold stay
/// unchanged until their copy into pipelines is verified, and are deleted
/// only then.
pub fn reject_company_deal_field(definition: &PropertyDefinition) -> Result<(), PropertiesErr> {
    let team_stage = is_team_deal_stage(
        &definition.owner,
        &definition.display_name,
        definition.data_type,
        definition.is_multi_select,
    );
    if is_system_company_deal_field(definition.id) || team_stage {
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

    // CRM-company-only properties: Stage, Owner, Revenue
    if is_system_company_deal_field(property_id) {
        return entity_type == EntityType::Company;
    }

    true
}
