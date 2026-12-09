use super::CrmHttpError;
use axum::{Json, extract::Query, extract::State};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use tracing::Level;
use utoipa::{IntoParams, ToSchema};
use {
    entity_access_core::models::MemberTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};

use crm_core::{auth::CrmTeamReceipt, service::CrmService};

use super::{CrmRouterState, list_company_contacts::CrmContactResponse};

/// Query parameters for resolving a CRM contact by email.
#[derive(Debug, Deserialize, IntoParams, ToSchema)]
pub struct GetContactByEmailParams {
    /// The contact email to resolve within the caller's team.
    pub email: String,
}

/// Response from looking up a CRM contact by email.
#[derive(Debug, Serialize, ToSchema)]
pub struct GetContactByEmailResponse {
    /// The matching contact, or `null` when none is visible.
    pub contact: Option<CrmContactResponse>,
}

/// Look up a CRM contact by email in the caller's team. Returns a null
/// `contact` when no visible contact exists. Any team member may resolve a
/// visible contact; admin/owner callers may also resolve hidden contacts and
/// contacts under hidden companies. Returns 400 when several visible contacts
/// match; callers must choose an explicit contact ID instead. Private contacts
/// and contacts under private companies are visible only to their owner,
/// regardless of the caller's team role.
#[utoipa::path(
    get,
    path = "/crm/contacts/by-email",
    operation_id = "get_contact_by_email",
    params(GetContactByEmailParams),
    responses(
        (
            status = 200,
            body = GetContactByEmailResponse,
            description = "The matching contact, or a null contact when none is visible."
        ),
        (status = 400, body = ErrorResponse, description = "Invalid email or multiple visible contacts match; choose a contact ID."),
        (status = 401, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err(level = Level::DEBUG))]
pub async fn handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Query(params): Query<GetContactByEmailParams>,
) -> Result<Json<GetContactByEmailResponse>, CrmHttpError> {
    let receipt = CrmTeamReceipt::from_team_receipt(access.entity_access_receipt)
        .inspect_err(|error| tracing::error!(error = ?error, "invalid crm team receipt"))?;
    let contact = state
        .service
        .get_contact_by_email(&receipt, &params.email)
        .await?
        .map(Into::into);

    Ok(Json(GetContactByEmailResponse { contact }))
}
