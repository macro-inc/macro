//! Toolset inbound adapter for the CRM domain.
//!
//! Exposes team-scoped CRM company tools (`ListCompanies`, `GetCompany`,
//! `CreateCompany`, `CreateContact`, `AddCompanyDomain`,
//! `RemoveCompanyDomain`, `SetCompanyLogo`) to AI agents. A company's custom properties are
//! written through the properties toolset's `SetEntityProperty` with
//! `entity_type = company`. Its deals (stage, owner, revenue) live on
//! pipeline entries, which have their own tools in [`pipelines`].

mod company_domains;
mod company_logo;
mod create_company;
mod create_contact;
mod get_company;
mod list_companies;
pub mod merge;
pub mod pipelines;
pub mod transfer;

#[cfg(test)]
mod test;

use std::sync::Arc;

use ai_toolset::{AsyncToolCollection, RequestContext, ToolCallError};
use properties_core::PropertiesService;
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::Entity,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType, entity_access_core::models::MemberTeamRole,
    entity_access_core::models::RequiredPermission, entity_access_core::models::TeamRole,
    entity_access_core::ports::EntityAccessService,
};

use crm_core::{
    auth::{CrmCompanyReceipt, CrmReceiptError, CrmTeamReceipt},
    model::CrmError,
    service::CrmService,
};

pub use company_domains::{AddCompanyDomain, CompanyDomainsResponse, RemoveCompanyDomain};
pub use company_logo::{SetCompanyLogo, SetCompanyLogoResponse};
pub use create_company::{CreateCompany, CreateCompanyResponse};
pub use create_contact::{CreateContact, CreateContactResponse};
pub use get_company::{GetCompany, GetCompanyResponse};
pub use list_companies::{ListCompanies, ListCompaniesResponse};

/// Service context for CRM AI tools.
pub struct CrmToolContext<CSvc, ESvc, PSvc>
where
    CSvc: CrmService,
    ESvc: EntityAccessService,
    PSvc: PropertiesService,
{
    /// The CRM service used to read company records.
    pub service: Arc<CSvc>,
    /// The entity access service used to resolve the caller's team
    /// membership and CRM entity permissions.
    pub entity_access_service: Arc<ESvc>,
    /// The properties domain service used to read company property values.
    pub properties: Arc<PSvc>,
}

impl<CSvc, ESvc, PSvc> Clone for CrmToolContext<CSvc, ESvc, PSvc>
where
    CSvc: CrmService,
    ESvc: EntityAccessService,
    PSvc: PropertiesService,
{
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            entity_access_service: self.entity_access_service.clone(),
            properties: self.properties.clone(),
        }
    }
}

impl<CSvc, ESvc, PSvc> CrmToolContext<CSvc, ESvc, PSvc>
where
    CSvc: CrmService,
    ESvc: EntityAccessService,
    PSvc: PropertiesService,
{
    /// Create a new CRM tool context.
    pub fn new(service: CSvc, entity_access_service: ESvc, properties: Arc<PSvc>) -> Self {
        Self {
            service: Arc::new(service),
            entity_access_service: Arc::new(entity_access_service),
            properties,
        }
    }
}

/// Create the CRM toolset.
pub fn crm_toolset<CSvc, ESvc, PSvc>() -> AsyncToolCollection<CrmToolContext<CSvc, ESvc, PSvc>>
where
    CSvc: CrmService,
    ESvc: EntityAccessService,
    PSvc: PropertiesService,
{
    AsyncToolCollection::new()
        .add_tool::<ListCompanies, CrmToolContext<CSvc, ESvc, PSvc>>()
        .add_tool::<GetCompany, CrmToolContext<CSvc, ESvc, PSvc>>()
        .add_tool::<SetCompanyLogo, CrmToolContext<CSvc, ESvc, PSvc>>()
        .add_tool::<CreateCompany, CrmToolContext<CSvc, ESvc, PSvc>>()
        .add_tool::<CreateContact, CrmToolContext<CSvc, ESvc, PSvc>>()
        .add_tool::<AddCompanyDomain, CrmToolContext<CSvc, ESvc, PSvc>>()
        .add_tool::<RemoveCompanyDomain, CrmToolContext<CSvc, ESvc, PSvc>>()
}

/// Resolve the caller's team and mint a member-level team receipt for
/// CRM listing calls. Errors with an actionable message when the caller
/// has no team.
pub(crate) async fn caller_team_receipt<ESvc>(
    entity_access_service: &ESvc,
    request_context: &RequestContext,
) -> Result<(CrmTeamReceipt<MemberTeamRole>, TeamRole), ToolCallError>
where
    ESvc: EntityAccessService,
{
    let team_info = entity_access_service
        .get_user_team(&request_context.user_id)
        .await
        .map_err(team_access_error)?;

    let Some(team_info) = team_info else {
        return Err(ToolCallError {
            description: "user is not in a team, so there is no team CRM to query".to_string(),
            internal_error: anyhow::anyhow!("user is not in a team"),
        });
    };

    let receipt = EntityAccessReceipt::try_new_authenticated_user(
        request_context.user_id.clone(),
        Entity {
            entity_id: team_info.team_id.to_string(),
            entity_type: EntityType::Team,
        },
        EntityPermission::TeamRole {
            role: team_info.role,
        },
    )
    .map_err(team_access_error)?;

    let receipt = CrmTeamReceipt::from_team_receipt(receipt).map_err(crm_error)?;

    Ok((receipt, team_info.role))
}

