//! SetEntityProperty tool for updating property values on entities.

use ai_toolset::{AsyncTool, RequestContext, ServiceContext, ToolCallError, ToolResult};
use ai_toolset::{ToolAnnotated, ToolAnnotations};
use async_trait::async_trait;
use chrono::{DateTime, FixedOffset, NaiveTime, Utc};
use entity_access_core::models::{BotAccessScope, EditAccessLevel, ViewAccessLevel};
use entity_access_core::ports::EntityAccessService;
use properties_core::service::PropertiesService;
use properties_types::EntityType;
use properties_types::api::requests::SetPropertyValue;
use properties_types::shared::{DateRange, EndsBeforeStart, EntityReference};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;

use super::PropertiesToolContext;
use super::get_entity_properties::{ToolEntityType, ToolPropertyTargetEntityType};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolEntityRef {
    pub entity_type: ToolEntityType,
    pub entity_id: String,
}

/// A date range as the tool takes it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ToolDateRange {
    /// Where the range starts.
    pub start: DateTime<Utc>,
    /// Where the range ends; not before the start.
    pub end: DateTime<Utc>,
}

/// How to determine which value field is active, based on the property data type from
/// GetEntityProperties. The AI must set the matching field:
///  - boolean → boolean_value
///  - date → date_value
///  - date_range → date_range_value
///  - number → number_value
///  - string → string_value
///  - select_string/select_number (single) → option_id
///  - select_string/select_number (multi) → option_ids
///  - entity (single) → entity_ref
///  - entity (multi) → entity_refs
///  - link (single) → link_url
///  - link (multi) → link_urls
#[derive(Debug, Deserialize, JsonSchema)]
#[schemars(
    title = "SetEntityProperty",
    description = "Set or update a property value on an entity. Tasks are targeted as entity_type='document'. Projects in the Tasks UI are entity_type='initiative'; entity_type='project' still means a folder. Initiatives share the Assignees, Status, Priority, Start Date and Due Date definitions below and their clearing behavior. Project Status accepts only Not Started (00000001-0000-0000-0002-000000000001), In Progress (...0002), and Completed (...0004); In Review and Canceled are task-only options. Provide the property_definition_id and exactly one value field matching the property's data type.

For Blocked by and Blocking task dependencies, use add_entity_ids / remove_entity_ids to apply only those changes atomically. Do not send entity_refs unless replacing every relationship explicitly.

For multi-select properties — including tags — prefer add_option_ids / remove_option_ids over option_ids: they add or remove just those options atomically, composing with concurrent edits. option_ids replaces the entire value, so a stale read can silently drop options someone else just added; only use it when the user asks to set the value to exactly a given list. To apply a tag, pass the tag set's property_definition_id and the tag's option id (both from ListTags) in add_option_ids; to remove a tag, use remove_option_ids.

