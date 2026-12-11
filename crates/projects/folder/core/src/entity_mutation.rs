//! Unified entity-mutation capability impls for projects.

use std::collections::HashSet;

use entity_access_core::models::{
    AccessError, EditAccessLevel, EntityAccessReceipt, OwnerAccessLevel,
};
use entity_access_management_core::ports::EntityAccessManagementService;
use entity_kind::{Entity, EntityType};
use entity_mutation_core::{
    DeleteEntityPermanently, EntityMutationEffect, EntityMutationErrorCode, MoveEntity,
    RenameEntity, RestoreEntity, TrashEntity, UpdateEntitySharePolicy,
    capability::MoveEntityRequest, project_refs,
};
use macro_event_broker_core::MacroEventBroker;
use permissions_types::share_permission::UpdateSharePermissionRequestV2;
use project_id::ProjectId;
use shared_types::project::{BasicProject, request::PatchProjectRequestV2};

use super::{
    models::ProjectError,
    ports::{
        BulkUploadRequestPort, FiledItemsUnfiler, ProjectRepo, ProjectSearchIndexer,
        ProjectService, ProjectUploadUrlPort, ShaCounterPort,
    },
    service::ProjectServiceImpl,
};

impl From<ProjectError> for EntityMutationErrorCode {
    fn from(error: ProjectError) -> Self {
        match error {
            error @ ProjectError::NotFound(_) => Self::not_found(rootcause::report!(error)),
            error @ (ProjectError::Unauthorized
            | ProjectError::UnauthorizedWithMessage(_)
            | ProjectError::Forbidden(_)) => Self::forbidden(rootcause::report!(error)),
            error @ (ProjectError::BadRequest(_)
            | ProjectError::NameTooLong { .. }
            | ProjectError::RecursiveNesting
            | ProjectError::NestingTooDeep { .. }) => Self::invalid(rootcause::report!(error)),
            error @ (ProjectError::Conflict(_) | ProjectError::CannotModifyDeleted) => {
                Self::conflict(rootcause::report!(error))
            }
            error @ ProjectError::Internal(_) => Self::internal(rootcause::report!(error)),
        }
    }
}

/// Map an access-domain error onto the public mutation vocabulary.
fn access_error(error: AccessError) -> EntityMutationErrorCode {
    match error {
        error @ (AccessError::Unauthorized | AccessError::UnauthorizedWithMessage(_)) => {
            EntityMutationErrorCode::forbidden(rootcause::report!(error))
        }
        error @ AccessError::NotFound(_) => {
            EntityMutationErrorCode::not_found(rootcause::report!(error))
        }
        error @ AccessError::BadRequest(_) => {
            EntityMutationErrorCode::invalid(rootcause::report!(error))
        }
        error @ (AccessError::Unavailable(_) | AccessError::Internal(_)) => {
            EntityMutationErrorCode::internal(rootcause::report!(error))
        }
    }
}

/// Deduplicate effects while preserving their domain-defined order. A folder
/// tree yields one effect per item, so this stays linear in its size.
fn unique_effects(
    effects: impl IntoIterator<Item = EntityMutationEffect>,
) -> Vec<EntityMutationEffect> {
    let mut seen = HashSet::new();
    effects
        .into_iter()
        .filter(|effect| {
            let key = match effect {
                EntityMutationEffect::Updated(entity) => (false, entity.clone()),
                EntityMutationEffect::Deleted(entity) => (true, entity.clone()),
            };
            seen.insert(key)
        })
        .collect()
}

/// Fetch project metadata; access is enforced separately via receipts.
async fn basic_project<S: ProjectService>(
    service: &S,
    entity: &Entity<'static>,
) -> Result<BasicProject, EntityMutationErrorCode> {
    Ok(service
        .internal_get_basic_project(&ProjectId::from(&*entity.entity_id))
        .await?)
}

impl<R, U, D, Sha, Eam, Idx, Unf, B> RenameEntity
    for ProjectServiceImpl<R, U, D, Sha, Eam, Idx, Unf, B>
where
    R: ProjectRepo,
    U: ProjectUploadUrlPort,
    D: BulkUploadRequestPort,
    Sha: ShaCounterPort,
    Eam: EntityAccessManagementService,
    Idx: ProjectSearchIndexer,
    Unf: FiledItemsUnfiler,
    B: MacroEventBroker,
    Self: ProjectService,
{
    type Receipt = EditAccessLevel;

    async fn rename_entity(
        &self,
        entity: Entity<'static>,
        receipt: EntityAccessReceipt<Self::Receipt>,
        display_name: String,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let project = basic_project(self, &entity).await?;
        let parent_id = project.parent_id.clone();
        let initiative_id = project.initiative_id;
        self.edit_project(
            receipt,
            project,
            PatchProjectRequestV2 {
                name: Some(display_name),
                project_parent_id: None,
                share_permission: None,
            },
        )
        .await?;
        Ok(unique_effects(
            std::iter::once(EntityMutationEffect::updated(entity))
                .chain(initiative_id.map(|id| {
                    EntityMutationEffect::updated(
                        EntityType::Initiative.with_entity_string(id.to_string()),
                    )
                }))
                .chain(
                    project_refs([parent_id])
                        .into_iter()
                        .map(EntityMutationEffect::updated),
                ),
        ))
    }
}

