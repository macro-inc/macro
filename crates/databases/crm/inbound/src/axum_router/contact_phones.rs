//! Read or replace the phone numbers of an authorized CRM contact.

use super::{CrmRouterState, list_company_contacts::CrmContactResponse};
use crate::axum_extractors::CrmContactAccessLevelExtractor;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use crm_core::{model::CrmError, service::CrmService};
use entity_access_core::{models::ViewAccessLevel, ports::EntityAccessService};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Why a phone write was refused by the rollout, not by the record or access.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContactPhonesErrorResponse {
    /// A stable code: `contact_phones_unavailable` (phone writes are off) or
    /// `contact_phones_availability_unknown` (try again).
    pub code: String,
    /// What happened, for people.
    pub message: String,
}

/// HTTP response mapping for a phone write: rollout refusals carry a code, so
/// the app doesn't read them as a lost record.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct ContactPhonesHttpError(#[from] CrmError);

impl IntoResponse for ContactPhonesHttpError {
    fn into_response(self) -> Response {
        let (status, code) = match self.0 {
            CrmError::ContactPhonesUnavailable => {
                (StatusCode::FORBIDDEN, "contact_phones_unavailable")
            }
            CrmError::ContactPhonesAvailabilityUnknown => (
                StatusCode::SERVICE_UNAVAILABLE,
                "contact_phones_availability_unknown",
            ),
            error => return super::CrmHttpError::from(error).into_response(),
        };
        (
            status,
            Json(ContactPhonesErrorResponse {
                code: code.into(),
                message: self.0.to_string(),
            }),
        )
            .into_response()
    }
}

/// Set a contact's phone numbers.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetContactPhonesRequest {
    /// Numbers with country codes. An empty list clears numbers only when append is false or omitted.
    pub phones: Vec<String>,
    /// Add CSV-imported numbers without replacing existing values. Defaults to false.
    #[serde(default)]
    pub append: bool,
}

/// Set a contact's phone numbers, for anyone who may rename the contact.
/// Replaces existing numbers, or adds to them when append is true. Idempotent.
#[utoipa::path(
    put,
    path = "/crm/contacts/{contact_id}/phones",
    operation_id = "set_crm_contact_phones",
    params(("contact_id" = Uuid, Path, description = "The contact to update")),
    request_body = SetContactPhonesRequest,
    responses(
        (status = 200, body = CrmContactResponse),
        (status = 403, body = ContactPhonesErrorResponse, description = "Phone writes are not enabled (`contact_phones_unavailable`)"),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = ContactPhonesErrorResponse, description = "Whether phone writes are enabled couldn't be read (`contact_phones_availability_unknown`); try again"),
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
    Json(req): Json<SetContactPhonesRequest>,
) -> Result<Json<CrmContactResponse>, ContactPhonesHttpError> {
    let contact = if req.append {
        state
            .service
            .append_contact_phones(&access.receipt, &req.phones)
            .await?
    } else {
        state
            .service
            .set_contact_phones(&access.receipt, &req.phones)
            .await?
    };
    Ok(Json(contact.into()))
}

/// Read a person's phone numbers, subject to the contact's visibility.
#[utoipa::path(
    get, path = "/crm/contacts/{contact_id}/phones",
    operation_id = "get_crm_contact_phones",
    params(("contact_id" = Uuid, Path, description = "The contact to read")),
    responses((status = 200, body = CrmContactResponse), (status = 404, body = ErrorResponse)),
)]
#[tracing::instrument(skip_all, err, fields(%contact_id))]
pub async fn get_handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmContactAccessLevelExtractor<ViewAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(contact_id): Path<Uuid>,
) -> Result<Json<CrmContactResponse>, super::CrmHttpError> {
    let detail = state
        .service
        .get_contact_for_team(&access.receipt)
        .await?
        .ok_or(crm_core::model::CrmError::ContactNotFoundForTeam)?;
    Ok(Json(detail.contact.into()))
}
