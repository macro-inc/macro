//! Property option endpoints.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use entity_access_core::ports::EntityAccessService;
use properties_types::api::{AddPropertyOptionRequest, UpdatePropertyOptionRequest};
use properties_types::service::property_option::PropertyOption;
use thiserror::Error;
use uuid::Uuid;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

use super::{PropertiesRouterState, PropertyTeamExtractor, properties_err_status};
use properties_core::error::PropertiesErr;
use properties_core::service::PropertiesService;

#[derive(Debug, Error)]
pub enum GetPropertyOptionsErr {
    #[error(transparent)]
    Properties(#[from] PropertiesErr),
}

impl IntoResponse for GetPropertyOptionsErr {
    fn into_response(self) -> Response {
        let status_code = match &self {
            GetPropertyOptionsErr::Properties(e) => properties_err_status(e),
        };

        if status_code.is_server_error() {
            tracing::error!(
                error = ?self,
                error_type = "GetPropertyOptionsErr",
                "Internal server error"
            );
        }

        (status_code, self.to_string()).into_response()
    }
}

/// Get all options for a property (for dropdowns)
#[utoipa::path(
    get,
    path = "/properties/definitions/{definition_id}/options",
    params(
        ("definition_id" = Uuid, Path, description = "Property definition ID")
    ),
    responses(
        (status = 200, description = "Property options retrieved successfully", body = Vec<PropertyOption>),
        (status = 404, description = "Property not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "Properties"
)]
#[tracing::instrument(skip(state, user, team), fields(property_id = %property_uuid), err)]
pub async fn get_property_options<
    S: PropertiesService,
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    Path(property_uuid): Path<Uuid>,
    State(state): State<PropertiesRouterState<S, A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    team: PropertyTeamExtractor<A, Auth>,
) -> Result<Json<Vec<PropertyOption>>, GetPropertyOptionsErr> {
    let user = user.authorization.user.macro_user_id;
    tracing::info!("retrieving property options");

    let options = state
        .properties_service
        .get_property_options(property_uuid, &user, team.entity_access_receipt.as_ref())
        .await?;

    tracing::info!(
        options_count = options.len(),
        "successfully retrieved property options"
    );

    Ok(Json(options))
}

#[derive(Debug, Error)]
pub enum AddPropertyOptionErr {
    #[error(transparent)]
    Properties(#[from] PropertiesErr),
}

impl IntoResponse for AddPropertyOptionErr {
    fn into_response(self) -> Response {
        let status_code = match &self {
            AddPropertyOptionErr::Properties(e) => properties_err_status(e),
        };

        if status_code.is_server_error() {
            tracing::error!(
                error = ?self,
                error_type = "AddPropertyOptionErr",
                "Internal server error"
            );
        }

        (status_code, self.to_string()).into_response()
    }
}

/// Add a new option to a property dropdown
#[utoipa::path(
    post,
    path = "/properties/definitions/{definition_id}/options",
    params(
        ("definition_id" = Uuid, Path, description = "Property definition ID")
    ),
    request_body = AddPropertyOptionRequest,
    responses(
        (status = 201, description = "Property option created successfully", body = PropertyOption),
        (status = 400, description = "Invalid request"),
        (status = 403, description = "Cannot modify system properties"),
        (status = 404, description = "Property not found"),
        (status = 500, description = "Internal server error")
    ),
    tags = ["Properties"]
)]
#[tracing::instrument(skip(state, user, team), fields(property_id = %property_uuid, request = ?request), err)]
pub async fn add_property_option<
    S: PropertiesService,
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    Path(property_uuid): Path<Uuid>,
    State(state): State<PropertiesRouterState<S, A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    team: PropertyTeamExtractor<A, Auth>,
    Json(request): Json<AddPropertyOptionRequest>,
) -> Result<(StatusCode, Json<PropertyOption>), AddPropertyOptionErr> {
    let user = user.authorization.user.macro_user_id;
    tracing::info!("adding property option");
    let team = team.entity_access_receipt.as_ref();
    state
        .reject_managed_definition(property_uuid, &user, team)
        .await?;

    let option = state
        .properties_service
        .add_property_option(&user, team, property_uuid, &request)
        .await?;

    Ok((StatusCode::CREATED, Json(option)))
}

