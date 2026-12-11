use super::CrmHttpError;
use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Utc};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;
use {entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService};

use crate::axum_extractors::CrmCompanyAccessLevelExtractor;
use crm_core::{
    model::{CrmCompanyWithContacts, CrmDomain, CrmError},
    service::CrmService,
};

use super::{CrmRouterState, list_company_contacts::CrmContactResponse};

/// A CRM domain associated with a company.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CrmDomainResponse {
    /// The id of the domain record.
    pub id: Uuid,
    /// The id of the company the domain belongs to.
    pub company_id: Uuid,
    /// The domain (e.g. "acme.com").
    pub domain: String,
    /// When the domain record was created.
    pub created_at: DateTime<Utc>,
}

impl From<CrmDomain> for CrmDomainResponse {
    fn from(d: CrmDomain) -> Self {
        Self {
            id: d.id,
            company_id: d.company_id,
            domain: d.domain,
            created_at: d.created_at,
        }
    }
}

/// A CRM company as returned by `GET /crm/companies/{company_id}`.
/// Mirrors the soup-listed `crmCompany` shape (`name` / `description`
/// resolved from the primary domain's `crm_domain_directory` entry). It
/// embeds the company's contacts unless the caller asks it not to
/// (`includeContacts=false`).
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CrmCompanyResponse {
    /// The id of the company.
    pub id: Uuid,
    /// The id of the team that owns this company record.
    pub team_id: Uuid,
    /// Display name from the primary domain's directory entry, or
    /// `None` when unresolved.
    pub name: Option<String>,
    /// Display description from the primary domain's directory entry.
    pub description: Option<String>,
    /// Effective company logo URL.
    pub icon_url: Option<String>,
    /// Custom static image id, absent for an automatic logo.
    pub custom_logo_file_id: Option<Uuid>,
    /// Whether email sync is enabled for this company.
    pub email_sync: bool,
    /// Whether a team domain exclusion or legacy company veto blocks its mail.
    #[schema(required = false)]
    pub email_blocked: bool,
    /// Whether the company is hidden from CRM listings for the
    /// requesting team. Non-admin viewers never see `hidden = true`
    /// rows (the endpoint 404s for them); admin/owner callers see
    /// hidden companies so they can render the right toggle state.
    pub hidden: bool,
    /// Whether the company is private: only its owner, the caller, reads
    /// it. Older servers omit it; clients then treat the company as the
    /// team's.
    #[schema(required = false)]
    pub private: bool,
    /// Earliest known interaction with this company.
    pub created_at: DateTime<Utc>,
    /// Most recent known interaction with this company.
    pub updated_at: DateTime<Utc>,
    /// All domains associated with this company, ordered by creation
    /// time ascending (primary first).
    pub domains: Vec<CrmDomainResponse>,
    /// Contacts attached to this company. Hidden contacts are filtered
    /// out for non-admin viewers. Empty when the request set
    /// `includeContacts=false`.
    pub contacts: Vec<CrmContactResponse>,
}

impl From<CrmCompanyWithContacts> for CrmCompanyResponse {
    fn from(record: CrmCompanyWithContacts) -> Self {
        let CrmCompanyWithContacts {
            company,
            name,
            description,
            icon_url,
            custom_logo_file_id,
            contacts,
            email_blocked,
            private,
        } = record;
        Self {
            id: company.id,
            team_id: company.team_id,
            name,
            description,
            icon_url,
            custom_logo_file_id,
            email_sync: company.email_sync,
            email_blocked,
            hidden: company.hidden,
            private,
            created_at: company.created_at,
            updated_at: company.updated_at,
            domains: company.domains.into_iter().map(Into::into).collect(),
            contacts: contacts.into_iter().map(Into::into).collect(),
        }
    }
}

/// Query parameters of `GET /crm/companies/{company_id}`.
#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct GetCompanyParams {
    /// Whether to embed every contact of the company (default `true`).
    /// A caller that pages contacts through
    /// `GET /crm/companies/{company_id}/contacts/page` sets it to `false`.
    pub include_contacts: Option<bool>,
}

/// Fetch a single CRM company by id, hydrated with its domains, the
/// primary domain's directory display metadata (name + description),
/// and the company's contacts. Access is enforced by
/// [`CrmCompanyAccessLevelExtractor`]: the user must be on the team
/// that owns the company, and hidden companies are invisible to plain
/// members. Admin/owner callers see hidden companies and contacts so
/// they can render the right unhide UI.
#[utoipa::path(
    get,
    path = "/crm/companies/{company_id}",
    operation_id = "get_company",
    params(
        ("company_id" = Uuid, Path, description = "The CRM company to fetch"),
        GetCompanyParams,
    ),
    responses(
        (status = 200, body = CrmCompanyResponse),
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
    Query(params): Query<GetCompanyParams>,
) -> Result<Json<CrmCompanyResponse>, CrmHttpError> {
    let record = state
        .service
        .get_company_for_team(&access.receipt, params.include_contacts.unwrap_or(true))
        .await?
        .ok_or(CrmError::CompanyNotFoundForTeam)?;

    Ok(Json(record.into()))
}