Tasks always have these system properties (use these property_definition_id values directly):
- Assignees (00000001-0000-0000-0000-000000000001): entity type, multi-select. Use entity_refs with entity_type='user' and entity_id='macro|person@example.com' for people or 'bot|<agent UUID>' for agents. A task or project holds at most one agent, and only one the user can use (their own, their team's, or a built-in one); a second agent or anyone else's is refused, while replacing the agent in one write is allowed. Adding an agent starts it working on its own straight away, on the assigning user's AI allowance, replying in the task discussion; removing or replacing it never stops a session already running. Assign an agent only when asked.
- Status (00000001-0000-0000-0000-000000000002): select_string, single. Options: Backlog (...0006), Not Started (00000001-0000-0000-0002-000000000001), In Progress (...0002), In Review (...0003), Completed (...0004), Canceled (...0005), Duplicate (...0007); a task stores its own catalog's matching option.
- Priority (00000001-0000-0000-0000-000000000003): select_string, single. Options: Low (...0001), Medium (...0002), High (...0003), Urgent (...0004). Option IDs: 00000001-0000-0000-0003-0000000000XX.
- Due Date (00000001-0000-0000-0000-000000000004): date, single. Use date_value with ISO 8601, and date_has_time true when the user gave a time of day (see date_has_time for the time zone).
- Start Date (00000001-0000-0000-0000-000000000015): date, single, optional (absent until set). When work on the task begins; Due Date ends the range. Use date_value with ISO 8601, and date_has_time true when the user gave a time of day (see date_has_time for the time zone). The start never lands after the due date: a start set after it is saved as the due date, and a Due Date set before the start moves the start to it. When changing both dates, set the Due Date first.
- Parent Task (00000001-0000-0000-0000-000000000005): entity, single. Use entity_ref with entity_type='task'.
- Subtasks (00000001-0000-0000-0000-000000000006): entity, multi. Use entity_refs with entity_type='task'.
- Story Points (00000001-0000-0000-0000-000000000009): number, single. Use number_value.
- Blocked by (00000001-0000-0000-0000-000000000007) and Blocking (00000001-0000-0000-0000-000000000017): entity, multi. Use add_entity_ids / remove_entity_ids for task IDs; entity_refs explicitly replaces every link. A link requires edit access to the blocked task and view access to newly added blockers. Removing Blocked by needs only edit access to the blocked task; Blocking edits require edit access to changed dependents. Links grant no access.
- Time logged (00000001-0000-0000-0000-000000000016) is the sum of the task's time entries in minutes, absent until time is logged, and cannot be set here: log time with LogTime.

A task can belong to one project:
- Project (00000001-0000-0000-0000-000000000014): entity, single. Use entity_ref with entity_type='initiative' and the project UUID; send no value field to remove the task from its project. Setting it requires edit access to the task and the project. A task joining a project that has an agent is given that agent only if it has no agent of its own; it keeps its own. Changing a project's Assignees never changes the tasks already in it.

CRM companies (entity_type='company', entity_id=the company UUID) and contacts (entity_type='contact', entity_id=the contact UUID) take the team's custom properties (a phone number, ...). Legacy company deal fields (system Stage, Owner, Revenue and team single-select Deal Stage) are omitted from company reads and remain frozen; do not try to set them. Any member of the owning team can edit those of visible records; hidden records remain admin/owner-only. A company's deals (stage, owner, revenue) live on its pipeline entries: change them with UpdatePipelineEntries. A person's LinkedIn profile and role are the contact's own fields, not properties.

Any entity (task, document, call, ...) can be associated with CRM records through these system properties:
- Companies (00000001-0000-0000-0000-00000000000c): entity, multi. Use entity_refs with entity_type='company' and the company UUID.
- Contacts (00000001-0000-0000-0000-000000000013): entity, multi. Use entity_refs with entity_type='contact' and the contact UUID.

For non-system or custom properties, call GetEntityProperties first to discover property_definition_id values and options."
)]
#[serde(rename_all = "snake_case")]
pub struct SetEntityProperty {
    #[schemars(description = "The ID of the entity to update.")]
    pub entity_id: String,

    #[schemars(description = "The type of entity.")]
    pub entity_type: ToolPropertyTargetEntityType,