#[derive(Debug, Error)]
pub enum UpdatePropertyOptionErr {
    #[error(transparent)]
    Properties(#[from] PropertiesErr),
}

impl IntoResponse for UpdatePropertyOptionErr {
    fn into_response(self) -> Response {
        let status_code = match &self {
            UpdatePropertyOptionErr::Properties(e) => properties_err_status(e),
        };

        if status_code.is_server_error() {
            tracing::error!(
                error = ?self,
                error_type = "UpdatePropertyOptionErr",
                "Internal server error"
            );
        }

        (status_code, self.to_string()).into_response()
    }
}

/// Update a property option in place (rename / recolor / reorder).
///
/// The option id is preserved, so the change is reflected on every entity that references it.
#[utoipa::path(
    patch,
    path = "/properties/definitions/{definition_id}/options/{option_id}",
    params(
        ("definition_id" = Uuid, Path, description = "Property definition ID"),
        ("option_id" = Uuid, Path, description = "Property option ID")
    ),
    request_body = UpdatePropertyOptionRequest,
    responses(
        (status = 200, description = "Property option updated", body = PropertyOption),
        (status = 400, description = "Invalid request"),
        (status = 403, description = "Cannot modify system properties"),
        (status = 404, description = "Property or option not found"),
        (status = 409, description = "An option with that value already exists"),
        (status = 500, description = "Internal server error")
    ),
    tags = ["Properties"]
)]
#[tracing::instrument(skip(state, user, team), fields(property_id = %def_uuid, option_id = %option_uuid, request = ?request), err)]
pub async fn update_property_option<
    S: PropertiesService,
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    Path((def_uuid, option_uuid)): Path<(Uuid, Uuid)>,
    State(state): State<PropertiesRouterState<S, A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    team: PropertyTeamExtractor<A, Auth>,
    Json(request): Json<UpdatePropertyOptionRequest>,
) -> Result<(StatusCode, Json<PropertyOption>), UpdatePropertyOptionErr> {
    let user = user.authorization.user.macro_user_id;
    let team = team.entity_access_receipt.as_ref();
    state
        .reject_managed_definition(def_uuid, &user, team)
        .await?;
    let updated = state
        .properties_service
        .update_property_option(&user, team, def_uuid, option_uuid, &request)
        .await?;

    Ok((StatusCode::OK, Json(updated)))
}

#[derive(Debug, Error)]
pub enum DeletePropertyOptionErr {
    #[error(transparent)]
    Properties(#[from] PropertiesErr),
}

impl IntoResponse for DeletePropertyOptionErr {
    fn into_response(self) -> Response {
        let status_code = match &self {
            DeletePropertyOptionErr::Properties(e) => properties_err_status(e),
        };

        if status_code.is_server_error() {
            tracing::error!(
                error = ?self,
                error_type = "DeletePropertyOptionErr",
                "Internal server error"
            );
        }

        (status_code, self.to_string()).into_response()
    }
}

/// Delete a property option
#[utoipa::path(
    delete,
    path = "/properties/definitions/{definition_id}/options/{option_id}",
    params(
        ("definition_id" = Uuid, Path, description = "Property definition ID"),
        ("option_id" = Uuid, Path, description = "Property option ID")
    ),
    responses(
        (status = 204, description = "Property option deleted successfully"),
        (status = 400, description = "Invalid option ID"),
        (status = 403, description = "Cannot modify system properties"),
        (status = 404, description = "Property option not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "Properties"
)]
#[tracing::instrument(skip(state, user, team), err)]
pub async fn delete_property_option<
    S: PropertiesService,
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    Path((def_uuid, option_uuid)): Path<(Uuid, Uuid)>,
    State(state): State<PropertiesRouterState<S, A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    team: PropertyTeamExtractor<A, Auth>,
) -> Result<StatusCode, DeletePropertyOptionErr> {
    let user = user.authorization.user.macro_user_id;
    tracing::info!("deleting property option");
    let team = team.entity_access_receipt.as_ref();
    state
        .reject_managed_definition(def_uuid, &user, team)
        .await?;

    state
        .properties_service
        .delete_property_option(&user, team, def_uuid, option_uuid)
        .await?;

    tracing::info!("successfully deleted property option");
    Ok(StatusCode::NO_CONTENT)
}
