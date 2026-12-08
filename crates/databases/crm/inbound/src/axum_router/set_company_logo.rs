use super::CrmHttpError;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use uuid::Uuid;
use {entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService};

use crate::axum_extractors::CrmCompanyAccessLevelExtractor;
use crm_core::service::CrmService;

use super::CrmRouterState;

use crate::company_logo::SetCompanyLogoRequest;

/// Set or reset a company logo using the same checked access as company rename.
#[utoipa::path(
    put,
    path = "/crm/companies/{company_id}/logo",
    operation_id = "set_crm_company_logo",
    params(
        ("company_id" = Uuid, Path, description = "The CRM company whose logo changes"),
    ),
    request_body = SetCompanyLogoRequest,
    responses(
        (status = 204),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err, fields(company_id = %company_id))]
pub async fn handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmCompanyAccessLevelExtractor<ViewAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(company_id): Path<Uuid>,
    Json(req): Json<SetCompanyLogoRequest>,
) -> Result<StatusCode, CrmHttpError> {
    state
        .service
        .set_company_logo(&access.receipt, req.into())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
