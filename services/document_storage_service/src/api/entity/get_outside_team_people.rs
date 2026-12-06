use std::sync::Arc;

use crate::api::context::{AuthorizationService, EntityAccessService};
use axum::{Json, extract::State};
use entity_access_core::{models::EditAccessLevel, ports::OutsideTeamPeopleLookup};
use entity_access_inbound::axum_extractors::{EntityPermissionExtractor, ExtractorError};
use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;
use utoipa::ToSchema;

/// The people outside the caller's team who can open an entity.
#[derive(Debug, Serialize, ToSchema)]
pub struct OutsideTeamPeopleResponse {
    /// Their user ids, the people it is shared with by name first.
    pub user_ids: Vec<MacroUserIdStr<'static>>,
}

/// List the people outside the caller's team who can already open a document
/// (such as a task) or project the caller can edit: those it is shared with by name, and the
/// members of channels it is shared into that the caller is in.
#[utoipa::path(
    get,
    path = "/entity/{entity_type}/{entity_id}/outside_team_people",
    operation_id = "get_outside_team_people",
    params(
        ("entity_type" = String, Path, description = "Entity type (document or initiative)"),
        ("entity_id" = String, Path, description = "Entity ID"),
    ),
    responses(
        (status = 200, body = OutsideTeamPeopleResponse),
        (status = 400, description = "Not a document or project"),
        (status = 401, description = "The caller cannot edit the entity"),
        (status = 404, description = "Entity not found"),
    )
)]
pub(crate) async fn handler(
    State(service): State<Arc<EntityAccessService>>,
    access: EntityPermissionExtractor<EntityAccessService, AuthorizationService>,
) -> Result<Json<OutsideTeamPeopleResponse>, ExtractorError> {
    let receipt = access
        .entity_access_receipt
        .try_into_requirement::<EditAccessLevel>()?;
    let user_ids = service.get_outside_team_people(&receipt).await?;
    Ok(Json(OutsideTeamPeopleResponse { user_ids }))
}