/// Resolve the caller's permission on a CRM company (derived from their
/// role on the owning team) and mint a receipt for it at level `T`. Access failures collapse to "not found" so company ids
/// can't be probed across teams. A merged company's old id names the company
/// it was merged into: act on the receipt's id, not the argument.
pub(crate) async fn company_receipt<T, ESvc>(
    entity_access_service: &ESvc,
    request_context: &RequestContext,
    company_id: Uuid,
) -> Result<CrmCompanyReceipt<T>, ToolCallError>
where
    T: RequiredPermission,
    ESvc: EntityAccessService,
{
    let company_id = entity_access_service
        .current_entity_id(&company_id.to_string(), EntityType::CrmCompany)
        .await
        .map_err(|e| ToolCallError {
            description: "failed to verify access to the CRM company".to_string(),
            internal_error: e.into(),
        })?;
    let receipt = CrmCompanyReceipt::for_current_id(
        entity_access_service,
        request_context.user_id.clone(),
        company_id,
    )
    .await
    .map_err(|error| match error {
        CrmReceiptError::Lookup(
            AccessError::Unauthorized
            | AccessError::UnauthorizedWithMessage(_)
            | AccessError::NotFound(_),
        )
        | CrmReceiptError::Insufficient => company_not_found(),
        CrmReceiptError::Lookup(error) | CrmReceiptError::Mint(error) => ToolCallError {
            description: "failed to verify access to the CRM company".to_string(),
            internal_error: error.into(),
        },
    })?;
    Ok(receipt)
}

fn company_not_found() -> ToolCallError {
    ToolCallError {
        description: "CRM company not found or not accessible to the caller's team".to_string(),
        internal_error: anyhow::anyhow!("crm company not found or not accessible"),
    }
}

/// Map an [`AccessError`] into an actionable tool error.
pub(crate) fn team_access_error(err: AccessError) -> ToolCallError {
    let description = match err {
        AccessError::Unauthorized | AccessError::UnauthorizedWithMessage(_) => {
            "user is not a member of a team"
        }
        AccessError::NotFound(_) => "team not found",
        AccessError::BadRequest(_) => "invalid team membership",
        AccessError::Unavailable(_) | AccessError::Internal(_) => {
            "failed to verify team membership"
        }
    };

    ToolCallError {
        description: description.to_string(),
        internal_error: err.into(),
    }
}

/// Map a [`CrmError`] into an actionable tool error.
pub(crate) fn crm_error(err: CrmError) -> ToolCallError {
    ToolCallError {
        description: crm_error_description(&err),
        internal_error: err.into(),
    }
}

/// What went wrong, in words the model can act on.
pub(crate) fn crm_error_description(err: &CrmError) -> String {
    match err {
        CrmError::CompanyNotFoundForTeam => {
            "CRM company not found for the caller's team".to_string()
        }
        CrmError::ContactNotFoundForTeam => {
            "CRM contact not found for the caller's team".to_string()
        }
        CrmError::InvalidRequest(msg) => msg.clone(),
        CrmError::BlocksConnectedMailbox(reason) => reason.to_string(),
        CrmError::CrmDisabledForTeam => "CRM is turned off for the caller's team".to_string(),
        CrmError::CompanyAlreadyExistsForTeam => {
            "the team already tracks a company with that domain; find it with ListCompanies (search by the domain) and use its id. If it is not listed, a team admin or owner can search again with include_hidden; otherwise it is a company the caller can't see, and it can't be used here".to_string()
        }
        CrmError::CompanyDomainTaken(Some(holder)) => format!(
            "the domain already belongs to another company of the team, {} (company id {}){}; a domain belongs to one company at a time",
            holder.name.as_deref().unwrap_or("unnamed"),
            holder.company_id,
            if holder.hidden { ", which is archived" } else { "" },
        ),
        CrmError::CompanyDomainTaken(None) => {
            "the domain already belongs to a company of the team the caller can't see, so neither the domain nor an address at it can be used here".to_string()
        }
        CrmError::CompanyHidden => crate::axum_router::COMPANY_ARCHIVED_REFUSAL.to_string(),
        CrmError::CompanyDomainAdminRequired => {
            "the company's email sync is off, so only a team admin or owner can remove its domains".to_string()
        }
        CrmError::ContactAlreadyExistsForCompany => {
            "the company already has a contact with that email".to_string()
        }
        CrmError::StageEditRoleRequired(role) => format!(
            "editing deal stages requires the {} team role",
            role.as_db_str()
        ),
        CrmError::Upstream(error) => error.to_string(),
        CrmError::ContactPhonesAvailabilityUnknown
        | CrmError::PrivateRecordsUnavailable
        | CrmError::PrivateRecordsAvailabilityUnknown
        | CrmError::PrivateRecordRefused(_)
        | CrmError::LogoUrlImportRefused => err.to_string(),
        _ => "CRM request failed".to_string(),
    }
}
