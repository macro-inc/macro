use super::CrmHttpError;
use axum::{Json, extract::State};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::Deserialize;
use utoipa::ToSchema;
use {
    entity_access_core::models::MemberTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::MacroUserTeamExtractorV2,
};

use crm_core::{auth::CrmTeamReceipt, service::CrmService};

use super::{CrmRouterState, list_company_contacts::CrmContactResponse};

/// Request body for `POST /crm/contacts`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCrmTeamContactRequest {
    /// Display name for the contact.
    pub name: String,
    /// The contact's email address, of any domain. A company-domain address
    /// also links the contact to that domain's company; for Team companies, a
    /// blocked domain or hidden company leaves the contact unlinked. For the
    /// caller's own private company, an active company links the contact even
    /// when its domain is blocked, while an archived private company returns
    /// 409. Optional: omit it to add the contact by name only. Another
    /// member's private company reserves its domain (and private contacts
    /// reserve their addresses): creation returns 409 even when that domain's
    /// mail is blocked.
    #[serde(default)]
    pub email: Option<String>,
}

/// Manually create a contact for the caller's team without naming a company.
/// An email at a company's own domain files the contact under the team's
/// company for that domain, creating the company when the team has none; a
/// personal or generic provider address, a blocked Team domain, or an archived
/// Team company leaves the contact without a company. For the caller's own
/// private company, an active parent keeps the link even when its domain's mail
/// is blocked, while an archived private company is refused (409). Any team
/// member with CRM access may create one. A contact filed under a company is
/// refused when that company, or a contact without a company, already has the
/// email as its primary address, and one left without a company when another
/// such contact has it (409). Another member's private company domain or
/// private contact address returns a 409 without the holder's identity. The
/// team's CRM killswitch must be on (403).
#[utoipa::path(
    post,
    path = "/crm/contacts",
    operation_id = "create_crm_team_contact",
    request_body = CreateCrmTeamContactRequest,
    responses(
        (status = 200, body = CrmContactResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 409, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err)]
pub async fn handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: MacroUserTeamExtractorV2<MemberTeamRole, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Json(req): Json<CreateCrmTeamContactRequest>,
) -> Result<Json<CrmContactResponse>, CrmHttpError> {
    let receipt = CrmTeamReceipt::from_team_receipt(access.entity_access_receipt)?;
    let contact = state
        .service
        .create_team_contact(&receipt, &req.name, req.email.as_deref())
        .await?;
    Ok(Json(contact.into()))
}
