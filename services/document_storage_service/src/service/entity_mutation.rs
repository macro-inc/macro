//! Document-storage router for the unified entity mutation domain port.
//!
//! This service is deliberately thin: each domain crate implements the
//! capability traits in [`entity_mutation_core::capability`] and owns its own
//! mapping onto its service methods, preconditions, and errors. The router
//! resolves access receipts (typed per capability by each impl's associated
//! `Receipt`), enforces the batch contract (ordering, bounded concurrency,
//! partial success), validates cross-domain inputs such as move targets, and
//! dispatches each item to the owning domain. The per-kind support matrix is
//! encoded as exhaustive matches, so adding an [`EntityType`] fails
//! compilation here until every capability decides whether to support it.
//!
//! Access-level requirements deliberately mirror the legacy REST handlers
//! for each entity kind, including their asymmetries (for example, call
//! permanent-deletion requires `Edit` while other kinds require `Owner`,
//! and chat rename/move require `Owner` while documents require `Edit`).
//! The requirement lives on each domain impl's associated `Receipt` type;
//! do not "normalize" a level without an explicit product decision.

use std::{future::Future, sync::Arc};

use ai_chat_core::ports::ChatService;
use call_core::ports::CallService;
use channels_core::ports::ChannelService;
use databases_core::ports::DatabasesService;
use documents_core::ports::DocumentService;
use email_core::ports::EmailService;
use entity_kind::{Entity, EntityAppearance, EntityType};
use entity_mutation_core::{
    DeleteEntityPermanently, DuplicateEntity, DuplicateEntityRequest, EntityMutationActor,
    EntityMutationEffect, EntityMutationErrorCode, EntityMutationService, EntityMutationSuccess,
    MoveEntity, MoveEntityRequest, MutateEntitiesResult, RenameEntity, RenameEntityRequest,
    RestoreEntity, TrashEntity, UpdateEntitySharePolicy, UpdateEntitySharePolicyRequest,
    capability::MoveEntityRequest as CapabilityMoveEntityRequest,
};
use entity_registry_core::PurgeOwnedEntity;
use futures::{StreamExt, stream};
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::{
    UpdateSharePermissionRequestV2, access_level::AccessLevel,
};
use tracing::Instrument;
use {
    entity_access_core::models::AccessError, entity_access_core::models::EditAccessLevel,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::OwnerAccessLevel,
    entity_access_core::models::RequiredPermission, entity_access_core::ports::EntityAccessService,
};
use {folder_core::duplicate::ProjectDuplicator, folder_core::ports::ProjectService};
use {
    project_core::models::{InitiativeError, InitiativeId, UpdateInitiativeRequest},
    project_core::ports::InitiativeService,
};

use project_contents::DssProjectContents;

mod project_contents;
#[cfg(test)]
mod test;

/// Upper bound on how many items of one batch run against downstream
/// services at once. `buffered` preserves input order, so results still map
/// one-to-one onto inputs.
const MAX_CONCURRENT_ENTITY_MUTATIONS: usize = 16;

/// Error returned by [`EntityLifecycleService`] operations.
#[derive(Debug, thiserror::Error)]
pub enum LifecycleError {
    /// The requested entity does not exist.
    #[error("entity not found")]
    NotFound,
    /// The request violates an input invariant.
    #[error("invalid lifecycle input: {0}")]
    InvalidInput(String),
    /// Infrastructure or persistence failed.
    #[error("internal lifecycle failure: {0}")]
    Internal(rootcause::Report),
}

/// A channel grant the thread owner can see in the sharing roster.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ThreadChannelShare {
    /// The channel with access to the thread.
    pub channel_id: uuid::Uuid,
    /// The access level granted to the channel.
    pub access_level: AccessLevel,
    /// The channel's configured name, if it has one.
    pub channel_name: Option<String>,
    /// Whether the share is with a conversation or a group.
    pub channel_type: channels_core::models::ChannelType,
}

/// Document and email-thread mutations still orchestrated directly against
/// persistence instead of a domain service.
///
/// Each method should migrate behind the domain port that owns its entity
/// kind and become a capability-trait impl there (projects already
/// graduated); delete this trait once it is empty.
pub trait EntityLifecycleService: Send + Sync + 'static {
    /// Read explicit thread grants to channels the user currently participates in.
    fn thread_channel_shares(
        &self,
        thread_id: uuid::Uuid,
        viewer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<ThreadChannelShare>, LifecycleError>> + Send;

    /// Update an email thread's share policy.
    fn update_thread_share_policy(
        &self,
        actor: &EntityMutationActor,
        entity: &Entity<'static>,
        policy: UpdateSharePermissionRequestV2,
    ) -> impl Future<Output = Result<Vec<Entity<'static>>, LifecycleError>> + Send;
    /// Restore a document.
    fn restore_document(
        &self,
        actor: &EntityMutationActor,
        entity: &Entity<'static>,
    ) -> impl Future<Output = Result<Vec<Entity<'static>>, LifecycleError>> + Send;
    /// Permanently delete a document.
    fn delete_document_permanently(
        &self,
        actor: &EntityMutationActor,
        entity: &Entity<'static>,
    ) -> impl Future<Output = Result<Vec<Entity<'static>>, LifecycleError>> + Send;
}

