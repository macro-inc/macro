//! Task-specific property handlers.

#[cfg(test)]
mod test;

use std::collections::HashSet;

use bot_id::BotIdStr;
use entity_access::domain::models::EntityAccessAuth;
use macro_event_broker::MacroEventBroker;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use models_properties::EntityType;
use models_properties::api::requests::SetPropertyValue;
use models_properties::service::property_change_source::PropertyChangeSource;
use models_properties::service::{entity_property::EntityProperty, property_value::PropertyValue};
use models_properties::shared::EntityReference;
use models_properties::shared::status::{EffectiveStatus, StatusCategory};
use models_properties::shared::task_status::BuiltinTaskStatus;
use system_properties::{StatusOption, SystemPropertyKey};
use uuid::Uuid;

use crate::domain::error::PropertiesErr;
use crate::domain::model::{EditReceipt, PropertyAccessReceiptExt, TaskAssignedNotification};
use crate::domain::ports::{NotificationService, PermissionService, PropertiesRepo};
use crate::domain::service::PropertiesService;
use crate::domain::service_impl::PropertiesServiceImpl;

/// Resolve automation intent without using mutable labels or replacing same-category choices.
fn resolve_status_transition(
    current: Option<Uuid>,
    requested: StatusCategory,
    statuses: &[EffectiveStatus],
    defaults: &[(StatusCategory, Uuid)],
) -> Result<Option<Uuid>, PropertiesErr> {
    let enabled = |category| {
        statuses
            .iter()
            .any(|status| status.category == category && status.category_visible)
    };
    let category = if requested == StatusCategory::InReview && !enabled(requested) {
        StatusCategory::Started
    } else {
        requested
    };
    if !enabled(category) {
        return Err(PropertiesErr::StatusActionUnavailable);
    }
    if current
        .and_then(|id| statuses.iter().find(|status| status.id == id))
        .is_some_and(|status| status.category == category)
    {
        return Ok(None);
    }
    let target = defaults
        .iter()
        .find(|(candidate, _)| *candidate == category)
        .and_then(|(_, id)| statuses.iter().find(|status| status.id == *id))
        .filter(|status| status.category == category && status.is_selectable)
        .ok_or(PropertiesErr::StatusActionUnavailable)?;
    Ok(Some(target.id))
}

