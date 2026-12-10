use super::CrmHttpError;
use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, Utc};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;
use {entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService};

use crate::axum_extractors::CrmCompanyAccessLevelExtractor;
use crm_core::{model::CrmContact, service::CrmService};

use super::CrmRouterState;

/// A CRM contact as returned by `GET /crm/companies/{company_id}/contacts`.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CrmContactResponse {
    /// The id of the contact record.
    pub id: Uuid,
    /// The id of the company the contact belongs to; absent for a
    /// contact without a company.
    pub company_id: Option<Uuid>,
    /// The contact's primary email address; absent for contacts added by
    /// name alone.
    pub email: Option<String>,
    /// Every address the contact is known by: the primary first, then the
    /// rest oldest first. Older servers omit it; clients then show `email`.
    #[schema(required = false)]
    pub emails: Vec<String>,
    /// Phone numbers; omitted by servers that predate phone editing.
    #[schema(required = false)]
    pub phones: Vec<ContactPhoneResponse>,
    /// Whether the primary address uses a known personal provider. Linking
    /// or switching the company needs this and `companyDomain = false`.
    /// Older servers omit this classification; clients must then keep it read-only.
    #[schema(required = false)]
    pub personal_email: bool,
    /// Whether the contact has an address on one of its company's domains.
    /// Such a contact cannot be unlinked from the company or moved to another.
    /// Older servers omit this classification; clients must then keep it read-only.
    #[schema(required = false)]
    pub company_domain: bool,
    /// The addresses on one of the company's domains. The last one cannot be
    /// removed while the contact is linked to the company.
    #[schema(required = false)]
    pub company_domain_emails: Vec<String>,
    /// Display name observed for the contact, if any.
    pub name: Option<String>,
    /// The person's LinkedIn profile (`https://www.linkedin.com/in/<slug>`),
    /// null when unset. Older servers omit it; clients then can't set one.
    #[schema(required = false)]
    pub linkedin_url: Option<String>,
    /// The person's role at their company, such as Owner, null when unset.
    /// Older servers omit it; clients then can't set one.
    #[schema(required = false)]
    pub role: Option<String>,
    /// Whether the contact is hidden from CRM listings for the
    /// requesting team. Non-admin viewers never see `hidden = true`
    /// rows (the endpoint filters them out); admin/owner callers see
    /// hidden contacts so they can render the right toggle state.
    pub hidden: bool,
    /// Earliest known interaction with this contact.
    pub first_interaction: DateTime<Utc>,
    /// Most recent known interaction with this contact.
    pub last_interaction: DateTime<Utc>,
    /// When the contact record was created.
    pub created_at: DateTime<Utc>,
    /// When the contact record was last updated.
    pub updated_at: DateTime<Utc>,
}

/// A canonical dial target with its human-readable label.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContactPhoneResponse {
    /// E.164 number used in a tel: link.
    pub phone: String,
    /// Number formatted for reading.
    pub formatted: String,
}

impl From<String> for ContactPhoneResponse {
    fn from(phone: String) -> Self {
        let formatted = phone_number::PhoneNumber::parse(&phone)
            .map(|number| number.readable())
            .unwrap_or_else(|| phone.clone());
        Self { phone, formatted }
    }
}

impl From<CrmContact> for CrmContactResponse {
    fn from(c: CrmContact) -> Self {
        Self {
            id: c.id,
            company_id: c.company_id,
            personal_email: c.has_personal_email(),
            company_domain: c.is_company_domain(),
            email: c.email,
            emails: c.emails,
            phones: c
                .phones
                .into_iter()
                .map(ContactPhoneResponse::from)
                .collect(),
            company_domain_emails: c.company_domain_emails,
            name: c.name,
            linkedin_url: c.linkedin_url,
            role: c.role,
            hidden: c.hidden,
            first_interaction: c.first_interaction,
            last_interaction: c.last_interaction,
            created_at: c.created_at,
            updated_at: c.updated_at,
        }
    }
}

/// List the contacts of a CRM company. Access is enforced by
/// [`CrmCompanyAccessLevelExtractor`]: the user must be on the team that
/// owns the company. Hidden companies and hidden contacts are invisible
/// to plain members; admin/owner callers see hidden rows so they can
/// render the right unhide UI.
#[utoipa::path(
    get,
    path = "/crm/companies/{company_id}/contacts",
    operation_id = "list_company_contacts",
    params(
        ("company_id" = Uuid, Path, description = "The CRM company whose contacts to list"),
    ),
    responses(
        (status = 200, body = [CrmContactResponse]),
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
) -> Result<Json<Vec<CrmContactResponse>>, CrmHttpError> {
    let contacts = state
        .service
        .list_contacts_for_company(&access.receipt)
        .await?;

    Ok(Json(contacts.into_iter().map(Into::into).collect()))
}