/// Result of one mutation routed by this service.
type EntityMutationResult = MutateEntitiesResult;

/// Map an access failure on the requested entity onto the public vocabulary.
fn access_failure(error: AccessError) -> EntityMutationErrorCode {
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

/// Map an access failure on the target project of a move.
fn target_project_failure(error: AccessError) -> EntityMutationErrorCode {
    access_failure(error)
}

/// Map initiative appearance errors onto the shared mutation vocabulary.
fn initiative_failure(error: InitiativeError) -> EntityMutationErrorCode {
    match error {
        error @ InitiativeError::NotFound => {
            EntityMutationErrorCode::not_found(rootcause::report!(error))
        }
        error @ (InitiativeError::Unauthorized | InitiativeError::Forbidden(_)) => {
            EntityMutationErrorCode::forbidden(rootcause::report!(error))
        }
        error @ (InitiativeError::BadRequest(_) | InitiativeError::NameTooLong { .. }) => {
            EntityMutationErrorCode::invalid(rootcause::report!(error))
        }
        error @ InitiativeError::Conflict(_) => {
            EntityMutationErrorCode::conflict(rootcause::report!(error))
        }
        error @ InitiativeError::Internal(_) => {
            EntityMutationErrorCode::internal(rootcause::report!(error))
        }
    }
}

/// Map a lifecycle-port failure onto the public vocabulary.
fn lifecycle_failure(error: LifecycleError) -> EntityMutationErrorCode {
    match error {
        LifecycleError::NotFound => {
            EntityMutationErrorCode::not_found(rootcause::report!(LifecycleError::NotFound))
        }
        LifecycleError::InvalidInput(message) => EntityMutationErrorCode::invalid(
            rootcause::report!(LifecycleError::InvalidInput(message)),
        ),
        LifecycleError::Internal(report) => {
            EntityMutationErrorCode::internal(rootcause::report!(LifecycleError::Internal(report)))
        }
    }
}

/// Build an unsupported-operation result for an entity.
fn unsupported(entity: Entity<'static>, operation: &'static str) -> EntityMutationResult {
    Err(EntityMutationErrorCode::unsupported(
        rootcause::report!(entity).attach(operation),
    ))
}

/// Wrap domain-classified effects in the unified success result.
fn success(effects: Vec<EntityMutationEffect>) -> EntityMutationResult {
    Ok(EntityMutationSuccess { effects })
}

async fn collect_ordered<F>(futures: impl IntoIterator<Item = F>) -> Vec<EntityMutationResult>
where
    F: Future<Output = EntityMutationResult>,
{
    stream::iter(futures)
        .buffered(MAX_CONCURRENT_ENTITY_MUTATIONS)
        .collect()
        .await
}

/// Run a mutation on its own task and wait for it. If the request is dropped
/// while it runs, the task carries on to completion instead of being cancelled
/// partway.
async fn run_on_own_task<F>(work: F) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode>
where
    F: Future<Output = Result<Vec<EntityMutationEffect>, EntityMutationErrorCode>> + Send + 'static,
{
    tokio::spawn(agent_attribution::context::capture(work.in_current_span()))
        .await
        .map_err(|error| EntityMutationErrorCode::internal(rootcause::report!(error)))?
}

/// Unified entity mutation router wired from the domain services.
#[derive(Clone)]
pub struct DssEntityMutationService<D, H, C, K, E, P, Databases, Forms, A, L, I> {
    documents: Arc<D>,
    chats: Arc<H>,
    channels: Arc<C>,
    calls: Arc<K>,
    email: Arc<E>,
    projects: Arc<P>,
    databases: Arc<Databases>,
    forms: Arc<Forms>,
    access: Arc<A>,
    lifecycle: Arc<L>,
    initiatives: Arc<I>,
}

impl<D, H, C, K, E, P, Databases, Forms, A, L, I>
    DssEntityMutationService<D, H, C, K, E, P, Databases, Forms, A, L, I>
{
    /// Compose the unified mutation router from domain services.
    #[expect(
        clippy::too_many_arguments,
        reason = "composition root wiring: one dependency per domain"
    )]
    pub fn new(
        documents: Arc<D>,
        chats: Arc<H>,
        channels: Arc<C>,
        calls: Arc<K>,
        email: Arc<E>,
        projects: Arc<P>,
        databases: Arc<Databases>,
        forms: Arc<Forms>,
        access: Arc<A>,
        lifecycle: Arc<L>,
        initiatives: Arc<I>,
    ) -> Self {
        Self {
            documents,
            chats,
            channels,
            calls,
            email,
            projects,
            databases,
            forms,
            access,
            lifecycle,
            initiatives,
        }
    }

    /// Return the thread owner's active channel shares.
    pub async fn thread_channel_shares(
        &self,
        owner: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<Vec<ThreadChannelShare>, EntityMutationErrorCode>
    where
        L: EntityLifecycleService,
    {
        let viewer = owner.get_authenticated_user().map_err(access_failure)?;
        let thread_id = uuid::Uuid::parse_str(&owner.entity().entity_id)
            .map_err(|error| lifecycle_failure(LifecycleError::InvalidInput(error.to_string())))?;

        self.lifecycle
            .thread_channel_shares(thread_id, viewer)
            .await
            .map_err(lifecycle_failure)
    }
}