    #[schemars(
        description = "The property definition ID. Get this from GetEntityProperties results."
    )]
    pub property_definition_id: Uuid,

    #[schemars(description = "For boolean properties.")]
    #[serde(default)]
    pub boolean_value: Option<bool>,

    #[schemars(
        description = "For date properties (ISO 8601 date-time). A whole day is midnight of that date in the user's time zone, such as 2026-12-05T00:00:00-08:00 for December 5 in Los Angeles."
    )]
    #[serde(default)]
    pub date_value: Option<DateTime<FixedOffset>>,

    #[schemars(
        description = "For date properties: true when date_value is a time of day the user asked for (an exact moment, such as 3 PM). Leave it out for a whole day. A time of day is in the user's time zone, the zone current_time names, unless the user names another: write date_value with that zone's UTC offset on that date, which daylight saving time can make different from today's (\"3 PM\" on a winter day in New York is 15:00:00-05:00). When current_time says the user's time zone is unknown, it is in UTC: say in your reply which time zone you used."
    )]
    #[serde(default)]
    pub date_has_time: Option<bool>,

    #[schemars(
        description = "For date_range properties: the start and end (ISO 8601 date-times); the end may not come before the start."
    )]
    #[serde(default)]
    pub date_range_value: Option<ToolDateRange>,

    #[schemars(description = "For number properties.")]
    #[serde(default)]
    pub number_value: Option<f64>,

    #[schemars(description = "For string properties.")]
    #[serde(default)]
    pub string_value: Option<String>,

    #[schemars(
        description = "For single-select properties. The option UUID from available options."
    )]
    #[serde(default)]
    pub option_id: Option<Uuid>,

    #[schemars(
        description = "For multi-select properties. Replaces the entire value with these option UUIDs — prefer add_option_ids / remove_option_ids for adding or removing specific options."
    )]
    #[serde(default)]
    pub option_ids: Option<Vec<Uuid>>,

    #[schemars(
        description = "For multi-select properties (including tags): add these options to the current value atomically without touching other options. Cannot be combined with other value fields."
    )]
    #[serde(default)]
    pub add_option_ids: Option<Vec<Uuid>>,

    #[schemars(
        description = "For multi-select properties (including tags): remove these options from the current value atomically without touching other options. Removing an absent option is a no-op. Cannot be combined with other value fields."
    )]
    #[serde(default)]
    pub remove_option_ids: Option<Vec<Uuid>>,

    #[schemars(description = "For single entity reference properties.")]
    #[serde(default)]
    pub entity_ref: Option<ToolEntityRef>,

    #[schemars(description = "For multi entity reference properties.")]
    #[serde(default)]
    pub entity_refs: Option<Vec<ToolEntityRef>>,

    #[schemars(
        description = "For task Blocked by / Blocking: add these task IDs without replacing existing links. Cannot be combined with value fields or option deltas."
    )]
    #[serde(default)]
    pub add_entity_ids: Option<Vec<Uuid>>,

    #[schemars(
        description = "For task Blocked by / Blocking: remove these task IDs without replacing other links. Cannot be combined with value fields or option deltas."
    )]
    #[serde(default)]
    pub remove_entity_ids: Option<Vec<Uuid>>,

    #[schemars(description = "For single link properties.")]
    #[serde(default)]
    pub link_url: Option<String>,

    #[schemars(description = "For multi link properties.")]
    #[serde(default)]
    pub link_urls: Option<Vec<String>>,
}

/// A whole day as the rollout stores it: 00:00 UTC of the date as written.
fn stored_day(value: DateTime<FixedOffset>) -> DateTime<Utc> {
    value.date_naive().and_time(NaiveTime::MIN).and_utc()
}

impl SetEntityProperty {
    /// Whether the whole-day dates rollout changes what this call stores: a
    /// date without a time written anywhere but at 00:00 UTC of its date.
    pub(super) fn whole_day_needs_rollout(&self) -> bool {
        match self.date_value {
            Some(v) if !self.date_has_time.unwrap_or(false) => {
                stored_day(v) != v.with_timezone(&Utc)
            }
            _ => false,
        }
    }