impl<R, U, D, Sha, Eam, Idx, Unf, B> MoveEntity
    for ProjectServiceImpl<R, U, D, Sha, Eam, Idx, Unf, B>
where
    R: ProjectRepo,
    U: ProjectUploadUrlPort,
    D: BulkUploadRequestPort,
    Sha: ShaCounterPort,
    Eam: EntityAccessManagementService,
    Idx: ProjectSearchIndexer,
    Unf: FiledItemsUnfiler,
    B: MacroEventBroker,
    Self: ProjectService,
{
    type Receipt = OwnerAccessLevel;

    async fn move_entity(
        &self,
        request: MoveEntityRequest<Self::Receipt>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let (entity, receipt, project_id) = match request {
            MoveEntityRequest::MoveToRoot { entity, receipt } => (entity, receipt, None),
            MoveEntityRequest::MoveToProject {
                entity,
                receipt,
                project_id,
                project_receipt: _,
            } => (entity, receipt, Some(project_id)),
        };
        let project = basic_project(self, &entity).await?;
        let old_parent_id = project.parent_id.clone();
        let initiative_id = project.initiative_id;
        // Moving requires ownership at the API surface; the edit call itself
        // consumes an edit-level receipt. Self-parenting, cycles, and
        // deleted-state are enforced by the project domain service; an empty
        // parent id means "root".
        let receipt = receipt
            .try_into_requirement::<EditAccessLevel>()
            .map_err(access_error)?;
        self.edit_project(
            receipt,
            project,
            PatchProjectRequestV2 {
                name: None,
                project_parent_id: Some(project_id.clone().unwrap_or_default()),
                share_permission: None,
            },
        )
        .await?;
        Ok(unique_effects(
            std::iter::once(EntityMutationEffect::updated(entity))
                .chain(initiative_id.map(|id| {
                    EntityMutationEffect::updated(
                        EntityType::Initiative.with_entity_string(id.to_string()),
                    )
                }))
                .chain(
                    project_refs([old_parent_id, project_id])
                        .into_iter()
                        .map(EntityMutationEffect::updated),
                ),
        ))
    }
}

impl<R, U, D, Sha, Eam, Idx, Unf, B> UpdateEntitySharePolicy
    for ProjectServiceImpl<R, U, D, Sha, Eam, Idx, Unf, B>
where
    R: ProjectRepo,
    U: ProjectUploadUrlPort,
    D: BulkUploadRequestPort,
    Sha: ShaCounterPort,
    Eam: EntityAccessManagementService,
    Idx: ProjectSearchIndexer,
    Unf: FiledItemsUnfiler,
    B: MacroEventBroker,
    Self: ProjectService,
{
    type Receipt = OwnerAccessLevel;

    async fn update_share_policy(
        &self,
        entity: Entity<'static>,
        receipt: EntityAccessReceipt<Self::Receipt>,
        policy: UpdateSharePermissionRequestV2,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let project = basic_project(self, &entity).await?;
        let receipt = receipt
            .try_into_requirement::<EditAccessLevel>()
            .map_err(access_error)?;
        self.edit_project(
            receipt,
            project,
            PatchProjectRequestV2 {
                name: None,
                project_parent_id: None,
                share_permission: Some(policy),
            },
        )
        .await?;
        Ok(vec![EntityMutationEffect::updated(entity)])
    }
}

impl<R, U, D, Sha, Eam, Idx, Unf, B> TrashEntity
    for ProjectServiceImpl<R, U, D, Sha, Eam, Idx, Unf, B>
