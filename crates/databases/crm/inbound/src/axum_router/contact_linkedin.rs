//! Set or remove the LinkedIn profile of an authorized CRM contact.

use super::{CrmRouterState, list_company_contacts::CrmContactResponse};
use crate::axum_extractors::CrmContactAccessLevelExtractor;
use axum::{
    Json,
    extract::{Path, State},
};
use crm_core::{model::CrmError, service::CrmService};
use entity_access_core::{models::ViewAccessLevel, ports::EntityAccessService};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

/// Set a contact's LinkedIn profile.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetContactLinkedinRequest {
    /// A LinkedIn profile link, such as `linkedin.com/in/name`, with or
    /// without `https://`. It is stored as `https://www.linkedin.com/in/name`;
    /// anything else is refused (400).
    pub url: String,
}

/// Set a contact's LinkedIn profile, for anyone who may rename the contact.
/// Replaces the profile it had. Idempotent.
#[utoipa::path(
    put,
    path = "/crm/contacts/{contact_id}/linkedin",
    operation_id = "set_crm_contact_linkedin",
    params(("contact_id" = Uuid, Path, description = "The contact to update")),
    request_body = SetContactLinkedinRequest,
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
    Json(req): Json<SetContactLinkedinRequest>,
) -> Result<Json<CrmContactResponse>, super::CrmHttpError> {
    let contact = state
        .service
        .set_contact_linkedin(&access.receipt, Some(&req.url))
        .await?;
    Ok(Json(contact.into()))
}

/// Remove a contact's LinkedIn profile. Idempotent.
#[utoipa::path(
    delete,
    path = "/crm/contacts/{contact_id}/linkedin",
    operation_id = "remove_crm_contact_linkedin",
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
        .set_contact_linkedin(&access.receipt, None)
        .await?;
    Ok(Json(contact.into()))
}
