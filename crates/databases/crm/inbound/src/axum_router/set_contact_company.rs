//! Link, switch or unlink the company of an authorized CRM contact.

use super::CrmHttpError;

use super::{CrmRouterState, list_company_contacts::CrmContactResponse};
use crate::axum_extractors::{CrmContactAccessLevelExtractor, as_sender};
use axum::{
    Json,
    extract::{Path, State},
};
use crm_core::model::CrmError;
use crm_core::service::CrmService;
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;
use {entity_access_core::models::EditAccessLevel, entity_access_core::ports::EntityAccessService};

/// Link a contact without a company, or switch the company of a contact
/// whose primary email is at a known personal provider. A contact with an
/// address on its current company's domain cannot switch.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetContactCompanyRequest {
    /// Destination company in the same team.
    pub company_id: Uuid,
}

/// Update an existing team-owned contact without merging its identity.
#[utoipa::path(
    put,
    path = "/crm/contacts/{contact_id}/company",
    operation_id = "set_crm_contact_company",
    params(("contact_id" = Uuid, Path, description = "The contact to update")),
    request_body = SetContactCompanyRequest,
    responses(
        (status = 200, body = CrmContactResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = ErrorResponse, description = "Another change held the person's records, or the move changes who sees the person and whether private records are on for the caller couldn't be checked; try again"),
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
    Json(req): Json<SetContactCompanyRequest>,
) -> Result<Json<CrmContactResponse>, CrmHttpError> {
    // A merged company's old id names the company it was merged into.
    let merged = state
        .entity_access_service
        .merged_crm_company_ids(&[req.company_id])
        .await
        .map_err(|error| CrmError::StorageLayerError(error.into()))?;
    let company_id = merged
        .get(&req.company_id)
        .copied()
        .unwrap_or(req.company_id);
    let contact = as_sender(
        access.by_program,
        state
            .service
            .set_contact_company(&access.receipt, company_id),
    )
    .await?;
    Ok(Json(contact.into()))
}

/// Remove a contact's company link. A contact with an address on one of its
/// company's domains cannot be unlinked. Idempotent.
#[utoipa::path(
    delete,
    path = "/crm/contacts/{contact_id}/company",
    operation_id = "unlink_crm_contact_company",
    params(("contact_id" = Uuid, Path, description = "The contact to update")),
    responses(
        (status = 200, body = CrmContactResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = ErrorResponse, description = "Another change held the person's records, or the move changes who sees the person and whether private records are on for the caller couldn't be checked; try again"),
    ),
)]
#[tracing::instrument(skip_all, err, fields(%contact_id))]
pub async fn unlink_handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmContactAccessLevelExtractor<EditAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(contact_id): Path<Uuid>,
) -> Result<Json<CrmContactResponse>, CrmHttpError> {
    let contact = as_sender(
        access.by_program,
        state.service.unlink_contact_company(&access.receipt),
    )
    .await?;
    Ok(Json(contact.into()))
}
