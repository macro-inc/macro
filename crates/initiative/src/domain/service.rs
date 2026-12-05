//! Initiative service implementation.

#[cfg(test)]
mod test;

use crate::domain::events::{
    InitiativeChange, InitiativeEventPublisher, InitiativeMacroEvent, InitiativeTopicEvent,
    receipt_attribution,
};
use chrono::Utc;
use std::collections::HashSet;
use std::str::FromStr;
use std::sync::Arc;

mod lifecycle;
mod reads;

use entity_access::domain::models::{
    AccessLevel, EditAccessLevel, EntityAccessAuth, EntityAccessReceipt, EntityPermission,
    EntityType, OwnerAccessLevel, ViewAccessLevel,
};
use entity_access::domain::telemetry::{SOURCE_ID_COUNT_FIELD, observe_source_ids, span_count};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::SharePermissionV2;
use models_permissions::share_permission::team_share::{
    AuthorizedTeamShareCommand, TeamShareCreation, TeamShareLevel, TeamSharePolicyError,
    TeamShareRequest, authorize_team_share,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::domain::models::{
    CreateInitiativeRepoArgs, CreateInitiativeRequest, InitiativeBasic, InitiativeDetail,
    InitiativeError, InitiativeId, InitiativeList, MAX_INITIATIVE_DESCRIPTION_GRAPHEMES,
    MAX_INITIATIVE_NAME_GRAPHEMES, UpdateInitiativeRepoArgs, UpdateInitiativeRequest,
};
use crate::domain::ports::{InitiativeDescriptionSurfaces, InitiativeRepo, InitiativeService};
use crate::domain::reads::InitiativeRead;
use crate::domain::resources::InitiativeResources;

/// Concrete initiative service backed by an [`InitiativeRepo`] and the description surface
/// port.
#[derive(Clone)]
pub struct InitiativeServiceImpl<R, S> {
    repo: R,
    description_surfaces: S,
    resources: Arc<dyn InitiativeResources>,
    events: Option<Arc<dyn InitiativeEventPublisher>>,
}

impl<R, S> std::fmt::Debug for InitiativeServiceImpl<R, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("InitiativeServiceImpl")
    }
}

