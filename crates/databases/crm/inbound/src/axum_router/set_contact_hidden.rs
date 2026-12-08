use super::CrmHttpError;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;
use {entity_access_core::models::EditAccessLevel, entity_access_core::ports::EntityAccessService};

use crate::axum_extractors::CrmContactAccessLevelExtractor;
use crm_core::service::CrmService;

use super::CrmRouterState;

/// Request body for `PUT /contacts/{contact_id}/hidden`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetContactHiddenRequest {
    /// New value for `crm_contacts.hidden`. `true` hides the contact
    /// from CRM listings for the team; `false` un-hides it. Display-only
    /// — does not affect populate/depopulate.
    pub hidden: bool,
}

/// Toggle `hidden` on a CRM contact. Hiding is a display-only opt-out
/// scoped to the team that owns the contact's company.
#[utoipa::path(
    put,
    path = "/crm/contacts/{contact_id}/hidden",
    operation_id = "set_contact_hidden",
    params(
        ("contact_id" = Uuid, Path, description = "The CRM contact to update"),
    ),
    request_body = SetContactHiddenRequest,
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err, fields(contact_id = %contact_id, hidden = req.hidden))]
pub async fn handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmContactAccessLevelExtractor<EditAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(contact_id): Path<Uuid>,
    Json(req): Json<SetContactHiddenRequest>,
) -> Result<StatusCode, CrmHttpError> {
    state
        .service
        .set_contact_hidden(&access.receipt, req.hidden)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