impl<D, H, C, K, E, P, Databases, Forms, A, L, I>
    DssEntityMutationService<D, H, C, K, E, P, Databases, Forms, A, L, I>
where
    D: DocumentService
        + RenameEntity
        + MoveEntity
        + UpdateEntitySharePolicy
        + TrashEntity
        + DuplicateEntity,
    H: ChatService
        + RenameEntity
        + MoveEntity
        + UpdateEntitySharePolicy
        + TrashEntity
        + RestoreEntity
        + DeleteEntityPermanently
        + DuplicateEntity,
    C: ChannelService + RenameEntity + DeleteEntityPermanently,
    K: CallService + RenameEntity + UpdateEntitySharePolicy + DeleteEntityPermanently,
    E: EmailService + MoveEntity,
    P: ProjectService
        + RenameEntity
        + MoveEntity
        + UpdateEntitySharePolicy
        + TrashEntity
        + RestoreEntity
        + DeleteEntityPermanently
        + PurgeOwnedEntity,
    Databases: DatabasesService
        + RenameEntity
        + MoveEntity
        + DuplicateEntity
        + TrashEntity
        + RestoreEntity
        + DeleteEntityPermanently,
    Forms: RenameEntity
        + MoveEntity
        + TrashEntity
        + RestoreEntity
        + DeleteEntityPermanently
        + Send
        + Sync
        + 'static,
    A: EntityAccessService,
    L: EntityLifecycleService,
    I: InitiativeService,
{
    /// Resolve the access receipt a capability impl requires.
    async fn receipt<T: RequiredPermission>(
        &self,
        actor: &EntityMutationActor,
        entity: &Entity<'static>,
    ) -> Result<EntityAccessReceipt<T>, EntityMutationErrorCode> {
        self.access
            .generate_entity_access_receipt::<T>(
                &actor.user_id,
                actor.organization_id,
                &entity.entity_id,
                entity.entity_type,
            )
            .await
            .map_err(access_failure)
    }

    /// Require edit access on the target project of a move.
    async fn target_project(
        &self,
        actor: &EntityMutationActor,
        project_id: &str,
    ) -> Result<EntityAccessReceipt<EditAccessLevel>, EntityMutationErrorCode> {
        self.access
            .generate_entity_access_receipt::<EditAccessLevel>(
                &actor.user_id,
                actor.organization_id,
                project_id,
                EntityType::Project,
            )
            .await
            .map_err(target_project_failure)
    }

    /// Resolve a receipt and dispatch a rename to the owning domain.
    async fn rename_with<S: RenameEntity>(
        &self,
        service: &S,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
        display_name: String,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self.receipt::<S::Receipt>(actor, requested).await?;
        service
            .rename_entity(requested.clone(), receipt, display_name)
            .await
    }

    /// Resolve receipts and dispatch a move to the owning domain.
    async fn move_with<S: MoveEntity>(
        &self,
        service: &S,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
        project_id: Option<String>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self.receipt::<S::Receipt>(actor, requested).await?;
        let request = match project_id {
            Some(project_id) => {
                let project_receipt = self.target_project(actor, &project_id).await?;
                CapabilityMoveEntityRequest::MoveToProject {
                    entity: requested.clone(),
                    receipt,
                    project_id,
                    project_receipt,
                }
            }
            None => CapabilityMoveEntityRequest::MoveToRoot {
                entity: requested.clone(),
                receipt,
            },
        };
        service.move_entity(request).await
    }

    /// Resolve a receipt and dispatch a share-policy update.
    async fn share_with<S: UpdateEntitySharePolicy>(
        &self,
        service: &S,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
        policy: UpdateSharePermissionRequestV2,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self.receipt::<S::Receipt>(actor, requested).await?;
        service
            .update_share_policy(requested.clone(), receipt, policy)
            .await
    }

    /// Resolve a receipt and dispatch a trash operation.
    async fn trash_with<S: TrashEntity>(
        &self,
        service: &S,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self.receipt::<S::Receipt>(actor, requested).await?;
        service.trash_entity(requested.clone(), receipt).await
    }

    /// Resolve a receipt and dispatch a restore operation.
    async fn restore_with<S: RestoreEntity>(
        &self,
        service: &S,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self.receipt::<S::Receipt>(actor, requested).await?;
        service.restore_entity(requested.clone(), receipt).await
    }

    /// Resolve a receipt and dispatch a permanent deletion.
    async fn delete_with<S: DeleteEntityPermanently>(
        &self,
        service: &S,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self.receipt::<S::Receipt>(actor, requested).await?;
        service
            .delete_entity_permanently(requested.clone(), receipt)
            .await
    }

    /// Resolve a receipt and dispatch a duplication.
    async fn duplicate_with<S: DuplicateEntity>(
        &self,
        service: &S,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
        display_name: Option<String>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self.receipt::<S::Receipt>(actor, requested).await?;
        service
            .duplicate_entity(
                requested.clone(),
                receipt,
                actor.user_id.clone(),
                display_name,
            )
            .await
    }

    #[tracing::instrument(skip_all, fields(entity_type = %request.entity.entity_type, entity_id = %request.entity.entity_id))]
    async fn rename_one(
        &self,
        actor: &EntityMutationActor,
        request: RenameEntityRequest,
    ) -> EntityMutationResult {
        let RenameEntityRequest {
            entity: requested,
            display_name,
        } = request;
        let result = match requested.entity_type {
            EntityType::Document => {
                self.rename_with(&*self.documents, actor, &requested, display_name)
                    .await
            }
            EntityType::Chat => {
                self.rename_with(&*self.chats, actor, &requested, display_name)
                    .await
            }
            EntityType::Channel => {
                self.rename_with(&*self.channels, actor, &requested, display_name)
                    .await
            }
            EntityType::Call => {
                self.rename_with(&*self.calls, actor, &requested, display_name)
                    .await
            }
            EntityType::Project => {
                self.rename_with(&*self.projects, actor, &requested, display_name)
                    .await
            }
            EntityType::Database => {
                self.rename_with(&*self.databases, actor, &requested, display_name)
                    .await
            }
            EntityType::Form => {
                self.rename_with(&*self.forms, actor, &requested, display_name)
                    .await
            }
            EntityType::Initiative => {
                self.rename_initiative(actor, &requested, display_name)
                    .await
            }
            EntityType::User
            | EntityType::Team
            | EntityType::ChannelMessage
            | EntityType::EmailThread
            | EntityType::ForeignEntity
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::CrmPipeline
            | EntityType::CalendarEvent
            | EntityType::Reminder
            | EntityType::Skill
            | EntityType::AgentSession
            | EntityType::ScheduledAction
            | EntityType::Harness
            | EntityType::DatabaseRow
            | EntityType::ExternalChat => {
                return unsupported(requested, "rename");
            }
        };
        result.and_then(success)
    }

    #[tracing::instrument(skip_all, fields(entity_type = %request.entity.entity_type, entity_id = %request.entity.entity_id))]
    async fn move_one(
        &self,
        actor: &EntityMutationActor,
        request: MoveEntityRequest,
    ) -> EntityMutationResult {
        let MoveEntityRequest {
            entity: requested,
            project_id,
        } = request;
        let result = match requested.entity_type {
            EntityType::Document => {
                self.move_with(&*self.documents, actor, &requested, project_id)
                    .await
            }
            EntityType::Chat => {
                self.move_with(&*self.chats, actor, &requested, project_id)
                    .await
            }
            EntityType::EmailThread => {
                self.move_with(&*self.email, actor, &requested, project_id)
                    .await
            }
            EntityType::Project => {
                self.move_with(&*self.projects, actor, &requested, project_id)
                    .await
            }
            EntityType::Database => {
                self.move_with(&*self.databases, actor, &requested, project_id)
                    .await
            }
            EntityType::Form => {
                self.move_with(&*self.forms, actor, &requested, project_id)
                    .await
            }
            EntityType::Initiative => self.move_initiative(actor, &requested, project_id).await,
            EntityType::User
            | EntityType::Team
            | EntityType::Channel
            | EntityType::ChannelMessage
            | EntityType::Call
            | EntityType::ForeignEntity
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::CrmPipeline
            | EntityType::CalendarEvent
            | EntityType::Reminder
            | EntityType::Skill
            | EntityType::AgentSession
            | EntityType::ScheduledAction
            | EntityType::Harness
            | EntityType::ExternalChat
            | EntityType::DatabaseRow => {
                return unsupported(requested, "move");
            }
        };
        result.and_then(success)
    }

    #[tracing::instrument(skip_all, fields(entity_type = %request.entity.entity_type, entity_id = %request.entity.entity_id))]
    async fn update_share_policy_one(
        &self,
        actor: &EntityMutationActor,
        request: UpdateEntitySharePolicyRequest,
    ) -> EntityMutationResult {
        let UpdateEntitySharePolicyRequest {
            entity: requested,
            policy,
        } = request;
        let result = match requested.entity_type {
            EntityType::Document => {
                self.share_with(&*self.documents, actor, &requested, policy)
                    .await
            }
            EntityType::Chat => {
                self.share_with(&*self.chats, actor, &requested, policy)
                    .await
            }
            EntityType::Call => {
                self.share_with(&*self.calls, actor, &requested, policy)
                    .await
            }
            EntityType::Project => {
                self.share_with(&*self.projects, actor, &requested, policy)
                    .await
            }
            EntityType::EmailThread => self.share_email_thread(actor, &requested, policy).await,
            // Channels grant access through participant roles and channel
            // messages inherit from their channel; neither has a share policy.
            EntityType::User
            | EntityType::Team
            | EntityType::Channel
            | EntityType::ChannelMessage
            | EntityType::ForeignEntity
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::CrmPipeline
            | EntityType::CalendarEvent
            | EntityType::Reminder
            | EntityType::Skill
            | EntityType::AgentSession
            | EntityType::ScheduledAction
            | EntityType::Harness
            | EntityType::Initiative
            // Databases are shared by granting access directly; they carry no
            // public/channel share policy.
            | EntityType::Database
            | EntityType::ExternalChat
            | EntityType::Form
            | EntityType::DatabaseRow => {
                return unsupported(requested, "share policy updates");
            }
        };
        result.and_then(success)
    }

    /// Rename an initiative and report both the initiative and its backing folder as updated.
    async fn rename_initiative(
        &self,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
        display_name: String,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self.receipt::<EditAccessLevel>(actor, requested).await?;
        let updated = self
            .initiatives
            .update(
                receipt,
                UpdateInitiativeRequest {
                    name: Some(display_name),
                    ..Default::default()
                },
            )
            .await
            .map_err(initiative_failure)?;
        let mut effects = vec![EntityMutationEffect::updated(requested.clone())];
        if let Some(folder_id) = updated.folder_id {
            effects.push(EntityMutationEffect::updated(
                EntityType::Project.with_entity_string(folder_id.to_string()),
            ));
        }
        if let Some(parent_id) = updated.parent_folder_id {
            effects.push(EntityMutationEffect::updated(
                EntityType::Project.with_entity_string(parent_id.to_string()),
            ));
        }
        Ok(effects)
    }

    /// Move an initiative into a Drive folder (or to Drive root when `project_id` is `None`).
    async fn move_initiative(
        &self,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
        project_id: Option<String>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self.receipt::<OwnerAccessLevel>(actor, requested).await?;
        let target_folder_id = match project_id {
            Some(ref id) => {
                let _target_receipt = self.target_project(actor, id).await?;
                let parsed = uuid::Uuid::parse_str(id)
                    .map_err(|error| EntityMutationErrorCode::invalid(rootcause::report!(error)))?;
                Some(parsed)
            }
            None => None,
        };
        let initiative_id = requested
            .entity_id
            .parse::<InitiativeId>()
            .map_err(|error| EntityMutationErrorCode::invalid(rootcause::report!(error)))?;
        let previous = self
            .initiatives
            .internal_get_basic(initiative_id)
            .await
            .map_err(initiative_failure)?;
        let edit_receipt = receipt
            .try_into_requirement::<EditAccessLevel>()
            .map_err(access_failure)?;
        let updated = self
            .initiatives
            .update(
                edit_receipt,
                UpdateInitiativeRequest {
                    parent_folder_id: Some(target_folder_id),
                    ..Default::default()
                },
            )
            .await
            .map_err(initiative_failure)?;
        let mut effects = vec![EntityMutationEffect::updated(requested.clone())];
        if let Some(folder_id) = updated.folder_id {
            effects.push(EntityMutationEffect::updated(
                EntityType::Project.with_entity_string(folder_id.to_string()),
            ));
        }
        if let Some(old_parent) = previous.parent_folder_id {
            effects.push(EntityMutationEffect::updated(
                EntityType::Project.with_entity_string(old_parent.to_string()),
            ));
        }
        if let Some(new_parent) = updated.parent_folder_id
            && Some(new_parent) != previous.parent_folder_id
        {
            effects.push(EntityMutationEffect::updated(
                EntityType::Project.with_entity_string(new_parent.to_string()),
            ));
        }
        Ok(effects)
    }

    /// Email threads still update share policy through the lifecycle port.
    async fn share_email_thread(
        &self,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
        policy: UpdateSharePermissionRequestV2,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        self.receipt::<entity_access_core::models::OwnerAccessLevel>(actor, requested)
            .await?;
        let affected = self
            .lifecycle
            .update_thread_share_policy(actor, requested, policy)
            .await
            .map_err(lifecycle_failure)?;
        Ok(
            std::iter::once(EntityMutationEffect::updated(requested.clone()))
                .chain(affected.into_iter().map(EntityMutationEffect::updated))
                .collect(),
        )
    }

    #[tracing::instrument(skip_all, fields(entity_type = %requested.entity_type, entity_id = %requested.entity_id))]
    async fn trash_one(
        &self,
        actor: &EntityMutationActor,
        requested: Entity<'static>,
    ) -> EntityMutationResult {
        let result = match requested.entity_type {
            EntityType::Document => self.trash_with(&*self.documents, actor, &requested).await,
            EntityType::Chat => self.trash_with(&*self.chats, actor, &requested).await,
            EntityType::Project => self.trash_project(actor, &requested).await,
            EntityType::Database => self.trash_with(&*self.databases, actor, &requested).await,
            EntityType::Form => self.trash_with(&*self.forms, actor, &requested).await,
            EntityType::User
            | EntityType::Team
            | EntityType::Channel
            | EntityType::ChannelMessage
            | EntityType::EmailThread
            | EntityType::Call
            | EntityType::ForeignEntity
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::CrmPipeline
            | EntityType::CalendarEvent
            | EntityType::Reminder
            | EntityType::Skill
            | EntityType::AgentSession
            | EntityType::ScheduledAction
            | EntityType::Harness
            | EntityType::DatabaseRow
            | EntityType::Initiative
            | EntityType::ExternalChat => {
                return unsupported(requested, "trash");
            }
        };
        result.and_then(success)
    }

    #[tracing::instrument(skip_all, fields(entity_type = %requested.entity_type, entity_id = %requested.entity_id))]
    async fn restore_one(
        &self,
        actor: &EntityMutationActor,
        requested: Entity<'static>,
    ) -> EntityMutationResult {
        let result = match requested.entity_type {
            EntityType::Document => self.restore_document(actor, &requested).await,
            EntityType::Chat => self.restore_with(&*self.chats, actor, &requested).await,
            EntityType::Project => self.restore_project(actor, &requested).await,
            EntityType::Database => self.restore_with(&*self.databases, actor, &requested).await,
            EntityType::Form => self.restore_with(&*self.forms, actor, &requested).await,
            EntityType::User
            | EntityType::Team
            | EntityType::Channel
            | EntityType::ChannelMessage
            | EntityType::EmailThread
            | EntityType::Call
            | EntityType::ForeignEntity
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::CrmPipeline
            | EntityType::CalendarEvent
            | EntityType::Reminder
            | EntityType::Skill
            | EntityType::AgentSession
            | EntityType::ScheduledAction
            | EntityType::Harness
            | EntityType::DatabaseRow
            | EntityType::Initiative
            | EntityType::ExternalChat => {
                return unsupported(requested, "restore");
            }
        };
        result.and_then(success)
    }

    /// Documents still restore through the lifecycle port.
    async fn restore_document(
        &self,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        self.receipt::<entity_access_core::models::OwnerAccessLevel>(actor, requested)
            .await?;
        let affected = self
            .lifecycle
            .restore_document(actor, requested)
            .await
            .map_err(lifecycle_failure)?;
        Ok(
            std::iter::once(EntityMutationEffect::updated(requested.clone()))
                .chain(affected.into_iter().map(EntityMutationEffect::updated))
                .collect(),
        )
    }

    #[tracing::instrument(skip_all, fields(entity_type = %requested.entity_type, entity_id = %requested.entity_id))]
    async fn delete_permanently_one(
        &self,
        actor: &EntityMutationActor,
        requested: Entity<'static>,
    ) -> EntityMutationResult {
        let result = match requested.entity_type {
            EntityType::Document => self.delete_document_permanently(actor, &requested).await,
            EntityType::Chat => self.delete_with(&*self.chats, actor, &requested).await,
            EntityType::Channel => self.delete_with(&*self.channels, actor, &requested).await,
            EntityType::Call => self.delete_with(&*self.calls, actor, &requested).await,
            EntityType::Project => self.delete_project_permanently(actor, &requested).await,
            EntityType::Database => self.delete_with(&*self.databases, actor, &requested).await,
            EntityType::Form => self.delete_with(&*self.forms, actor, &requested).await,
            EntityType::User
            | EntityType::Team
            | EntityType::ChannelMessage
            | EntityType::EmailThread
            | EntityType::ForeignEntity
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::CrmPipeline
            | EntityType::CalendarEvent
            | EntityType::Reminder
            | EntityType::Skill
            | EntityType::AgentSession
            | EntityType::ScheduledAction
            | EntityType::Harness
            | EntityType::DatabaseRow
            | EntityType::Initiative
            | EntityType::ExternalChat => {
                return unsupported(requested, "permanent deletion");
            }
        };
        result.and_then(success)
    }

    /// Documents still delete permanently through the lifecycle port.
    async fn delete_document_permanently(
        &self,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        self.receipt::<entity_access_core::models::OwnerAccessLevel>(actor, requested)
            .await?;
        let affected = self
            .lifecycle
            .delete_document_permanently(actor, requested)
            .await
            .map_err(lifecycle_failure)?;
        Ok(
            std::iter::once(EntityMutationEffect::deleted(requested.clone()))
                .chain(affected.into_iter().map(EntityMutationEffect::updated))
                .collect(),
        )
    }

    /// Duplicate a folder with its subfolders, documents, and chats. The copy
    /// runs on its own task, so a dropped request cannot stop it between
    /// creating the copy and discarding a failed one.
    async fn duplicate_project(
        &self,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
        display_name: Option<String>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let duplicator = ProjectDuplicator::new(
            Arc::clone(&self.projects),
            DssProjectContents {
                documents: Arc::clone(&self.documents),
                chats: Arc::clone(&self.chats),
                access: Arc::clone(&self.access),
                lifecycle: Arc::clone(&self.lifecycle),
                actor: actor.clone(),
            },
        );
        let receipt = self.receipt(actor, requested).await?;
        let requested = requested.clone();
        let user_id = actor.user_id.clone();
        run_on_own_task(async move {
            duplicator
                .duplicate_entity(requested, receipt, user_id, display_name)
                .await
        })
        .await
    }

    /// Trash a folder with everything in it. Folder trash, restore and purge
    /// write every item in the tree, so they run on their own task: a dropped
    /// request then cannot roll the work back, or stop a purge between its
    /// commit and the document cleanup that follows it.
    async fn trash_project(
        &self,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self
            .receipt::<<P as TrashEntity>::Receipt>(actor, requested)
            .await?;
        let projects = Arc::clone(&self.projects);
        let requested = requested.clone();
        run_on_own_task(async move { projects.trash_entity(requested, receipt).await }).await
    }

    /// Restore a trashed folder tree on its own task, like [`Self::trash_project`].
    async fn restore_project(
        &self,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self
            .receipt::<<P as RestoreEntity>::Receipt>(actor, requested)
            .await?;
        let projects = Arc::clone(&self.projects);
        let requested = requested.clone();
        run_on_own_task(async move { projects.restore_entity(requested, receipt).await }).await
    }

    /// Permanently delete a trashed folder tree on its own task, like
    /// [`Self::trash_project`].
    async fn delete_project_permanently(
        &self,
        actor: &EntityMutationActor,
        requested: &Entity<'static>,
    ) -> Result<Vec<EntityMutationEffect>, EntityMutationErrorCode> {
        let receipt = self
            .receipt::<<P as DeleteEntityPermanently>::Receipt>(actor, requested)
            .await?;
        let projects = Arc::clone(&self.projects);
        let requested = requested.clone();
        run_on_own_task(async move { projects.delete_entity_permanently(requested, receipt).await })
            .await
    }

    #[tracing::instrument(skip_all, fields(entity_type = %request.entity.entity_type, entity_id = %request.entity.entity_id))]
    async fn duplicate_one(
        &self,
        actor: &EntityMutationActor,
        request: DuplicateEntityRequest,
    ) -> EntityMutationResult {
        let DuplicateEntityRequest {
            entity: requested,
            display_name,
        } = request;
        let result = match requested.entity_type {
            EntityType::Document => {
                self.duplicate_with(&*self.documents, actor, &requested, display_name)
                    .await
            }
            EntityType::Chat => {
                self.duplicate_with(&*self.chats, actor, &requested, display_name)
                    .await
            }
            EntityType::Project => {
                self.duplicate_project(actor, &requested, display_name)
                    .await
            }
            EntityType::Database => {
                self.duplicate_with(&*self.databases, actor, &requested, display_name)
                    .await
            }
            EntityType::User
            | EntityType::Team
            | EntityType::Channel
            | EntityType::ChannelMessage
            | EntityType::EmailThread
            | EntityType::Call
            | EntityType::ForeignEntity
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::CrmPipeline
            | EntityType::CalendarEvent
            | EntityType::Reminder
            | EntityType::Skill
            | EntityType::AgentSession
            | EntityType::ScheduledAction
            | EntityType::Harness
            | EntityType::Initiative
            | EntityType::ExternalChat
            | EntityType::Form
            | EntityType::DatabaseRow => {
                return unsupported(requested, "duplication");
            }
        };
        result.and_then(success)
    }
}

