//! Entity-owned project icon and color editing.

use axum::{Json, extract::State};
use {entity_access_core::models::EditAccessLevel, entity_access_core::ports::EntityAccessService};
use entity_access_inbound::axum_extractors::InitiativeAccessExtractor;
use entity_kind::EntityAppearance;
use macro_authorization_core::ports::MacroAuthorizationService;

use super::{InitiativeIdParams, InitiativeRouterState};
use project_core::{models::InitiativeError, ports::InitiativeService};

/// Replace a project's appearance without changing content timestamps.
#[utoipa::path(put, tag = "initiative", operation_id = "set_initiative_appearance",
    path = "/initiatives/{initiative_id}/appearance", params(InitiativeIdParams),
    request_body = EntityAppearance,
    responses((status = 200, body = EntityAppearance), (status = 400), (status = 401), (status = 404)))]
#[tracing::instrument(err, skip_all)]
pub async fn set_initiative_appearance<S, Eas, Auth>(
    State(state): State<InitiativeRouterState<S, Eas, Auth>>,
    access: InitiativeAccessExtractor<EditAccessLevel, Eas, Auth>,
    Json(appearance): Json<EntityAppearance>,
) -> Result<Json<EntityAppearance>, InitiativeError>
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .set_appearance(access.entity_access_receipt, appearance)
            .await?,
    ))
}

pub(super) async fn set_initiative_appearance_route<S, Eas, Auth>(
    State(state): State<InitiativeRouterState<S, Eas, Auth>>,
    access: InitiativeAccessExtractor<EditAccessLevel, Eas, Auth>,
    Json(appearance): Json<EntityAppearance>,
) -> Result<Json<EntityAppearance>, super::InitiativeApiError>
where
    S: InitiativeService,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    set_initiative_appearance::<S, Eas, Auth>(State(state), access, Json(appearance))
        .await
        .map_err(Into::into)
}
