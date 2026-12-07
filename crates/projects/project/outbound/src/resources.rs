//! Adapters over the access and properties owning services.

use macro_user_id::user_id::MacroUserIdStr;
use properties_types::service::{property_option::PropertyOption, property_value::PropertyValue};
use std::{collections::HashMap, sync::Arc};
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::BotAccessScope, entity_access_core::models::BotReceiptScope,
    entity_access_core::models::EditAccessLevel, entity_access_core::models::Entity,
    entity_access_core::models::EntityAccessAuth, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission, entity_access_core::models::EntityType,
    entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService,
    entity_access_core::ports::EntityAudienceLookup,
};
use {properties_core::PropertiesErr, properties_core::PropertiesService};
use {
    system_properties_core::model::StatusOption, system_properties_core::model::SystemPropertyKey,
    system_properties_core::service::SystemPropertiesService,
};

use project_core::{
    models::{InitialPropertyValue, InitiativeError, InitiativeId},
    reads::InitiativePropertySnapshot,
    resources::{InitiativeResources, ResourceFuture},
};

/// Composes initiative dependencies using domain ports from their owners.
pub struct ProjectResources<P, S, A> {
    properties: Arc<P>,
    system_properties: Arc<S>,
    access: Arc<A>,
}

impl<P, S, A> std::fmt::Debug for ProjectResources<P, S, A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProjectResources")
    }
}

impl<P, S, A> ProjectResources<P, S, A> {
    /// Supply owning domain services from the application composition root.
    pub fn new(properties: Arc<P>, system_properties: Arc<S>, access: Arc<A>) -> Self {
        Self {
            properties,
            system_properties,
            access,
        }
    }
}

