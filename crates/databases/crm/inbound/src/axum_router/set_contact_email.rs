//! Choose the primary email of an authorized CRM contact.

use super::CrmHttpError;

use super::{CrmRouterState, list_company_contacts::CrmContactResponse};
use crate::axum_extractors::CrmContactAccessLevelExtractor;
use axum::{
    Json,
    extract::{Path, State},
};
use crm_core::service::CrmService;
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;
use {entity_access_core::models::EditAccessLevel, entity_access_core::ports::EntityAccessService};

/// Choose a contact's primary email.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetContactEmailRequest {
    /// The address to make primary. It is added when the contact does not
    /// hold it yet. An identical retry is accepted.
    pub email: String,
}

/// Update an existing team-owned contact without merging its identity.
#[utoipa::path(
    put,
    path = "/crm/contacts/{contact_id}/email",
    operation_id = "set_crm_contact_email",
    params(("contact_id" = Uuid, Path, description = "The contact to update")),
    request_body = SetContactEmailRequest,
    responses(
        (status = 200, body = CrmContactResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err, fields(%contact_id))]
pub async fn handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmContactAccessLevelExtractor<EditAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(contact_id): Path<Uuid>,
    Json(req): Json<SetContactEmailRequest>,
) -> Result<Json<CrmContactResponse>, CrmHttpError> {
    let contact = state
        .service
        .set_contact_email(&access.receipt, &req.email)
        .await?;
    Ok(Json(contact.into()))
}