impl<R, S> InitiativeServiceImpl<R, S>
where
    R: InitiativeRepo,
    S: InitiativeDescriptionSurfaces,
{
    /// Create an initiative service backed by the provided repository and description port.
    pub fn new(repo: R, description_surfaces: S, resources: Arc<dyn InitiativeResources>) -> Self {
        Self {
            repo,
            description_surfaces,
            resources,
            events: None,
        }
    }

    /// Attach the host's shared initiative event publisher.
    pub fn with_event_publisher(mut self, publisher: Arc<dyn InitiativeEventPublisher>) -> Self {
        self.events = Some(publisher);
        self
    }

    /// Create a project for a reviewed import using a stable ledger-derived
    /// identity. A replay may reuse only an existing project with this owner;
    /// attribution is checked before either creation or reuse. An exact
    /// `initial_link_share` overrides entity/team defaults only on creation.
    #[tracing::instrument(skip_all, fields(%id), err)]
    pub async fn create_imported(
        &self,
        user_id: &MacroUserIdStr<'_>,
        request: CreateInitiativeRequest,
        attribution: activity::Attribution,
        id: InitiativeId,
        initial_link_share: models_permissions::share_permission::InitialLinkShare,
    ) -> Result<InitiativeDetail, InitiativeError> {
        self.create_with_id(user_id, request, attribution, id, true, initial_link_share)
            .await
    }

    async fn imported_existing(
        &self,
        user_id: &MacroUserIdStr<'_>,
        id: InitiativeId,
    ) -> Result<Option<InitiativeDetail>, InitiativeError> {
        let detail = self.repo.get_detail(id).await.map_err(Into::into)?;
        match detail {
            Some(mut detail) if &detail.owner_id == user_id => {
                detail.user_access_level = AccessLevel::Owner;
                Ok(Some(detail))
            }
            Some(_) => Err(InitiativeError::Unauthorized),
            None => Ok(None),
        }
    }

    async fn replay_imported(
        &self,
        owner: &MacroUserIdStr<'_>,
        detail: InitiativeDetail,
        values: &[crate::domain::models::InitialPropertyValue],
    ) -> Result<InitiativeDetail, InitiativeError> {
        if !values.is_empty() {
            let stored = self
                .resources
                .initial_property_values(
                    owner.clone().into_owned(),
                    detail.id,
                    values
                        .iter()
                        .map(|value| value.property_definition_id)
                        .collect(),
                )
                .await?;
            if !values.iter().all(|value| {
                stored
                    .get(&value.property_definition_id)
                    .is_some_and(|stored| initial_value_matches(stored, &value.value))
            }) {
                return Err(InitiativeError::Conflict(
                    "cannot verify imported project's initial properties".into(),
                ));
            }
        }
        self.resources.initialize(detail.id).await?;
        Ok(detail)
    }

    async fn create_with_id(
        &self,
        user_id: &MacroUserIdStr<'_>,
        request: CreateInitiativeRequest,
        attribution: activity::Attribution,
        id: InitiativeId,
        reuse: bool,
        initial_link_share: models_permissions::share_permission::InitialLinkShare,
    ) -> Result<InitiativeDetail, InitiativeError> {
        let authorized = match &attribution {
            activity::Attribution::Direct { actor } => {
                actor.as_user().is_some_and(|actor| actor == user_id)
            }
            activity::Attribution::Delegated { actor, subject } => {
                actor.as_bot().is_some() && subject == user_id
            }
        };
        if !authorized {
            return Err(InitiativeError::Unauthorized);
        }
        let property_values = validate_initial_properties(request.property_values)?;
        if reuse && let Some(detail) = self.imported_existing(user_id, id).await? {
            return self
                .replay_imported(user_id, detail, &property_values)
                .await;
        }
        let name = normalize_name(&request.name)?;
        // Imports carry the complete source description. The 2,000-grapheme
        // limit is for interactive create inputs; the description surface
        // itself supports full markdown documents.
        let prefill_markdown = if reuse {
            request.description.unwrap_or_default().trim().to_string()
        } else {
            normalize_description(request.description)?
        };
        let owner_id = user_id.clone().into_owned();
        if let Some(parent_folder_id) = request.parent_folder_id {
            self.resources
                .edit_folder(
                    EntityAccessAuth::Authenticated(owner_id.clone()),
                    parent_folder_id,
                )
                .await?;
        }
        let member_ids = parse_member_ids(request.member_ids.unwrap_or_default(), &owner_id)?;
        let team_default = self
            .repo
            .get_team_default_link_share(&owner_id)
            .await
            .map_err(Into::into)?;
        let share_permission = match initial_link_share {
            models_permissions::share_permission::InitialLinkShare::Exact(state) => {
                SharePermissionV2::from_link_share_state(state)
            }
            models_permissions::share_permission::InitialLinkShare::EntityDefault => {
                SharePermissionV2::new_initiative_share_permission(team_default)
            }
        };
        let team_share = if request.share_with_team.unwrap_or(true) {
            TeamShareCreation::Initiative
        } else {
            TeamShareCreation::Unshared
        };

        // A description given at creation seeds the surface before the row exists, so the
        // project never opens without it. Otherwise the surface is ensured on first open.
        let seeded = !prefill_markdown.is_empty();
        if seeded {
            self.description_surfaces
                .ensure(id, prefill_markdown)
                .await?;
        }
        let created = self
            .repo
            .create(
                CreateInitiativeRepoArgs {
                    id,
                    owner_id,
                    name,
                    member_ids,
                    parent_folder_id: request.parent_folder_id,
                },
                share_permission,
                team_share,
            )
            .await;
        let mut detail = match created {
            Ok(detail) => detail,
            Err(error) => {
                if reuse && let Some(detail) = self.imported_existing(user_id, id).await? {
                    return self
                        .replay_imported(user_id, detail, &property_values)
                        .await;
                }
                if seeded {
                    self.retire_description(id).await;
                }
                return Err(error.into());
            }
        };
        if let Err(error) = initialize_properties(
            self.resources.as_ref(),
            user_id.clone().into_owned(),
            id,
            property_values,
        )
        .await
        {
            if let Ok(audience_user_ids) = self.repo.delete(id).await.inspect_err(|cleanup| {
                tracing::error!(error=?cleanup, %id, "failed to compensate initiative initialization");
            }) {
                self.publish(
                    id,
                    InitiativeTopicEvent::Purged {
                        initiative_id: id,
                        audience_user_ids,
                        folder_id: detail.folder_id,
                        parent_folder_id: detail.parent_folder_id,
                    },
                )
                .await;
                self.retire_description(id).await;
            }
            return Err(error);
        }
        detail.user_access_level = AccessLevel::Owner;
        self.publish(
            id,
            InitiativeTopicEvent::Created(InitiativeChange {
                lost_access: Vec::new(),
                initiative_id: id,
                attribution: Some(attribution.into()),
                occurred_at: Utc::now(),
                folder_id: detail.folder_id,
                parent_folder_id: detail.parent_folder_id,
                previous_parent_folder_id: None,
            }),
        )
        .await;
        Ok(detail)
    }

    async fn publish(&self, id: InitiativeId, event: InitiativeTopicEvent) {
        if let Some(publisher) = &self.events
            && let Err(error) = publisher
                .publish(InitiativeMacroEvent::new(id, event))
                .await
        {
            // The write has committed. Returning an error would invite a duplicate mutation.
            tracing::error!(?error, %id, "failed to publish committed initiative event");
        }
    }

    /// The users who can see the initiative now, or `None` when they cannot be
    /// read: the write goes ahead, and only its unshared viewers' realtime
    /// removal is lost, so they keep a stale row until their lists reload.
    async fn audience(&self, id: InitiativeId) -> Option<Vec<MacroUserIdStr<'static>>> {
        self.resources
            .audience(id)
            .await
            .inspect_err(|error| {
                tracing::warn!(?error, %id, "failed to read initiative audience");
            })
            .ok()
    }

    /// Retire the description surface of an initiative that never came to exist.
    async fn retire_description(&self, id: InitiativeId) {
        if let Err(error) = self.description_surfaces.delete(id).await {
            tracing::error!(?error, %id, "description surface orphaned after failed initiative create");
        }
    }

    /// Authorize one team-share edit against the initiative's canonical facts.
    async fn authorize_team_share(
        &self,
        receipt: &EntityAccessReceipt<EditAccessLevel>,
        request: TeamShareRequest,
    ) -> Result<Option<AuthorizedTeamShareCommand>, InitiativeError> {
        if request == TeamShareRequest::default() {
            return Ok(None);
        }
        let id = initiative_id_from_receipt(receipt)?;
        let facts = self
            .repo
            .get_team_share_facts(id)
            .await
            .map_err(Into::into)?;
        authorize_team_share(
            receipt.acting_user_id(),
            &facts,
            request,
            TeamShareLevel::Edit,
        )
        .map_err(team_share_error)?
        .ok_or_else(missing_team_share_command)
        .map(Some)
    }
}