impl<P, S, A> InitiativeResources for ProjectResources<P, S, A>
where
    P: PropertiesService,
    S: SystemPropertiesService,
    A: EntityAccessService + EntityAudienceLookup,
{
    fn initialize(&self, id: InitiativeId) -> ResourceFuture<'_, ()> {
        Box::pin(async move {
            self.system_properties
                .attach_initiative_properties(vec![id.to_string()])
                .await
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))
        })
    }
    fn initial_property_values(
        &self,
        owner: MacroUserIdStr<'static>,
        id: InitiativeId,
        property_ids: Vec<uuid::Uuid>,
    ) -> ResourceFuture<'_, HashMap<uuid::Uuid, PropertyValue>> {
        Box::pin(async move {
            if property_ids.is_empty() {
                return Ok(HashMap::new());
            }
            let receipt = self
                .access
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &owner,
                    None,
                    &id.to_string(),
                    EntityType::Initiative,
                )
                .await
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))?;
            self.properties
                .get_property_values(&receipt, &property_ids)
                .await
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))
        })
    }
    fn set_initial_properties(
        &self,
        owner: MacroUserIdStr<'static>,
        id: InitiativeId,
        values: Vec<InitialPropertyValue>,
    ) -> ResourceFuture<'_, ()> {
        Box::pin(async move {
            if values.is_empty() {
                return Ok(());
            }
            // The same edit capability the owner's own property writes carry, so
            // validation, side effects and attribution match a later edit.
            let receipt = self
                .access
                .generate_entity_access_receipt::<EditAccessLevel>(
                    &owner,
                    None,
                    &id.to_string(),
                    EntityType::Initiative,
                )
                .await
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))?;
            for InitialPropertyValue {
                property_definition_id,
                value,
            } in values
            {
                if let Err(error) = self
                    .properties
                    .set_entity_property(&receipt, property_definition_id, Some(value))
                    .await
                {
                    // The caller deletes the initiative; values already written go with it.
                    // Like the delete path, the cleanup is internal rather than an owner
                    // edit, so a rejected create records no activity.
                    let cleanup = EntityAccessReceipt::<EditAccessLevel>::try_new(
                        EntityAccessAuth::Internal,
                        receipt.entity().clone(),
                        EntityPermission::AccessLevel {
                            access_level: AccessLevel::Owner,
                        },
                    );
                    match cleanup {
                        Ok(cleanup) => {
                            if let Err(cleanup) =
                                self.properties.delete_entity_properties(&cleanup).await
                            {
                                tracing::error!(error = ?cleanup, %id, "failed to remove initial properties");
                            }
                        }
                        Err(cleanup) => {
                            tracing::error!(error = ?cleanup, %id, "failed to remove initial properties");
                        }
                    }
                    return Err(initial_property_error(error));
                }
            }
            Ok(())
        })
    }
    fn audience(&self, id: InitiativeId) -> ResourceFuture<'_, Vec<MacroUserIdStr<'static>>> {
        Box::pin(async move {
            // Read now: the cached audience can still hold the pre-write answer.
            // It includes the owner's team while the link share is `TEAM`.
            self.access
                .get_current_entity_users(EntityType::Initiative, &id.to_string())
                .await
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))
        })
    }
    fn purge(&self, receipt: EntityAccessReceipt<EditAccessLevel>) -> ResourceFuture<'_, ()> {
        Box::pin(async move {
            let id: InitiativeId = receipt
                .entity()
                .entity_id
                .parse()
                .map_err(|_| InitiativeError::BadRequest("invalid initiative id".into()))?;
            self.properties
                .delete_entity_properties(&receipt)
                .await
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))?;
            // Each task leaves through an ordinary property write, so realtime and other
            // consumers hear about it. The write is internal: it records no activity.
            let tasks = self
                .system_properties
                .project_task_ids(id.as_uuid(), None)
                .await
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))?;
            for task_id in tasks {
                let task = EntityAccessReceipt::<EditAccessLevel>::try_new(
                    EntityAccessAuth::Internal,
                    Entity {
                        entity_id: task_id.clone(),
                        entity_type: EntityType::Document,
                    },
                    EntityPermission::AccessLevel {
                        access_level: AccessLevel::Owner,
                    },
                )
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))?;
                if let Err(error) = self
                    .properties
                    .set_entity_property(&task, SystemPropertyKey::PROJECT_UUID, None)
                    .await
                {
                    tracing::warn!(?error, %task_id, %id, "task kept a deleted project's reference");
                }
            }
            Ok(())
        })
    }
    fn project_tasks(&self, id: InitiativeId) -> ResourceFuture<'_, Vec<String>> {
        Box::pin(async move {
            self.system_properties
                .project_task_ids(id.as_uuid(), None)
                .await
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))
        })
    }
    fn view(
        &self,
        auth: EntityAccessAuth,
        entity: Entity,
    ) -> ResourceFuture<'_, Option<EntityAccessReceipt<ViewAccessLevel>>> {
        Box::pin(async move {
            let result = match &auth {
                EntityAccessAuth::Authenticated(user) => {
                    self.access
                        .generate_entity_access_receipt::<ViewAccessLevel>(
                            user,
                            None,
                            &entity.entity_id,
                            entity.entity_type,
                        )
                        .await
                }
                EntityAccessAuth::Bot(bot) => {
                    let scope = match bot.scope() {
                        BotReceiptScope::User { acting_user } => {
                            BotAccessScope::user(acting_user.clone())
                        }
                        BotReceiptScope::Team { team_id } => {
                            BotAccessScope::Team { team_id: *team_id }
                        }
                        BotReceiptScope::Channel { .. } => return Ok(None),
                    };
                    self.access
                        .generate_bot_entity_access_receipt::<ViewAccessLevel>(
                            bot.bot_id(),
                            scope,
                            &entity.entity_id,
                            entity.entity_type,
                        )
                        .await
                }
                EntityAccessAuth::Unauthenticated => match self
                    .access
                    .get_access_level(None, &entity.entity_id, entity.entity_type)
                    .await
                {
                    Ok(Some(level)) => EntityAccessReceipt::try_new(
                        auth,
                        entity,
                        EntityPermission::AccessLevel {
                            access_level: level,
                        },
                    ),
                    Ok(None) => return Ok(None),
                    Err(error) => Err(error),
                },
                // Explicitly internal receipts retain their internal scope; no user is impersonated.
                EntityAccessAuth::Internal => EntityAccessReceipt::try_new(
                    auth,
                    entity,
                    EntityPermission::AccessLevel {
                        access_level: AccessLevel::Owner,
                    },
                ),
            };
            match result {
                Ok(receipt) => Ok(Some(receipt)),
                Err(
                    AccessError::Unauthorized
                    | AccessError::UnauthorizedWithMessage(_)
                    | AccessError::NotFound(_)
                    | AccessError::BadRequest(_),
                ) => Ok(None),
                Err(error) => Err(InitiativeError::Internal(rootcause::report!(error).into())),
            }
        })
    }
    fn view_documents(
        &self,
        auth: EntityAccessAuth,
        ids: Vec<String>,
    ) -> ResourceFuture<'_, Vec<EntityAccessReceipt<ViewAccessLevel>>> {
        Box::pin(async move {
            // A signed-in user's documents share one access lookup. Other scopes keep
            // their own checks, one document at a time.
            let EntityAccessAuth::Authenticated(user) = &auth else {
                let mut visible = Vec::new();
                for id in ids {
                    let entity = Entity {
                        entity_id: id,
                        entity_type: EntityType::Document,
                    };
                    if let Some(receipt) = self.view(auth.clone(), entity).await? {
                        visible.push(receipt);
                    }
                }
                return Ok(visible);
            };
            let receipts = self
                .access
                .generate_document_view_access_receipts(user, &ids)
                .await
                .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))?;
            // A repeated id keeps every occurrence, as checking each in turn would.
            Ok(ids
                .iter()
                .filter_map(|id| receipts.get(id).cloned())
                .collect())
        })
    }
    fn properties(
        &self,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> ResourceFuture<'_, HashMap<String, InitiativePropertySnapshot>> {
        Box::pin(async move {
            let ids = vec![
                SystemPropertyKey::STATUS_UUID,
                SystemPropertyKey::PRIORITY_UUID,
                SystemPropertyKey::ASSIGNEES_UUID,
                SystemPropertyKey::DUE_DATE_UUID,
                SystemPropertyKey::START_DATE_UUID,
            ];
            let mut output = HashMap::new();
            for batch in receipts.chunks(100) {
                let values = self
                    .properties
                    .get_bulk_entity_properties(batch, ids.clone())
                    .await
                    .map_err(|error| InitiativeError::Internal(rootcause::report!(error).into()))?;
                for (key, properties) in values {
                    let mut snapshot = InitiativePropertySnapshot::default();
                    for property in properties {
                        match (
                            SystemPropertyKey::from_uuid(property.definition.id),
                            property.value,
                        ) {
                            (
                                Some(SystemPropertyKey::Status),
                                Some(PropertyValue::SelectOption(options)),
                            ) => {
                                (snapshot.status, snapshot.completed) = status_snapshot(
                                    &options,
                                    key.entity_type,
                                    property.options.as_deref(),
                                );
                            }
                            (
                                Some(SystemPropertyKey::Priority),
                                Some(PropertyValue::SelectOption(options)),
                            ) => snapshot.priority = options.first().copied(),
                            (
                                Some(SystemPropertyKey::Assignees),
                                Some(PropertyValue::EntityRef(refs)),
                            ) => {
                                snapshot.assignees =
                                    refs.into_iter().map(|entity| entity.entity_id).collect()
                            }
                            (Some(SystemPropertyKey::DueDate), Some(PropertyValue::Date(date))) => {
                                snapshot.due_date = Some(date.at())
                            }
                            (
                                Some(SystemPropertyKey::StartDate),
                                Some(PropertyValue::Date(date)),
                            ) => snapshot.start_date = Some(date.at()),
                            _ => (),
                        }
                    }
                    output.insert(key.entity_id, snapshot);
                }
            }
            Ok(output)
        })
    }
    fn edit_folder(
        &self,
        auth: EntityAccessAuth,
        folder_id: uuid::Uuid,
    ) -> ResourceFuture<'_, EntityAccessReceipt<EditAccessLevel>> {
        Box::pin(async move {
            let folder_id_str = folder_id.to_string();
            let result = match &auth {
                EntityAccessAuth::Authenticated(user) => {
                    self.access
                        .generate_entity_access_receipt::<EditAccessLevel>(
                            user,
                            None,
                            &folder_id_str,
                            EntityType::Project,
                        )
                        .await
                }
                EntityAccessAuth::Bot(bot) => {
                    let scope = match bot.scope() {
                        BotReceiptScope::User { acting_user } => {
                            BotAccessScope::user(acting_user.clone())
                        }
                        BotReceiptScope::Team { team_id } => {
                            BotAccessScope::Team { team_id: *team_id }
                        }
                        BotReceiptScope::Channel { .. } => {
                            return Err(InitiativeError::Unauthorized);
                        }
                    };
                    self.access
                        .generate_bot_entity_access_receipt::<EditAccessLevel>(
                            bot.bot_id(),
                            scope,
                            &folder_id_str,
                            EntityType::Project,
                        )
                        .await
                }
                EntityAccessAuth::Unauthenticated => return Err(InitiativeError::Unauthorized),
                EntityAccessAuth::Internal => EntityAccessReceipt::try_new(
                    auth,
                    Entity {
                        entity_id: folder_id_str,
                        entity_type: EntityType::Project,
                    },
                    EntityPermission::AccessLevel {
                        access_level: AccessLevel::Owner,
                    },
                ),
            };
            result.map_err(InitiativeError::from)
        })
    }
}

