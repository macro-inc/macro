//! GetEntityProperties tool for reading properties attached to an entity.

use ai_toolset::{AsyncTool, RequestContext, ServiceContext, ToolCallError, ToolResult};
use ai_toolset::{ToolAnnotated, ToolAnnotations};
use async_trait::async_trait;
use entity_access_core::models::ViewAccessLevel;
use entity_access_core::ports::EntityAccessService;
use properties_core::model::{EntityPropertyInfo, PropertyOptionInfo};
use properties_core::service::PropertiesService;
use properties_types::PropertyOwner;
use properties_types::service::property_option::PropertyOptionValue;
use properties_types::service::property_value::PropertyValue;
use properties_types::service::tag_sets::TagScope;
use properties_types::{DataType, EntityType};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::PropertiesToolContext;

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolEntityType {
    Document,
    Task,
    Initiative,
    Project,
    // Listing and search tools report email threads as `email`. A doc comment
    // here would turn the schema enum into a named type, so this stays a plain
    // comment.
    #[serde(alias = "email", alias = "email_thread")]
    Thread,
    Channel,
    Call,
    User,
    Company,
    Contact,
}

impl From<ToolEntityType> for EntityType {
    fn from(t: ToolEntityType) -> Self {
        match t {
            ToolEntityType::Document => EntityType::Document,
            ToolEntityType::Task => EntityType::Task,
            ToolEntityType::Initiative => EntityType::Initiative,
            ToolEntityType::Project => EntityType::Project,
            ToolEntityType::Thread => EntityType::Thread,
            ToolEntityType::Channel => EntityType::Channel,
            ToolEntityType::Call => EntityType::CallRecord,
            ToolEntityType::User => EntityType::User,
            ToolEntityType::Company => EntityType::Company,
            ToolEntityType::Contact => EntityType::Contact,
        }
    }
}

/// Canonical entity type accepted when an AI tool targets an entity's properties.
/// Tasks are targeted as `document`; email threads (type `email` in ListEntities
/// and search results) are targeted as `thread`.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolPropertyTargetEntityType {
    Document,
    Initiative,
    Project,
    // Listing and search tools report email threads as `email`. A doc comment
    // here would turn the schema enum into a named type, so this stays a plain
    // comment.
    #[serde(alias = "email", alias = "email_thread")]
    Thread,
    Channel,
    Call,
    User,
    Company,
    Contact,
}

impl From<ToolPropertyTargetEntityType> for entity_kind::EntityType {
    fn from(value: ToolPropertyTargetEntityType) -> Self {
        match value {
            ToolPropertyTargetEntityType::Document => Self::Document,
            ToolPropertyTargetEntityType::Initiative => Self::Initiative,
            ToolPropertyTargetEntityType::Project => Self::Project,
            ToolPropertyTargetEntityType::Thread => Self::EmailThread,
            ToolPropertyTargetEntityType::Channel => Self::Channel,
            ToolPropertyTargetEntityType::Call => Self::Call,
            ToolPropertyTargetEntityType::User => Self::User,
            ToolPropertyTargetEntityType::Company => Self::CrmCompany,
            ToolPropertyTargetEntityType::Contact => Self::CrmContact,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(
    title = "GetEntityProperties",
    description = "Get all properties attached to an entity (document, project, CRM company, etc.). Tasks are targeted as entity_type=document. Returns property definitions with their current values and available options for select-type properties. Select and tag values also come back resolved as human-readable labels in currentValueLabels. Tags are properties with dataType \"tag\"; only properties whose definitions the user can read (their own, their team's, and system fields) are returned. Use ListTags to see every tag available to the user, and SetEntityProperty with the tag definition id and add_option_ids/remove_option_ids to apply or remove tags. For task documents, system properties (Assignees, Status, Priority, Due Date, etc.) are always present — you can update them directly with SetEntityProperty using well-known IDs without calling this first. Start Date and Project appear only once set. For CRM companies (entity_type=company, entity_id=the company UUID) and contacts (entity_type=contact), this returns custom properties; legacy company deal fields (system Stage, Owner, Revenue and team single-select Deal Stage) are omitted on companies and remain frozen (do not try to set them). Deals live on pipeline entries (FindPipelineEntries)."
)]
pub struct GetEntityProperties {
    #[schemars(description = "The ID of the entity to get properties for.")]
    pub entity_id: String,

    #[schemars(
        description = "The type of entity. Use initiative for Projects in Tasks, and project for folders."
    )]
    pub entity_type: ToolPropertyTargetEntityType,
}

/// A property option in the tool response.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolPropertyOption {
    /// The option ID to use when setting select values.
    pub id: Uuid,
    /// Display order.
    pub display_order: i32,
    /// The display value of this option.
    pub display_value: String,
}