fn missing_team_share_command() -> InitiativeError {
    InitiativeError::Internal(rootcause::report!(
        "team-share authorization produced no command for a supplied request"
    ))
}

impl<R, S> InitiativeService for InitiativeServiceImpl<R, S>
where
    R: InitiativeRepo,
    R::Err: Into<InitiativeError>,
    S: InitiativeDescriptionSurfaces,
{
    async fn summary(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<crate::domain::reads::InitiativePageRow, InitiativeError> {
        let read = self.read(receipt).await?;
        self.summarize(&read).await
    }

    #[tracing::instrument(
        name = "initiative.read",
        err,
        skip_all,
        fields(
            initiative_id = %receipt.entity().entity_id,
            task_count = tracing::field::Empty,
            visible_task_count = tracing::field::Empty,
            source_id_count = tracing::field::Empty,
        )
    )]
    async fn read(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<InitiativeRead, InitiativeError> {
        let id = initiative_id_from_receipt(&receipt)?;
        let mut detail = self
            .repo
            .get_detail(id)
            .await
            .map_err(Into::into)?
            .ok_or(InitiativeError::NotFound)?;
        detail.user_access_level = receipt_access_level(&receipt)?;
        let task_ids = self.resources.project_tasks(id).await?;
        let span = tracing::Span::current();
        span.record("task_count", span_count(task_ids.len()));
        // Each task's check binds the viewer's source ids, so their count
        // predicts what this read costs.
        let (tasks, source_ids) =
            observe_source_ids(self.visible_tasks(receipt.auth(), task_ids)).await;
        if let Some(count) = source_ids {
            span.record(SOURCE_ID_COUNT_FIELD, span_count(count));
        }
        let tasks = tasks?;
        span.record("visible_task_count", span_count(tasks.len()));
        Ok(InitiativeRead::new(receipt, detail, tasks))
    }

    async fn summarize(
        &self,
        read: &InitiativeRead,
    ) -> Result<crate::domain::reads::InitiativePageRow, InitiativeError> {
        self.read_summary(read).await
    }

    async fn page(
        &self,
        user_id: &MacroUserIdStr<'_>,
        request: crate::domain::reads::InitiativePageRequest,
    ) -> Result<crate::domain::reads::InitiativePage, InitiativeError> {
        self.read_page(user_id, request).await
    }

    async fn tasks_page(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        request: crate::domain::reads::InitiativeTasksRequest,
    ) -> Result<crate::domain::reads::InitiativeTasksPage, InitiativeError> {
        self.read_tasks_page(receipt, request).await
    }

    /// A seeded description surface commits before the initiative row. A failed create
    /// retires it, and a failed property initialization deletes the new initiative.
    #[tracing::instrument(err, skip_all)]
    async fn create(
        &self,
        user_id: &MacroUserIdStr<'_>,
        request: CreateInitiativeRequest,
    ) -> Result<InitiativeDetail, InitiativeError> {
        self.create_attributed(
            user_id,
            request,
            activity::Attribution::direct(activity::Actor::new_from_user(
                user_id.clone().into_owned(),
            )),
        )
        .await
    }

    #[tracing::instrument(err, skip_all)]
    async fn create_attributed(
        &self,
        user_id: &MacroUserIdStr<'_>,
        request: CreateInitiativeRequest,
        attribution: activity::Attribution,
    ) -> Result<InitiativeDetail, InitiativeError> {
        self.create_with_id(
            user_id,
            request,
            attribution,
            InitiativeId::generate(),
            false,
            models_permissions::share_permission::InitialLinkShare::EntityDefault,
        )
        .await
    }

    #[tracing::instrument(err, skip_all)]
    async fn internal_get_basic(
        &self,
        id: InitiativeId,
    ) -> Result<InitiativeBasic, InitiativeError> {
        self.repo
            .get_basic(id)
            .await
            .map_err(Into::into)?
            .ok_or(InitiativeError::NotFound)
    }

    #[tracing::instrument(err, skip_all)]
    async fn get(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<InitiativeDetail, InitiativeError> {
        Ok(self.read(receipt).await?.into_detail())
    }

    #[tracing::instrument(err, skip_all)]
    async fn ensure_description_surface(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<(), InitiativeError> {
        let id = initiative_id_from_receipt(&receipt)?;
        // An existing surface keeps its content; a project's first open starts it empty.
        self.description_surfaces.ensure(id, String::new()).await
    }

    #[tracing::instrument(err, skip_all)]
    async fn ensure_folder(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<uuid::Uuid, InitiativeError> {
        let id = initiative_id_from_receipt(&receipt)?;
        self.repo.ensure_folder(id).await.map_err(Into::into)
    }

    #[tracing::instrument(err, skip_all)]
    async fn read_description(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<String, InitiativeError> {
        let id = initiative_id_from_receipt(&receipt)?;
        self.description_surfaces.read(id).await
    }

    #[tracing::instrument(err, skip_all)]
    async fn list(&self, user_id: &MacroUserIdStr<'_>) -> Result<InitiativeList, InitiativeError> {
        let user_id = user_id.clone().into_owned();
        self.repo
            .list_accessible(&user_id)
            .await
            .map_err(Into::into)
    }

    #[tracing::instrument(skip_all, fields(initiative_id = %receipt.entity().entity_id), err)]
    async fn set_appearance(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        appearance: model_entity::EntityAppearance,
    ) -> Result<model_entity::EntityAppearance, InitiativeError> {
        let id = initiative_id_from_receipt(&receipt)?;
        appearance.validate().map_err(InitiativeError::BadRequest)?;
        let attribution = receipt_attribution(&receipt);
        let update = activity::AppearanceUpdate {
            appearance: appearance.clone(),
            attribution: attribution
                .clone()
                .map(|actor| activity::Attribution::new(actor.actor, actor.on_behalf_of)),
            event_id: uuid::Uuid::now_v7(),
            occurred_at: Utc::now(),
        };
        if let Some(previous) = self
            .repo
            .set_appearance(id, &update)
            .await
            .map_err(Into::into)?
        {
            let folder = if self.events.is_some() {
                self.repo.get_detail(id).await.ok().flatten()
            } else {
                None
            };
            self.publish(
                id,
                InitiativeTopicEvent::AppearanceChanged {
                    change: InitiativeChange {
                        lost_access: Vec::new(),
                        initiative_id: id,
                        attribution,
                        occurred_at: update.occurred_at,
                        folder_id: folder.as_ref().and_then(|d| d.folder_id),
                        parent_folder_id: folder.as_ref().and_then(|d| d.parent_folder_id),
                        previous_parent_folder_id: None,
                    },
                    appearance: activity::AppearanceChange {
                        from: (!previous.is_default()).then_some(previous),
                        to: (!appearance.is_default()).then(|| appearance.clone()),
                    },
                },
            )
            .await;
        }
        Ok(appearance)
    }

    #[tracing::instrument(err, skip_all)]
    async fn update(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        request: UpdateInitiativeRequest,
    ) -> Result<InitiativeDetail, InitiativeError> {
        if (request.share_permission.is_some()
            || request.member_ids.is_some()
            || request.parent_folder_id.is_some())
            && !receipt_is_owner(&receipt)
        {
            return Err(InitiativeError::Unauthorized);
        }

        if let Some(Some(target_folder_id)) = request.parent_folder_id {
            self.resources
                .edit_folder(receipt.auth().clone(), target_folder_id)
                .await?;
        }

        let name = request.name.as_deref().map(normalize_name).transpose()?;

        let id = initiative_id_from_receipt(&receipt)?;
        let current_before = if request.member_ids.is_some()
            || (request.parent_folder_id.is_some() && self.events.is_some())
        {
            Some(
                self.repo
                    .get_detail(id)
                    .await
                    .map_err(Into::into)?
                    .ok_or(InitiativeError::NotFound)?,
            )
        } else {
            None
        };
        let previous_parent_folder_id = current_before
            .as_ref()
            .and_then(|current| current.parent_folder_id);
        let (member_ids_added, member_ids_removed) = if let Some(member_ids) = request.member_ids {
            let current = current_before.as_ref().ok_or(InitiativeError::NotFound)?;
            let requested = parse_member_ids(member_ids, &current.owner_id)?;
            member_diff(&current.member_ids, &requested)
        } else {
            (Vec::new(), Vec::new())
        };

        let team_share = if let Some(share_permission) = request.share_permission.as_ref() {
            self.authorize_team_share(
                &receipt,
                TeamShareRequest {
                    access_level: share_permission.team_share_access_level,
                    legacy_enabled: None,
                },
            )
            .await?
        } else {
            None
        };

        // Removing members, moving out of a folder, or changing sharing can leave
        // people out; they are named on the event, since current access no longer reaches them.
        let audience_before = if !member_ids_removed.is_empty()
            || request.share_permission.is_some()
            || request.parent_folder_id.is_some()
        {
            self.audience(id).await
        } else {
            None
        };

        let mut detail = self
            .repo
            .update(UpdateInitiativeRepoArgs {
                id,
                name,
                member_ids_added,
                member_ids_removed,
                share_permission: request.share_permission,
                team_share,
                parent_folder_id: request.parent_folder_id,
            })
            .await
            .map_err(Into::into)?;
        let lost_access = match audience_before {
            Some(before) => match self.audience(id).await {
                Some(after) => entity_access::domain::models::users_left_out(before, &after),
                None => Vec::new(),
            },
            None => Vec::new(),
        };
        self.publish(
            id,
            InitiativeTopicEvent::Updated(InitiativeChange {
                initiative_id: id,
                attribution: receipt_attribution(&receipt),
                occurred_at: Utc::now(),
                lost_access,
                folder_id: detail.folder_id,
                parent_folder_id: detail.parent_folder_id,
                previous_parent_folder_id: if previous_parent_folder_id != detail.parent_folder_id {
                    previous_parent_folder_id
                } else {
                    None
                },
            }),
        )
        .await;
        detail.user_access_level = receipt_access_level(&receipt)?;
        detail.task_ids = self
            .visible_tasks(receipt.auth(), self.resources.project_tasks(id).await?)
            .await?
            .into_iter()
            .map(|task| task.entity().entity_id.clone())
            .collect();
        Ok(detail)
    }

    #[tracing::instrument(err, skip_all)]
    async fn grant_assignees(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<(), InitiativeError> {
        super::assignees::grant(&self.repo, &receipt, user_ids).await
    }

    /// Initiative rows first, then cleanup that must not outlive them: the initiative's own
    /// properties and its tasks' Project values, then the description surface, which is
    /// retired so no token outlives the initiative.
    #[tracing::instrument(err, skip_all)]
    async fn delete(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(), InitiativeError> {
        let id = initiative_id_from_receipt(&receipt)?;
        let existing = if self.events.is_some() {
            self.repo.get_detail(id).await.ok().flatten()
        } else {
            None
        };
        let audience_user_ids = self.repo.delete(id).await.map_err(Into::into)?;
        self.publish(
            id,
            InitiativeTopicEvent::Purged {
                initiative_id: id,
                audience_user_ids,
                folder_id: existing.as_ref().and_then(|d| d.folder_id),
                parent_folder_id: existing.as_ref().and_then(|d| d.parent_folder_id),
            },
        )
        .await;
        // Cleanup follows an authorized deletion and is not a fresh user edit.
        // Unattributed property cleanup cannot recreate history after the purge event.
        let cleanup_receipt = EntityAccessReceipt::try_new(
            EntityAccessAuth::Internal,
            receipt.entity().clone(),
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            },
        )
        .map_err(|_| InitiativeError::Unauthorized)?;
        let properties_cleanup = self.resources.purge(cleanup_receipt).await;
        let surface_cleanup = self.description_surfaces.delete(id).await.inspect_err(|error| {
            tracing::error!(?error, %id, "description surface orphaned after initiative delete");
        });
        properties_cleanup.and(surface_cleanup)
    }
}

fn team_share_error(error: TeamSharePolicyError) -> InitiativeError {
    match error {
        TeamSharePolicyError::MissingActor | TeamSharePolicyError::NotOwner => {
            InitiativeError::Unauthorized
        }
        TeamSharePolicyError::InvalidRevision => InitiativeError::Conflict(error.to_string()),
        TeamSharePolicyError::MissingTeam
        | TeamSharePolicyError::InvalidLevel
        | TeamSharePolicyError::ContradictoryInputs => {
            InitiativeError::BadRequest(error.to_string())
        }
    }
}

fn receipt_is_owner<T: entity_access::domain::models::RequiredPermission>(
    receipt: &EntityAccessReceipt<T>,
) -> bool {
    matches!(
        receipt.entity_permission(),
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Owner,
        }
    )
}

pub(super) fn initiative_id_from_receipt<T: entity_access::domain::models::RequiredPermission>(
    receipt: &EntityAccessReceipt<T>,
) -> Result<InitiativeId, InitiativeError> {
    if receipt.entity().entity_type != EntityType::Initiative {
        return Err(InitiativeError::BadRequest(
            "requires an initiative access receipt".to_string(),
        ));
    }
    InitiativeId::from_str(&receipt.entity().entity_id)
        .map_err(|_| InitiativeError::BadRequest("invalid initiative id".to_string()))
}

fn receipt_access_level<T: entity_access::domain::models::RequiredPermission>(
    receipt: &EntityAccessReceipt<T>,
) -> Result<AccessLevel, InitiativeError> {
    match receipt.entity_permission() {
        EntityPermission::AccessLevel { access_level } => Ok(*access_level),
        _ => Err(InitiativeError::Unauthorized),
    }
}

fn normalize_name(name: &str) -> Result<String, InitiativeError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(InitiativeError::BadRequest(
            "initiative name must not be empty".to_string(),
        ));
    }
    if name.graphemes(true).count() > MAX_INITIATIVE_NAME_GRAPHEMES {
        return Err(InitiativeError::NameTooLong {
            max: MAX_INITIATIVE_NAME_GRAPHEMES,
        });
    }
    Ok(name.to_string())
}

fn normalize_description(description: Option<String>) -> Result<String, InitiativeError> {
    let description = description.as_deref().unwrap_or_default().trim();
    if description.graphemes(true).count() > MAX_INITIATIVE_DESCRIPTION_GRAPHEMES {
        return Err(InitiativeError::BadRequest(format!(
            "description must be at most {MAX_INITIATIVE_DESCRIPTION_GRAPHEMES} graphemes"
        )));
    }
    Ok(description.to_string())
}

fn parse_member_ids(
    member_ids: Vec<String>,
    owner: &MacroUserIdStr<'_>,
) -> Result<Vec<MacroUserIdStr<'static>>, InitiativeError> {
    let mut seen = HashSet::new();
    let mut parsed = Vec::new();
    for raw in member_ids {
        let member = MacroUserIdStr::parse_from_str(&raw)
            .map_err(|error| InitiativeError::BadRequest(error.to_string()))?
            .into_owned();
        if member.as_ref() == owner.as_ref() {
            continue;
        }
        if seen.insert(member.to_string()) {
            parsed.push(member);
        }
    }
    Ok(parsed)
}

fn initial_value_matches(
    stored: &models_properties::service::property_value::PropertyValue,
    input: &models_properties::api::SetPropertyValue,
) -> bool {
    use models_properties::service::property_value::{
        PropertyValue, convert_set_property_value_to_property_value,
    };
    let expected = convert_set_property_value_to_property_value(input);
    // Select options and links are stored after unordered set deduplication.
    match (stored, &expected) {
        (PropertyValue::SelectOption(stored), PropertyValue::SelectOption(expected)) => {
            stored.len() == expected.len() && stored.iter().all(|value| expected.contains(value))
        }
        (PropertyValue::Link(stored), PropertyValue::Link(expected)) => {
            stored.len() == expected.len() && stored.iter().all(|value| expected.contains(value))
        }
        _ => stored == &expected,
    }
}

/// More than any project form sends; bounds the writes one create can fan out to.
const MAX_INITIAL_PROPERTY_VALUES: usize = 32;

/// Rejected before anything is created, so a bad request never needs compensation.
fn validate_initial_properties(
    values: Vec<crate::domain::models::InitialPropertyValue>,
) -> Result<Vec<crate::domain::models::InitialPropertyValue>, InitiativeError> {
    if values.len() > MAX_INITIAL_PROPERTY_VALUES {
        return Err(InitiativeError::BadRequest(format!(
            "at most {MAX_INITIAL_PROPERTY_VALUES} initial property values are allowed"
        )));
    }
    let mut seen = HashSet::new();
    if let Some(duplicate) = values
        .iter()
        .find(|value| !seen.insert(value.property_definition_id))
    {
        return Err(InitiativeError::BadRequest(format!(
            "property {} is set more than once",
            duplicate.property_definition_id
        )));
    }
    Ok(values)
}

/// Attach the canonical properties, then set the owner's first values. Either
/// failing fails the create, which then deletes the initiative.
async fn initialize_properties(
    resources: &dyn InitiativeResources,
    owner: MacroUserIdStr<'static>,
    id: InitiativeId,
    values: Vec<crate::domain::models::InitialPropertyValue>,
) -> Result<(), InitiativeError> {
    resources.initialize(id).await?;
    resources.set_initial_properties(owner, id, values).await
}

fn member_diff(
    current: &[MacroUserIdStr<'static>],
    requested: &[MacroUserIdStr<'static>],
) -> (Vec<MacroUserIdStr<'static>>, Vec<MacroUserIdStr<'static>>) {
    let current_set: HashSet<&str> = current.iter().map(|id| id.as_ref()).collect();
    let requested_set: HashSet<&str> = requested.iter().map(|id| id.as_ref()).collect();
    let added = requested
        .iter()
        .filter(|id| !current_set.contains(id.as_ref()))
        .cloned()
        .collect();
    let removed = current
        .iter()
        .filter(|id| !requested_set.contains(id.as_ref()))
        .cloned()
        .collect();
    (added, removed)
}
