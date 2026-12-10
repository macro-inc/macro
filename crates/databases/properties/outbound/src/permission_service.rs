//! Permission service implementation for properties.

#[cfg(test)]
mod test;

use std::{collections::HashMap, sync::Arc};

use entity_access_core::ports::EntityAccessService;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use permissions_types::share_permission::access_level::AccessLevel;
use properties_types::EntityType as StorageEntityType;
use sqlx::{Pool, Postgres};
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::EditAccessLevel,
    entity_access_core::models::Entity, entity_access_core::models::EntityAccessAuth,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType as AccessEntityType,
};

use super::permission_queries;
use properties_core::model::{EditReceipt, ViewReceipt};
use properties_core::ports::PermissionService;

/// Permission service implementation using database.
pub struct PermissionServiceImpl<Svc> {
    db: Pool<Postgres>,
    entity_access_service: Arc<Svc>,
}

impl<Svc: EntityAccessService> PermissionServiceImpl<Svc> {
    pub fn new(db: Pool<Postgres>, entity_access_service: Arc<Svc>) -> Self {
        Self {
            db,
            entity_access_service,
        }
    }

    /// Gets the user's access level for an entity, including the thread
    /// ownership fallback for owned threads where permission records were
    /// never created.
    async fn get_access_level(
        &self,
        user_id: Option<&MacroUserIdStr<'_>>,
        entity_id: &str,
        entity_type: AccessEntityType,
    ) -> anyhow::Result<Option<AccessLevel>> {
        if entity_type == AccessEntityType::User {
            tracing::warn!("property operations not supported for this entity type");
            anyhow::bail!("Unsupported entity type");
        }
        let user_id_ref = user_id.map(std::ops::Deref::deref);

        let access_level = self
            .entity_access_service
            .get_access_level(user_id_ref, entity_id, entity_type)
            .await
            .map_err(|e: AccessError| {
                tracing::error!(
                    error = ?e,
                    "failed to get user access level"
                );
                anyhow::anyhow!("Failed to get user access level: {}", e)
            })?;

        // Fallback for threads: check ownership via link_id if no permission records exist.
        // This handles owned threads where EmailThreadPermission/UserItemAccess were never created.
        if access_level.is_none()
            && entity_type == AccessEntityType::EmailThread
            && let Some(user_id) = user_id
            && let Ok(thread_id) = Uuid::parse_str(entity_id)
        {
            match permission_queries::get_macro_id_from_thread_id(&self.db, thread_id).await {
                Ok(Some(owner_id)) if owner_id == user_id.as_ref() => {
                    tracing::debug!("user owns thread via link_id, granting owner access");
                    return Ok(Some(AccessLevel::Owner));
                }
                Ok(_) => {}
                Err(e) => {
                    tracing::error!(
                        error = ?e,
                        thread_id = %thread_id,
                        "failed to look up thread owner for permission fallback"
                    );
                }
            }
        }

        Ok(access_level)
    }
}

/// The auth an authenticated or anonymous caller mints receipts under.
fn caller_auth(user_id: Option<&MacroUserIdStr<'_>>) -> EntityAccessAuth {
    match user_id {
        Some(user_id) => EntityAccessAuth::Authenticated(user_id.copied().into_owned()),
        None => EntityAccessAuth::Unauthenticated,
    }
}

fn storage_entity_type(entity_type: AccessEntityType) -> anyhow::Result<StorageEntityType> {
    properties_core::model::storage_entity_type(entity_type)
        .ok_or_else(|| anyhow::anyhow!("Unsupported property target type"))
}

fn access_receipt<T: entity_access_core::models::RequiredPermission>(
    auth: EntityAccessAuth,
    entity_id: &str,
    entity_type: AccessEntityType,
    access_level: AccessLevel,
) -> Result<EntityAccessReceipt<T>, AccessError> {
    EntityAccessReceipt::try_new(
        auth,
        Entity {
            entity_id: entity_id.to_string(),
            entity_type,
        },
        EntityPermission::AccessLevel { access_level },
    )
}

/// Bulk view receipts retain actual access levels; upgrading enforces edit access
/// without applying the property-view owner/deletion preprocessing.
fn document_edit_receipts(
    document_ids: &[String],
    receipts: HashMap<String, ViewReceipt>,
) -> anyhow::Result<Vec<EditReceipt>> {
    document_ids
        .iter()
        .map(|id| {
            receipts
                .get(id)
                .cloned()
                .ok_or(properties_core::error::PropertiesErr::DependencyAccessDenied)?
                .try_into_requirement::<EditAccessLevel>()
                .map_err(|_| properties_core::error::PropertiesErr::DependencyAccessDenied.into())
        })
        .collect()
}

impl<Svc: EntityAccessService> PermissionService for PermissionServiceImpl<Svc> {
    type Err = anyhow::Error;