impl<D, H, C, K, E, P, Databases, Forms, A, L, I> EntityMutationService
    for DssEntityMutationService<D, H, C, K, E, P, Databases, Forms, A, L, I>
where
    D: DocumentService
        + RenameEntity
        + MoveEntity
        + UpdateEntitySharePolicy
        + TrashEntity
        + DuplicateEntity,
    H: ChatService
        + RenameEntity
        + MoveEntity
        + UpdateEntitySharePolicy
        + TrashEntity
        + RestoreEntity
        + DeleteEntityPermanently
        + DuplicateEntity,
    C: ChannelService + RenameEntity + DeleteEntityPermanently,
    K: CallService + RenameEntity + UpdateEntitySharePolicy + DeleteEntityPermanently,
    E: EmailService + MoveEntity,
    P: ProjectService
        + RenameEntity
        + MoveEntity
        + UpdateEntitySharePolicy
        + TrashEntity
        + RestoreEntity
        + DeleteEntityPermanently
        + PurgeOwnedEntity,
    Databases: DatabasesService
        + RenameEntity
        + MoveEntity
        + DuplicateEntity
        + TrashEntity
        + RestoreEntity
        + DeleteEntityPermanently,
    Forms: RenameEntity
        + MoveEntity
        + TrashEntity
        + RestoreEntity
        + DeleteEntityPermanently
        + Send
        + Sync
        + 'static,
    A: EntityAccessService,
    L: EntityLifecycleService,
    I: InitiativeService,
{
    async fn set_appearance(
        &self,
        actor: EntityMutationActor,
        entity: Entity<'static>,
        appearance: EntityAppearance,
    ) -> EntityMutationResult {
        match entity.entity_type {
            EntityType::Document => {
                let receipt = self.receipt::<EditAccessLevel>(&actor, &entity).await?;
                self.documents.set_appearance(receipt, appearance).await?;
            }
            EntityType::Initiative => {
                let receipt = self.receipt::<EditAccessLevel>(&actor, &entity).await?;
                self.initiatives
                    .set_appearance(receipt, appearance)
                    .await
                    .map_err(initiative_failure)?;
                let mut effects = vec![EntityMutationEffect::updated(entity.clone())];
                if let Ok(initiative_id) = entity.entity_id.parse::<InitiativeId>()
                    && let Ok(basic) = self.initiatives.internal_get_basic(initiative_id).await
                    && let Some(folder_id) = basic.folder_id
                {
                    effects.push(EntityMutationEffect::updated(
                        EntityType::Project.with_entity_string(folder_id.to_string()),
                    ));
                }
                return success(effects);
            }
            EntityType::User
            | EntityType::Team
            | EntityType::Project
            | EntityType::Chat
            | EntityType::Channel
            | EntityType::ChannelMessage
            | EntityType::EmailThread
            | EntityType::Call
            | EntityType::ForeignEntity
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::CrmPipeline
            | EntityType::CalendarEvent
            | EntityType::Reminder
            | EntityType::Skill
            | EntityType::AgentSession
            | EntityType::ScheduledAction
            | EntityType::Harness
            | EntityType::Database
            | EntityType::DatabaseRow
            | EntityType::Form
            | EntityType::ExternalChat => return unsupported(entity, "appearance"),
        }
        success(vec![EntityMutationEffect::updated(entity)])
    }

    async fn rename_entities(
        &self,
        actor: EntityMutationActor,
        requests: Vec<RenameEntityRequest>,
    ) -> Vec<EntityMutationResult> {
        collect_ordered(
            requests
                .into_iter()
                .map(|request| self.rename_one(&actor, request)),
        )
        .await
    }

    async fn move_entities(
        &self,
        actor: EntityMutationActor,
        requests: Vec<MoveEntityRequest>,
    ) -> Vec<EntityMutationResult> {
        collect_ordered(
            requests
                .into_iter()
                .map(|request| self.move_one(&actor, request)),
        )
        .await
    }

    async fn update_share_policies(
        &self,
        actor: EntityMutationActor,
        requests: Vec<UpdateEntitySharePolicyRequest>,
    ) -> Vec<EntityMutationResult> {
        collect_ordered(
            requests
                .into_iter()
                .map(|request| self.update_share_policy_one(&actor, request)),
        )
        .await
    }

    async fn trash_entities(
        &self,
        actor: EntityMutationActor,
        entities: Vec<Entity<'static>>,
    ) -> Vec<EntityMutationResult> {
        let mut futures = Vec::with_capacity(entities.len());
        for entity in entities {
            futures.push(self.trash_one(&actor, entity));
        }
        collect_ordered(futures).await
    }

    async fn restore_entities(
        &self,
        actor: EntityMutationActor,
        entities: Vec<Entity<'static>>,
    ) -> Vec<EntityMutationResult> {
        let mut futures = Vec::with_capacity(entities.len());
        for entity in entities {
            futures.push(self.restore_one(&actor, entity));
        }
        collect_ordered(futures).await
    }

    async fn delete_entities_permanently(
        &self,
        actor: EntityMutationActor,
        entities: Vec<Entity<'static>>,
    ) -> Vec<EntityMutationResult> {
        let mut futures = Vec::with_capacity(entities.len());
        for entity in entities {
            futures.push(self.delete_permanently_one(&actor, entity));
        }
        collect_ordered(futures).await
    }

    async fn duplicate_entities(
        &self,
        actor: EntityMutationActor,
        requests: Vec<DuplicateEntityRequest>,
    ) -> Vec<EntityMutationResult> {
        collect_ordered(
            requests
                .into_iter()
                .map(|request| self.duplicate_one(&actor, request)),
        )
        .await
    }
}