    /// The value to set, `None` to clear it, or why the value is invalid.
    /// With `whole_days`, a date without a time is stored at 00:00 UTC of the
    /// date as written, whatever offset it was written with.
    pub(super) fn to_set_property_value(
        &self,
        whole_days: bool,
    ) -> Result<Option<SetPropertyValue>, EndsBeforeStart> {
        if let Some(v) = self.boolean_value {
            return Ok(Some(SetPropertyValue::Boolean { value: v }));
        }
        if let Some(v) = self.date_value {
            let has_time = self.date_has_time.unwrap_or(false);
            let value = if whole_days && !has_time {
                stored_day(v)
            } else {
                v.with_timezone(&Utc)
            };
            return Ok(Some(SetPropertyValue::Date {
                value,
                has_time,
                time_zone: None,
            }));
        }
        if let Some(v) = &self.date_range_value {
            return Ok(Some(SetPropertyValue::DateRange {
                value: DateRange::new(v.start, v.end)?,
            }));
        }
        if let Some(v) = self.number_value {
            return Ok(Some(SetPropertyValue::Number { value: v }));
        }
        if let Some(v) = &self.string_value {
            return Ok(Some(SetPropertyValue::String { value: v.clone() }));
        }
        if let Some(v) = self.option_id {
            return Ok(Some(SetPropertyValue::SelectOption { option_id: v }));
        }
        if let Some(v) = &self.option_ids {
            return Ok(Some(SetPropertyValue::MultiSelectOption {
                option_ids: v.clone(),
            }));
        }
        if let Some(v) = &self.entity_ref {
            return Ok(Some(SetPropertyValue::EntityReference {
                reference: EntityReference {
                    entity_type: EntityType::from(v.entity_type),
                    entity_id: v.entity_id.clone(),
                    specific_message_id: None,
                },
            }));
        }
        if let Some(v) = &self.entity_refs {
            return Ok(Some(SetPropertyValue::MultiEntityReference {
                references: v
                    .iter()
                    .map(|r| EntityReference {
                        entity_type: EntityType::from(r.entity_type),
                        entity_id: r.entity_id.clone(),
                        specific_message_id: None,
                    })
                    .collect(),
            }));
        }
        if let Some(v) = &self.link_url {
            return Ok(Some(SetPropertyValue::Link { url: v.clone() }));
        }
        if let Some(v) = &self.link_urls {
            return Ok(Some(SetPropertyValue::MultiLink { urls: v.clone() }));
        }
        Ok(None)
    }
}

/// Response from the SetEntityProperty tool.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetEntityPropertyResponse {
    pub success: bool,
    pub message: String,
}

impl ToolAnnotated for SetEntityProperty {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::destructive("Set entity property");
}