    #[tracing::instrument(skip(self), fields(user_id = ?user_id, entity_id = %entity_id, entity_type = ?entity_type), err)]
    async fn mint_view_receipt<'a>(
        &self,
        user_id: Option<&'a MacroUserIdStr<'a>>,
        entity_id: &str,
        entity_type: AccessEntityType,
    ) -> Result<ViewReceipt, Self::Err> {
        // Check if entity is deleted: the owner always has access, and deleted
        // entities are only visible to their owner.
        match entity_type {
            AccessEntityType::Call
            | AccessEntityType::Initiative
            | AccessEntityType::Channel
            | AccessEntityType::CrmCompany
            | AccessEntityType::CrmContact
            | AccessEntityType::User
            | AccessEntityType::EmailThread => {}
            _ => {
                let (owner, deleted) = permission_queries::get_owner_and_deleted(
                    &self.db,
                    entity_id,
                    storage_entity_type(entity_type)?,
                )
                .await?;
                let owner = Owner::from_principal_str(&owner)?;

                // If you are the owner fast return
                if user_id.is_some_and(|u| owner.is_user(u)) {
                    return Ok(access_receipt(
                        caller_auth(user_id),
                        entity_id,
                        entity_type,
                        AccessLevel::Owner,
                    )?);
                }

                // If the item is deleted and you aren't the owner you are unauthorized
                if deleted {
                    anyhow::bail!("Access denied");
                }
            }
        }

        match self
            .get_access_level(user_id, entity_id, entity_type)
            .await?
        {
            // Any access level is sufficient for viewing
            Some(access_level) => Ok(access_receipt(
                caller_auth(user_id),
                entity_id,
                entity_type,
                access_level,
            )?),
            None => anyhow::bail!("Access denied"),
        }
    }

    // The user id is an email: never recorded.
    #[tracing::instrument(skip(self, user_id), fields(entity_id = %entity_id, entity_type = ?entity_type), err)]
    async fn mint_edit_receipt<'a>(
        &self,
        user_id: &MacroUserIdStr<'a>,
        entity_id: &str,
        entity_type: AccessEntityType,
    ) -> Result<EditReceipt, Self::Err> {
        match self
            .get_access_level(Some(user_id), entity_id, entity_type)
            .await?
        {
            Some(access_level @ (AccessLevel::Edit | AccessLevel::Owner)) => Ok(access_receipt(
                caller_auth(Some(user_id)),
                entity_id,
                entity_type,
                access_level,
            )?),
            Some(_) | None => anyhow::bail!("Access denied"),
        }
    }

    #[tracing::instrument(skip(self, user_id, document_ids), fields(document_count = document_ids.len()), err)]
    async fn mint_document_view_receipts<'a>(
        &self,
        user_id: &MacroUserIdStr<'a>,
        document_ids: &[Uuid],
    ) -> Result<Vec<ViewReceipt>, Self::Err> {
        let document_ids = document_ids.iter().map(Uuid::to_string).collect::<Vec<_>>();
        let receipts = self
            .entity_access_service
            .generate_document_view_access_receipts(user_id, &document_ids)
            .await?;
        document_ids
            .iter()
            .map(|id| {
                receipts.get(id).cloned().ok_or_else(|| {
                    properties_core::error::PropertiesErr::DependencyAccessDenied.into()
                })
            })
            .collect()
    }
    #[tracing::instrument(skip(self, user_id, document_ids), fields(document_count = document_ids.len()), err)]
    async fn mint_document_edit_receipts<'a>(
        &self,
        user_id: &MacroUserIdStr<'a>,
        document_ids: &[Uuid],
    ) -> Result<Vec<EditReceipt>, Self::Err> {
        let document_ids = document_ids.iter().map(Uuid::to_string).collect::<Vec<_>>();
        let receipts = self
            .entity_access_service
            .generate_document_view_access_receipts(user_id, &document_ids)
            .await?;
        document_edit_receipts(&document_ids, receipts)
    }

    #[tracing::instrument(
        skip_all,
        fields(company_count = company_ids.len(), contact_count = contact_ids.len()),
        err
    )]
    async fn check_crm_reference_visibility<'a>(
        &self,
        user_id: Option<&'a MacroUserIdStr<'a>>,
        company_ids: &[Uuid],
        contact_ids: &[Uuid],
    ) -> Result<(), Self::Err> {
        if permission_queries::has_invisible_private_crm_reference(
            &self.db,
            user_id.map(|id| id.as_ref()),
            company_ids,
            contact_ids,
        )
        .await?
        {
            Err(properties_core::error::PropertiesErr::PermissionDenied.into())
        } else {
            Ok(())
        }
    }

    // User ids are emails: only their count is recorded.
    #[tracing::instrument(skip(self, user_ids), fields(task_id = %task_id, user_count = user_ids.len()), err)]
    async fn grant_permissions_to_task(
        &self,
        user_ids: &[MacroUserIdStr<'_>],
        task_id: &str,
    ) -> Result<(), Self::Err> {
        if user_ids.is_empty() {
            return Ok(());
        }

        // Grant edit permissions to all users
        entity_access_db_utils::upsert_user_entity_access_bulk(
            &mut *self.db.acquire().await?,
            user_ids,
            &macro_uuid::string_to_uuid(task_id).unwrap(),
            entity_kind::EntityType::Document,
            AccessLevel::Edit,
        )
        .await?;

        Ok(())
    }
}
