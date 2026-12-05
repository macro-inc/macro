use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use entity_access::domain::{models::EditAccessLevel, ports::EntityAccessService};
use macro_authorization::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    domain::{model::CrmError, service::CrmService},
    inbound::axum_extractors::CrmCompanyAccessLevelExtractor,
};

use super::CrmRouterState;

/// Request body for `PUT /companies/{company_id}/hidden`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetCompanyHiddenRequest {
    /// New value for `crm_companies.hidden`. Setting to `true` hides
    /// the company from CRM listings, disables `email_sync`, and
    /// soft-hides every contact under it (`crm_contacts.hidden = true`).
    /// Contact rows and `crm_contact_sources` are preserved across the
    /// cycle, so un-hide is a true reverse. Setting to `false`
    /// un-hides the company and soft-restores its contacts. Email sync resumes
    /// unless a company domain is team-blocked, and consent-aware history
    /// backfill is queued in the same transaction.
    pub hidden: bool,
}

/// Toggle `hidden` on a CRM company. Hiding also disables
/// `email_sync` and soft-hides every contact under the company.
/// Un-hide restores contacts and enables email sync unless a company domain
/// is team-blocked, queuing consent-aware history backfill in the same
/// transaction. Contact rows and contact sources survive the cycle.
#[utoipa::path(
    put,
    path = "/crm/companies/{company_id}/hidden",
    operation_id = "set_company_hidden",
    params(
        ("company_id" = Uuid, Path, description = "The CRM company to update"),
    ),
    request_body = SetCompanyHiddenRequest,
    responses(
        (status = 204),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err, fields(company_id = %company_id, hidden = req.hidden))]
pub async fn handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmCompanyAccessLevelExtractor<EditAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(company_id): Path<Uuid>,
    Json(req): Json<SetCompanyHiddenRequest>,
) -> Result<StatusCode, CrmError> {
    state
        .service
        .set_company_hidden(&access.receipt, req.hidden)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