where
    R: ProjectRepo,
    U: ProjectUploadUrlPort,
    D: BulkUploadRequestPort,
    Sha: ShaCounterPort,
    Eam: EntityAccessManagementService,
    Idx: ProjectSearchIndexer,
    Unf: FiledItemsUnfiler,
    B: MacroEventBroker,
    Self: ProjectService,
{
    type Receipt = OwnerAccessLevel;

    async fn trash_entity(
        &self,
        entity: Entity<'static>,
        receipt: EntityAccessReceipt<Self::Receipt>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let project = basic_project(self, &entity).await?;
        let parent_id = project.parent_id.clone();
        let actor = receipt
            .get_authenticated_user()
            .map_err(access_error)?
            .to_string();
        let deleted = self.soft_delete_project(receipt, project, actor).await?;
        Ok(unique_effects(
            std::iter::once(EntityMutationEffect::deleted(entity))
                .chain(
                    refs(EntityType::Project, deleted.project_ids)
                        .map(EntityMutationEffect::deleted),
                )
                .chain(
                    refs(EntityType::Document, deleted.document_ids)
                        .map(EntityMutationEffect::deleted),
                )
                .chain(refs(EntityType::Chat, deleted.chat_ids).map(EntityMutationEffect::deleted))
                .chain(
                    deleted
                        .detached_initiative_folders
                        .into_iter()
                        .flat_map(|detached| {
                            [
                                EntityMutationEffect::updated(
                                    EntityType::Project.with_entity_string(detached.folder_id),
                                ),
                                EntityMutationEffect::updated(
                                    EntityType::Initiative
                                        .with_entity_string(detached.initiative_id.to_string()),
                                ),
                            ]
                        }),
                )
                .chain(
                    project_refs([parent_id])
                        .into_iter()
                        .map(EntityMutationEffect::updated),
                ),
        ))
    }
}

impl<R, U, D, Sha, Eam, Idx, Unf, B> RestoreEntity
    for ProjectServiceImpl<R, U, D, Sha, Eam, Idx, Unf, B>
where
    R: ProjectRepo,
    U: ProjectUploadUrlPort,
    D: BulkUploadRequestPort,
    Sha: ShaCounterPort,
    Eam: EntityAccessManagementService,
    Idx: ProjectSearchIndexer,
    Unf: FiledItemsUnfiler,
    B: MacroEventBroker,
    Self: ProjectService,
{
    type Receipt = OwnerAccessLevel;

    async fn restore_entity(
        &self,
        entity: Entity<'static>,
        receipt: EntityAccessReceipt<Self::Receipt>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let project = basic_project(self, &entity).await?;
        let parent_id = project.parent_id.clone();
        let restored = self.revert_delete_project(receipt, project).await?;
        Ok(unique_effects(
            std::iter::once(EntityMutationEffect::updated(entity))
                .chain(
                    refs(EntityType::Project, restored.project_ids)
                        .map(EntityMutationEffect::updated),
                )
                .chain(
                    refs(EntityType::Document, restored.document_ids)
                        .map(EntityMutationEffect::updated),
                )
                .chain(refs(EntityType::Chat, restored.chat_ids).map(EntityMutationEffect::updated))
                .chain(
                    project_refs([parent_id])
                        .into_iter()
                        .map(EntityMutationEffect::updated),
                ),
        ))
    }
}

impl<R, U, D, Sha, Eam, Idx, Unf, B> DeleteEntityPermanently
    for ProjectServiceImpl<R, U, D, Sha, Eam, Idx, Unf, B>
where
    R: ProjectRepo,
    U: ProjectUploadUrlPort,
    D: BulkUploadRequestPort,
    Sha: ShaCounterPort,
    Eam: EntityAccessManagementService,
    Idx: ProjectSearchIndexer,
    Unf: FiledItemsUnfiler,
    B: MacroEventBroker,
    Self: ProjectService,
{
    type Receipt = OwnerAccessLevel;

    async fn delete_entity_permanently(
        &self,
        entity: Entity<'static>,
        receipt: EntityAccessReceipt<Self::Receipt>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let project = basic_project(self, &entity).await?;
        let parent_id = project.parent_id.clone();
        let purged = self.permanently_delete_project(receipt, project).await?;
        Ok(unique_effects(
            std::iter::once(EntityMutationEffect::deleted(entity))
                .chain(
                    refs(EntityType::Project, purged.project_ids)
                        .map(EntityMutationEffect::deleted),
                )
                .chain(
                    refs(
                        EntityType::Document,
                        purged.documents.into_iter().map(|(id, _)| id),
                    )
                    .map(EntityMutationEffect::deleted),
                )
                .chain(refs(EntityType::Chat, purged.chat_ids).map(EntityMutationEffect::deleted))
                .chain(
                    project_refs([parent_id])
                        .into_iter()
                        .map(EntityMutationEffect::updated),
                ),
        ))
    }
}

/// Build entity refs of one kind from raw ids.
fn refs(
    entity_type: EntityType,
    ids: impl IntoIterator<Item = String>,
) -> impl Iterator<Item = Entity<'static>> {
    ids.into_iter()
        .map(move |id| entity_type.with_entity_string(id))
}
