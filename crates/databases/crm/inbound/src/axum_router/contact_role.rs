//! Set or remove the role of an authorized CRM contact.

use super::{CrmRouterState, list_company_contacts::CrmContactResponse};
use crate::axum_extractors::CrmContactAccessLevelExtractor;
use axum::{
    Json,
    extract::{Path, State},
};
use crm_core::service::CrmService;
use entity_access_core::{models::ViewAccessLevel, ports::EntityAccessService};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

/// Set a contact's role.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetContactRoleRequest {
    /// The person's role at their company, such as `Owner`, up to 100
    /// characters. Stored trimmed, with line breaks and repeated spaces
    /// made one space; blank text is refused (400).
    pub role: String,
}

/// Set a contact's role, for anyone who may rename the contact. Replaces the
/// role it had. Idempotent.
#[utoipa::path(
    put,
    path = "/crm/contacts/{contact_id}/role",
    operation_id = "set_crm_contact_role",
    params(("contact_id" = Uuid, Path, description = "The contact to update")),
    request_body = SetContactRoleRequest,
    responses(
        (status = 200, body = CrmContactResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err, fields(%contact_id))]
pub async fn set_handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmContactAccessLevelExtractor<ViewAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(contact_id): Path<Uuid>,
    Json(req): Json<SetContactRoleRequest>,
) -> Result<Json<CrmContactResponse>, super::CrmHttpError> {
    let contact = state
        .service
        .set_contact_role(&access.receipt, Some(&req.role))
        .await?;
    Ok(Json(contact.into()))
}

/// Remove a contact's role. Idempotent.
#[utoipa::path(
    delete,
    path = "/crm/contacts/{contact_id}/role",
    operation_id = "remove_crm_contact_role",
    params(("contact_id" = Uuid, Path, description = "The contact to update")),
    responses(
        (status = 200, body = CrmContactResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err, fields(%contact_id))]
pub async fn remove_handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmContactAccessLevelExtractor<ViewAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(contact_id): Path<Uuid>,
) -> Result<Json<CrmContactResponse>, super::CrmHttpError> {
    let contact = state
        .service
        .set_contact_role(&access.receipt, None)
        .await?;
    Ok(Json(contact.into()))
}