#[async_trait]
impl<T, A> AsyncTool<PropertiesToolContext<T, A>> for SetEntityProperty
where
    T: PropertiesService,
    A: EntityAccessService,
{
    type Output = SetEntityPropertyResponse;

    #[tracing::instrument(
        skip_all,
        fields(
            user_id=?request_context.user_id,
            entity_id=%self.entity_id,
            property_definition_id=%self.property_definition_id
        ),
        err
    )]
    async fn call(
        &self,
        service_context: ServiceContext<PropertiesToolContext<T, A>>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        tracing::info!("Set entity property");

        let entity_type = entity_kind::EntityType::from(self.entity_type);
        let whole_days = self.whole_day_needs_rollout()
            && service_context
                .whole_days
                .enabled_for(&request_context.user_id)
                .await;
        let set_value = self
            .to_set_property_value(whole_days)
            .map_err(|e| ToolCallError {
                description: e.to_string(),
                internal_error: e.into(),
            })?;

        // A merged company's or contact's old id names the record it was
        // merged into.
        let entity_id = service_context
            .entity_access_service
            .current_entity_id(&self.entity_id, entity_type)
            .await
            .map_err(|e| ToolCallError {
                description: "You do not have edit access to this entity".to_string(),
                internal_error: e.into(),
            })?;
        let dependency_delta = if self.add_entity_ids.is_some() || self.remove_entity_ids.is_some()
        {
            if set_value.is_some()
                || self.add_option_ids.is_some()
                || self.remove_option_ids.is_some()
            {
                return Err(ToolCallError {
                    description: "Dependency deltas cannot be combined with value or option fields"
                        .into(),
                    internal_error: anyhow::anyhow!("dependency delta combined with another field"),
                });
            }
            Some(properties_core::model::TaskDependencyDelta {
                add_ids: self.add_entity_ids.clone().unwrap_or_default(),
                remove_ids: self.remove_entity_ids.clone().unwrap_or_default(),
            })
        } else {
            None
        };
        if self.property_definition_id == SystemPropertyKey::BLOCKING_UUID
            && self
                .add_option_ids
                .as_deref()
                .unwrap_or_default()
                .is_empty()
            && self
                .remove_option_ids
                .as_deref()
                .unwrap_or_default()
                .is_empty()
        {
            let access = service_context
                .entity_access_service
                .generate_bot_entity_access_receipt::<ViewAccessLevel>(
                    service_context.actor,
                    BotAccessScope::user(request_context.user_id.clone()),
                    &entity_id,
                    entity_type,
                )
                .await
                .map_err(|error| ToolCallError {
                    description: "You do not have view access to this task".to_string(),
                    internal_error: error.into(),
                })?;
            let result = if let Some(delta) = dependency_delta {
                service_context
                    .service
                    .apply_task_dependency_delta(
                        &access,
                        None,
                        self.property_definition_id,
                        delta,
                        None,
                    )
                    .await
                    .map(|_| ())
            } else {
                service_context
                    .service
                    .set_task_blocking_with_effects(&access, set_value, None)
                    .await
                    .map(|_| ())
            };
            result.map_err(|error| ToolCallError {
                description: format!("Failed to set property: {error}"),
                internal_error: error.into(),
            })?;
            return Ok(SetEntityPropertyResponse {
                success: true,
                message: "Property updated successfully.".to_string(),
            });
        }
        // Prove the requesting user can edit the entity before writing anything.
        let entity_access_receipt = service_context
            .entity_access_service
            .generate_bot_entity_access_receipt::<EditAccessLevel>(
                service_context.actor,
                BotAccessScope::user(request_context.user_id.clone()),
                &entity_id,
                entity_type,
            )
            .await
            .map_err(|e| ToolCallError {
                description: "You do not have edit access to this entity".to_string(),
                internal_error: e.into(),
            })?;
        if let Some(delta) = dependency_delta {
            let view = entity_access_receipt
                .clone()
                .try_into_requirement::<ViewAccessLevel>()
                .map_err(|error| ToolCallError {
                    description: "No view access".into(),
                    internal_error: error.into(),
                })?;
            service_context
                .service
                .apply_task_dependency_delta(
                    &view,
                    Some(&entity_access_receipt),
                    self.property_definition_id,
                    delta,
                    None,
                )
                .await
                .map_err(|error| ToolCallError {
                    description: format!("Failed to set property: {error}"),
                    internal_error: error.into(),
                })?;
            return Ok(SetEntityPropertyResponse {
                success: true,
                message: "Property updated successfully.".into(),
            });
        }
        // Delta mode: add/remove specific options atomically so concurrent
        // edits to the same multi-select value are never overwritten.
        let add_option_ids = self.add_option_ids.as_deref().unwrap_or_default();
        let remove_option_ids = self.remove_option_ids.as_deref().unwrap_or_default();
        if !add_option_ids.is_empty() || !remove_option_ids.is_empty() {
            if set_value.is_some() {
                return Err(ToolCallError {
                    description: "add_option_ids/remove_option_ids cannot be combined with other value fields".to_string(),
                    internal_error: anyhow::anyhow!(
                        "delta option fields combined with a value field"
                    ),
                });
            }

            for option_id in add_option_ids {
                service_context
                    .service
                    .add_entity_property_option(
                        &entity_access_receipt,
                        self.property_definition_id,
                        *option_id,
                    )
                    .await
                    .map_err(|e| ToolCallError {
                        description: format!("Failed to add option {option_id}: {e}"),
                        internal_error: e.into(),
                    })?;
            }
            for option_id in remove_option_ids {
                service_context
                    .service
                    .remove_entity_property_option(
                        &entity_access_receipt,
                        self.property_definition_id,
                        *option_id,
                    )
                    .await
                    .map_err(|e| ToolCallError {
                        description: format!("Failed to remove option {option_id}: {e}"),
                        internal_error: e.into(),
                    })?;
            }

            return Ok(SetEntityPropertyResponse {
                success: true,
                message: "Property options updated successfully.".to_string(),
            });
        }

        service_context
            .service
            .set_entity_property(
                &entity_access_receipt,
                self.property_definition_id,
                set_value,
            )
            .await
            .map_err(|e| ToolCallError {
                description: format!("Failed to set property: {e}"),
                internal_error: e.into(),
            })?;

        Ok(SetEntityPropertyResponse {
            success: true,
            message: "Property updated successfully.".to_string(),
        })
    }
}