/// Project status remains restricted to its builtin; task progress follows the
/// selected status's category, including retained hidden selections.
fn status_snapshot(
    selected: &[uuid::Uuid],
    entity_type: EntityType,
    options: Option<&[PropertyOption]>,
) -> (Option<uuid::Uuid>, bool) {
    if entity_type != EntityType::Document {
        let status = selected.first().copied();
        return (status, status == Some(StatusOption::COMPLETED_UUID));
    }
    let [status] = selected else {
        return (None, false);
    };
    let completed = options
        .unwrap_or_default()
        .iter()
        .find(|option| option.id == *status)
        .and_then(|option| option.status_metadata.as_ref())
        .is_some_and(|metadata| metadata.category.is_completed());
    (Some(*status), completed)
}

/// Rejected values are the caller's to fix; anything else is an internal failure.
fn initial_property_error(error: PropertiesErr) -> InitiativeError {
    match error {
        PropertiesErr::Validation(_)
        | PropertiesErr::NotFound
        | PropertiesErr::OptionNotFound
        | PropertiesErr::OptionInAnotherDefinition
        | PropertiesErr::PermissionDenied
        | PropertiesErr::SystemPropertyNotModifiable
        | PropertiesErr::TeamMembershipRequired
        | PropertiesErr::ManagedDefinition => InitiativeError::BadRequest(error.to_string()),
        error => InitiativeError::Internal(rootcause::report!(error).into()),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use properties_types::service::property_option::{PropertyOption, PropertyOptionValue};
    use properties_types::shared::status::{StatusCategory, StatusOptionMetadata};

    #[test]
    fn child_task_completion_uses_status_category_without_changing_project_status() {
        let id = uuid::uuid!("11111111-1111-1111-1111-111111111111");
        let option = PropertyOption {
            id,
            property_definition_id: SystemPropertyKey::STATUS_UUID,
            display_order: 0,
            value: PropertyOptionValue::String("Resolved".into()),
            color: None,
            status_metadata: Some(StatusOptionMetadata {
                category: StatusCategory::Completed,
            }),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        assert_eq!(
            status_snapshot(
                &[id],
                EntityType::Document,
                Some(std::slice::from_ref(&option))
            ),
            (Some(id), true)
        );
        assert_eq!(
            status_snapshot(
                &[id],
                EntityType::Initiative,
                Some(std::slice::from_ref(&option))
            ),
            (Some(id), false)
        );
        assert_eq!(
            status_snapshot(&[id], EntityType::Document, None),
            (Some(id), false)
        );
        assert_eq!(
            status_snapshot(
                &[StatusOption::COMPLETED_UUID],
                EntityType::Initiative,
                None
            ),
            (Some(StatusOption::COMPLETED_UUID), true)
        );
        for selection in [
            vec![],
            vec![id, id],
            vec![id, StatusOption::NOT_STARTED_UUID],
        ] {
            assert_eq!(
                status_snapshot(
                    &selection,
                    EntityType::Document,
                    Some(std::slice::from_ref(&option))
                ),
                (None, false)
            );
        }
    }
}