impl<R, P, N, B> PropertiesServiceImpl<R, P, N, B>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
    anyhow::Error: From<R::Err> + From<P::Err> + From<N::Err>,
{
    /// Use one task catalog for semantic transitions; exact-ID writes stay separate.
    #[tracing::instrument(name = "task_status.transition", skip_all, fields(task_id = %access.entity_id(), category = category.as_ref()), err)]
    pub(super) async fn perform_task_status_transition(
        &self,
        access: &EditReceipt,
        category: StatusCategory,
        source: Option<PropertyChangeSource>,
    ) -> Result<bool, PropertiesErr> {
        let subject = self.resolve_subject(access).await?;
        if subject.storage_entity_type != EntityType::Task {
            return Err(PropertiesErr::Validation(
                "Status transitions require a task".into(),
            ));
        }
        let current = self
            .repository
            .get_entity_property_value(
                access.entity_id(),
                EntityType::Task,
                SystemPropertyKey::STATUS_UUID,
            )
            .await
            .map_err(anyhow::Error::from)?;
        let current = match current {
            Some(PropertyValue::SelectOption(ids)) if ids.len() == 1 => ids.first().copied(),
            _ => None,
        };
        let options = self
            .repository
            .get_property_options(SystemPropertyKey::STATUS_UUID)
            .await
            .map_err(anyhow::Error::from)?;
        let statuses: Vec<_> = options
            .into_iter()
            .filter_map(|option| {
                let metadata = option.status_metadata?;
                Some(EffectiveStatus::new(
                    option.id,
                    metadata.category,
                    metadata.lifecycle,
                    true,
                    true,
                    BuiltinTaskStatus::from_uuid(option.id).is_some(),
                ))
            })
            .collect();
        // Until team configuration is enabled, each system category uses its permanent builtin.
        let defaults: Vec<_> = StatusOption::ALL
            .iter()
            .map(|status| (status.category(), status.uuid()))
            .collect();
        let Some(target) = resolve_status_transition(current, category, &statuses, &defaults)?
        else {
            if category == StatusCategory::Backlog {
                self.require_backlog_enabled().await?;
            }
            return Ok(false);
        };
        self.set_entity_property_with_source(
            access,
            SystemPropertyKey::STATUS_UUID,
            Some(SetPropertyValue::SelectOption { option_id: target }),
            source,
        )
        .await?;
        Ok(true)
    }

    /// Share the initiative through its owner domain before persisting assignees.
    /// Clearing responsibility leaves previously granted edit access intact,
    /// just as task assignment does.
    pub(crate) async fn handle_initiative_assignees_property(
        &self,
        access: &EditReceipt,
        value: &Option<PropertyValue>,
    ) -> Result<(), PropertiesErr> {
        let Some(PropertyValue::EntityRef(references)) = value else {
            return Ok(());
        };
        let mut assignee_ids = Vec::new();
        for reference in references {
            if reference.entity_type != EntityType::User {
                return Err(PropertiesErr::Validation(
                    "Assignees must reference users or agents".to_string(),
                ));
            }
            // Agents act with the delegating user's access; only human
            // assignees receive direct project collaboration grants.
            if BotIdStr::parse_from_str(&reference.entity_id).is_ok() {
                continue;
            }
            assignee_ids.push(
                MacroUserIdStr::parse_from_str(&reference.entity_id)
                    .map(|user_id| user_id.into_owned())
                    .map_err(|error| PropertiesErr::Validation(error.to_string()))?,
            );
        }
        if assignee_ids.is_empty() {
            return Ok(());
        }
        self.initiative_assignees
            .as_ref()
            .ok_or(PropertiesErr::PermissionServiceNotConfigured)?
            .grant_assignees(access, assignee_ids)
            .await
    }

    /// Require edit access to every referenced task before linking: linking
    /// mutates the referenced task's Parent Task / Subtasks property, so edit
    /// access to the primary task alone is not enough. Internal (machine)
    /// callers are trusted and skip the check.
    async fn check_referenced_task_edit_access(
        &self,
        access: &EditReceipt,
        referenced_task_ids: &[Uuid],
    ) -> Result<(), PropertiesErr> {
        self.check_referenced_edit_access(
            access,
            entity_access::domain::models::EntityType::Document,
            referenced_task_ids,
        )
        .await
    }

    /// Require the acting user's edit access to every referenced entity.
    /// Internal (machine) callers are trusted and skip the check.
    async fn check_referenced_edit_access(
        &self,
        access: &EditReceipt,
        entity_type: entity_access::domain::models::EntityType,
        referenced_ids: &[impl std::fmt::Display],
    ) -> Result<(), PropertiesErr> {
        let user_id = match access.auth() {
            EntityAccessAuth::Internal => return Ok(()),
            EntityAccessAuth::Unauthenticated => {
                return Err(PropertiesErr::PermissionDenied);
            }
            EntityAccessAuth::Authenticated(_) | EntityAccessAuth::Bot(_) => access
                .acting_user_id()
                .ok_or(PropertiesErr::PermissionDenied)?,
        };
        if referenced_ids.is_empty() {
            return Ok(());
        }
        let permission_service = self.permission_service()?;
        for id in referenced_ids {
            permission_service
                .mint_edit_receipt(user_id, &id.to_string(), entity_type)
                .await
                .map_err(|_| PropertiesErr::PermissionDenied)?;
        }
        Ok(())
    }

    /// A task belongs to at most one project. Joining one changes what the
    /// project shows, so it also needs edit access to the project; leaving
    /// needs task edit access alone. Returns the value with the project id
    /// in canonical form, which project task lists match on.
    pub(crate) async fn validate_task_project(
        &self,
        access: &EditReceipt,
        value: Option<PropertyValue>,
    ) -> Result<Option<PropertyValue>, PropertiesErr> {
        let Some(PropertyValue::EntityRef(references)) = &value else {
            return Ok(value);
        };
        let project_id = match references.as_slice() {
            [] => return Ok(value),
            [reference] if reference.entity_type == EntityType::Initiative => {
                Uuid::parse_str(&reference.entity_id).map_err(|_| {
                    PropertiesErr::Validation("Project must reference a project id".to_string())
                })?
            }
            _ => {
                return Err(PropertiesErr::Validation(
                    "Project must reference one project".to_string(),
                ));
            }
        };
        self.check_referenced_edit_access(
            access,
            entity_access::domain::models::EntityType::Initiative,
            &[project_id],
        )
        .await?;
        Ok(Some(PropertyValue::EntityRef(vec![EntityReference {
            entity_id: project_id.to_string(),
            entity_type: EntityType::Initiative,
            specific_message_id: None,
        }])))
    }

    /// Handle task relationship properties (Parent Task / Subtasks) with bidirectional linking.
    pub(crate) async fn handle_task_relationship_property(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
    ) -> Result<EntityProperty, PropertiesErr> {
        let task_id = Uuid::parse_str(access.entity_id())
            .map_err(|_| PropertiesErr::Validation("Invalid task ID".to_string()))?;

        let property = match property_definition_id {
            SystemPropertyKey::PARENT_TASK_UUID => {
                let parent_task_id = match &value {
                    None => None,
                    Some(SetPropertyValue::EntityReference { reference }) => {
                        if reference.entity_type != EntityType::Task {
                            return Err(PropertiesErr::Validation(
                                "Parent Task must reference a Task entity".to_string(),
                            ));
                        }
                        Some(Uuid::parse_str(&reference.entity_id).map_err(|_| {
                            PropertiesErr::Validation("Invalid task ID".to_string())
                        })?)
                    }
                    Some(_) => {
                        return Err(PropertiesErr::Validation(
                            "Parent Task requires a single entity reference".to_string(),
                        ));
                    }
                };

                self.check_referenced_task_edit_access(access, parent_task_id.as_slice())
                    .await?;

                self.repository
                    .link_parent_task(task_id, parent_task_id)
                    .await
                    .map_err(anyhow::Error::from)?
                    .ok_or(PropertiesErr::EntityPropertyNotFound)?
            }
            SystemPropertyKey::SUBTASKS_UUID => {
                let subtask_ids = match &value {
                    None => vec![],
                    Some(SetPropertyValue::MultiEntityReference { references }) => {
                        let mut ids = Vec::with_capacity(references.len());
                        for ref_ in references {
                            if ref_.entity_type != EntityType::Task {
                                return Err(PropertiesErr::Validation(
                                    "Subtasks must reference Task entities".to_string(),
                                ));
                            }
                            ids.push(Uuid::parse_str(&ref_.entity_id).map_err(|_| {
                                PropertiesErr::Validation("Invalid task ID".to_string())
                            })?);
                        }
                        ids
                    }
                    Some(_) => {
                        return Err(PropertiesErr::Validation(
                            "Subtasks requires multiple entity references".to_string(),
                        ));
                    }
                };

                self.check_referenced_task_edit_access(access, &subtask_ids)
                    .await?;

                self.repository
                    .link_subtasks(task_id, subtask_ids)
                    .await
                    .map_err(anyhow::Error::from)?
                    .ok_or(PropertiesErr::EntityPropertyNotFound)?
            }
            _ => {
                return Err(PropertiesErr::Validation(
                    "Invalid property for task relationship handling".to_string(),
                ));
            }
        };

        Ok(property)
    }

    /// Handle task assignees property with permissions.
    pub(crate) async fn handle_task_assignees_property(
        &self,
        entity_id: &str,
        value: Option<SetPropertyValue>,
        assigned_by_user_id: Option<&MacroUserIdStr<'_>>,
    ) -> Result<(), PropertiesErr> {
        let Some(SetPropertyValue::MultiEntityReference { references }) = &value else {
            if value.is_some() {
                return Err(PropertiesErr::Validation(
                    "Assignees requires multiple entity references".to_string(),
                ));
            }
            return Ok(());
        };

        let mut assignee_ids = Vec::new();
        for reference in references {
            if reference.entity_type != EntityType::User {
                return Err(PropertiesErr::Validation(
                    "Assignees must reference users or agents".to_string(),
                ));
            }

            // Agent identities share the User reference namespace. Their
            // sessions run with the assigning user's access, so only humans
            // receive direct task permissions and assignment notifications.
            if BotIdStr::parse_from_str(&reference.entity_id).is_ok() {
                continue;
            }
            assignee_ids.push(
                MacroUserIdStr::parse_from_str(&reference.entity_id)
                    .map_err(|error| PropertiesErr::Validation(error.to_string()))?,
            );
        }
        if assignee_ids.is_empty() {
            return Ok(());
        }

        let task_id = Uuid::parse_str(entity_id)
            .map_err(|_| PropertiesErr::Validation("Invalid task ID".to_string()))?;

        self.handle_task_assignee_permissions(task_id, &assignee_ids)
            .await?;
        self.handle_task_assignee_notifications(task_id, &assignee_ids, assigned_by_user_id)
            .await?;
        Ok(())
    }

    /// Handle notifications when task assignees are updated. Internal
    /// (machine) writes have no assigning user and send no notifications.
    pub async fn handle_task_assignee_notifications(
        &self,
        task_id: Uuid,
        assignee_ids: &[MacroUserIdStr<'_>],
        assigned_by_user_id: Option<&MacroUserIdStr<'_>>,
    ) -> Result<(), PropertiesErr> {
        if assignee_ids.is_empty() {
            return Ok(());
        }

        let Some(assigned_by_user_id) = assigned_by_user_id else {
            tracing::debug!("no assigning user (internal write), skipping notifications");
            return Ok(());
        };

        let notification_service = match &self.notification_service {
            Some(service) => service,
            None => {
                tracing::debug!("notification service not available, skipping notifications");
                return Ok(());
            }
        };

        let current_value = self
            .repository
            .get_entity_property_value(
                &task_id.to_string(),
                EntityType::Task,
                SystemPropertyKey::ASSIGNEES_UUID,
            )
            .await
            .map_err(anyhow::Error::from)
            .map_err(PropertiesErr::Repo)?;

        let current_assignee_ids: HashSet<String> = match current_value {
            Some(PropertyValue::EntityRef(refs)) => {
                refs.iter().map(|r| r.entity_id.clone()).collect()
            }
            _ => Default::default(),
        };

        let recipient_ids: Vec<MacroUserIdStr<'_>> = assignee_ids
            .iter()
            .filter(|id| {
                !current_assignee_ids.contains(id.as_ref())
                    && id.as_ref() != assigned_by_user_id.as_ref()
            })
            .map(|id| id.copied())
            .collect();

        if recipient_ids.is_empty() {
            tracing::debug!("no new assignees to notify");
            return Ok(());
        }

        let assigned_by = assigned_by_user_id.copied();

        notification_service
            .send_task_assigned(TaskAssignedNotification {
                task_id,
                assigned_by,
                recipient_ids,
            })
            .await
            .map_err(anyhow::Error::from)
            .map_err(PropertiesErr::Repo)?;

        Ok(())
    }

    /// Handle permissions when task assignees are updated.
    pub async fn handle_task_assignee_permissions(
        &self,
        task_id: Uuid,
        assignee_ids: &[MacroUserIdStr<'_>],
    ) -> Result<(), PropertiesErr> {
        if assignee_ids.is_empty() {
            return Ok(());
        }

        let permission_service = self.permission_service()?;

        tracing::debug!(
            task_id = %task_id,
            assignee_count = assignee_ids.len(),
            "granting edit permissions to task assignees"
        );

        permission_service
            .grant_permissions_to_task(assignee_ids, &task_id.to_string())
            .await
            .map_err(anyhow::Error::from)
            .map_err(PropertiesErr::Repo)?;

        Ok(())
    }
}