/// A single property in the tool response.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolPropertyItem {
    /// The property definition ID. Use this when calling SetEntityProperty.
    pub property_definition_id: Uuid,
    /// Human-readable name of the property.
    pub display_name: String,
    /// The data type (boolean, date, number, string, select_number, select_string, tag, entity, link).
    pub data_type: String,
    /// Whether this property supports multiple values.
    pub is_multi_select: bool,
    /// Whether this is a system-defined property.
    pub is_system: bool,
    /// The current value, if set.
    pub current_value: Option<serde_json::Value>,
    /// The current value's option ids resolved to human-readable labels, for
    /// select and tag properties with a value set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_value_labels: Option<Vec<String>>,
    /// For tag properties, whether this is the user's personal set or a team set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<TagScope>,
    /// Available options for select-type properties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<ToolPropertyOption>,
}

/// Response from the GetEntityProperties tool.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetEntityPropertiesResponse {
    /// The properties attached to the entity.
    pub properties: Vec<ToolPropertyItem>,
    /// Human-readable summary.
    pub summary: String,
}

impl ToolAnnotated for GetEntityProperties {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Read entity properties");
}

#[async_trait]
impl<T, A> AsyncTool<PropertiesToolContext<T, A>> for GetEntityProperties
where
    T: PropertiesService,
    A: EntityAccessService,
{
    type Output = GetEntityPropertiesResponse;

    #[tracing::instrument(skip_all, fields(user_id=?request_context.user_id, entity_id=%self.entity_id), err)]
    async fn call(
        &self,
        service_context: ServiceContext<PropertiesToolContext<T, A>>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        tracing::info!(params=?self, "Get entity properties");

        let entity_type = entity_kind::EntityType::from(self.entity_type);

        // A merged company's or contact's old id names the record it was
        // merged into.
        let entity_id = service_context
            .entity_access_service
            .current_entity_id(&self.entity_id, entity_type)
            .await
            .map_err(|e| ToolCallError {
                description: "You do not have access to this entity".to_string(),
                internal_error: e.into(),
            })?;
        // Prove the requesting user can view the entity before reading anything.
        let entity_access_receipt = service_context
            .entity_access_service
            .generate_entity_access_receipt::<ViewAccessLevel>(
                &request_context.user_id,
                None,
                &entity_id,
                entity_type,
            )
            .await
            .map_err(|e| ToolCallError {
                description: "You do not have access to this entity".to_string(),
                internal_error: e.into(),
            })?;
        let props = service_context
            .service
            .get_entity_properties(&entity_access_receipt)
            .await
            .map_err(|e| ToolCallError {
                description: format!("Failed to get entity properties: {e}"),
                internal_error: e.into(),
            })?;

        let properties: Vec<ToolPropertyItem> = props.into_iter().map(to_tool_property).collect();

        let summary = if properties.is_empty() {
            "No properties attached to this entity.".to_string()
        } else {
            let set_count = properties
                .iter()
                .filter(|p| p.current_value.is_some())
                .count();
            format!(
                "Found {} propert{} ({} with values set).",
                properties.len(),
                if properties.len() == 1 { "y" } else { "ies" },
                set_count,
            )
        };

        Ok(GetEntityPropertiesResponse {
            properties,
            summary,
        })
    }
}

fn to_tool_property(info: EntityPropertyInfo) -> ToolPropertyItem {
    let data_type = match info.data_type {
        DataType::Boolean => "boolean",
        DataType::Date => "date",
        DataType::DateRange => "date_range",
        DataType::Number => "number",
        DataType::String => "string",
        DataType::SelectNumber => "select_number",
        DataType::SelectString => "select_string",
        DataType::Tag => "tag",
        DataType::Entity => "entity",
        DataType::Link => "link",
    }
    .to_string();

    let current_value_labels = info.value.as_ref().and_then(|v| match v {
        PropertyValue::SelectOption(option_ids) => Some(
            option_ids
                .iter()
                .filter_map(|id| {
                    info.options
                        .iter()
                        .find(|o| o.id == *id)
                        .map(|o| match &o.value {
                            PropertyOptionValue::String(s) => s.clone(),
                            PropertyOptionValue::Number(n) => n.to_string(),
                        })
                })
                .collect(),
        ),
        _ => None,
    });

    let scope = (info.data_type == DataType::Tag)
        .then_some(match info.owner {
            PropertyOwner::User { .. } => Some(TagScope::Personal),
            PropertyOwner::Team { .. } => Some(TagScope::Team),
            PropertyOwner::Database { .. } | PropertyOwner::System => None,
        })
        .flatten();

    let current_value = info.value.map(|v| property_value_to_json(&v));

    let options = info.options.into_iter().map(to_tool_option).collect();

    ToolPropertyItem {
        property_definition_id: info.property_definition_id,
        display_name: info.display_name,
        data_type,
        is_multi_select: info.is_multi_select,
        is_system: info.is_system,
        current_value,
        current_value_labels,
        scope,
        options,
    }
}

fn property_value_to_json(value: &PropertyValue) -> serde_json::Value {
    // Serialize the PropertyValue directly - it has good serde representation
    serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
}

fn to_tool_option(opt: PropertyOptionInfo) -> ToolPropertyOption {
    let display_value = match &opt.value {
        PropertyOptionValue::String(s) => s.clone(),
        PropertyOptionValue::Number(n) => n.to_string(),
    };

    ToolPropertyOption {
        id: opt.id,
        display_order: opt.display_order,
        display_value,
    }
}
