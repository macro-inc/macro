//! ListCompanies tool for browsing the caller team's CRM companies.

use ai_toolset::{AsyncTool, RequestContext, ServiceContext, ToolCallError, ToolResult};
use ai_toolset::{ToolAnnotated, ToolAnnotations};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;
use {
    entity_access_core::models::EntityType, entity_access_core::models::TeamRole,
    entity_access_core::ports::EntityAccessService,
};
use {properties_core::PropertiesService, properties_core::PropertyTargetKey};

use crm_core::{
    companies_repo::CrmCompanyListSort, company_search::company_search_text,
    model::CrmCompanyForSoup, service::CrmService,
};

use super::{CrmToolContext, caller_team_receipt, crm_error};

/// Default number of companies returned when `limit` is omitted.
const DEFAULT_LIMIT: u16 = 50;
/// Maximum number of companies a single call can return.
const MAX_LIMIT: u16 = 200;
/// How many companies are pulled from the repository before in-memory
/// filtering. Matches the CRM request cap used by the app (a team's CRM
/// list is capped around 500 rows per page).
const FETCH_LIMIT: i64 = 500;

/// A CRM company row returned by [`ListCompanies`].
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompanyListItem {
    /// The CRM company id. Use with GetCompany, GetEntityProperties /
    /// SetEntityProperty (entity_type=company).
    pub id: Uuid,
    /// Company display name, when resolved.
    pub name: Option<String>,
    /// The company's email domains, primary domain first.
    pub domains: Vec<String>,
    /// Whether the company is hidden from the team's CRM listings.
    pub hidden: bool,
    /// Most recent known email interaction with this company.
    pub last_interaction: DateTime<Utc>,
}

/// Response from the [`ListCompanies`] tool.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListCompaniesResponse {
    /// The matching CRM companies.
    pub companies: Vec<CompanyListItem>,
    /// Human-readable summary of the results.
    pub summary: String,
}

/// List the caller team's CRM companies.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[schemars(
    title = "ListCompanies",
    description = "List the CRM companies tracked by the authenticated user's team, sorted by most recent interaction. Each row includes the company id, name, domains and last interaction time. Narrow results with `search` (name/domain text). Use GetCompany for one company's full details (contacts + custom properties), and SetEntityProperty with entity_type=company to change a custom property. A company's deals (stage, owner, revenue) live on its pipeline entries: use FindPipelineEntries and UpdatePipelineEntries for them. Where GetCompany, SetEntityProperty or the pipeline tools are absent, do the same through ExecuteCode: macro.crm.companyById(), the company's properties() and setProperty(), and the macro.crm.pipelines handles."
)]
pub struct ListCompanies {
    /// Case-insensitive substring matched against company names and domains.
    #[schemars(
        description = "Case-insensitive substring matched against company names and domains (e.g. \"acme\" matches \"Acme Corp\" and \"acme.com\")."
    )]
    #[serde(default)]
    pub search: Option<String>,

    /// Also include hidden companies (team admin/owner only).
    #[schemars(
        description = "Also include companies hidden from the CRM. Defaults to false. Requires team admin or owner role."
    )]
    #[serde(default)]
    pub include_hidden: Option<bool>,

    /// Maximum number of companies to return (default 50, max 200).
    #[schemars(description = "Maximum number of companies to return. Defaults to 50; max 200.")]
    #[serde(default)]
    pub limit: Option<u16>,
}

impl ToolAnnotated for ListCompanies {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("List companies");
}

#[async_trait]
impl<CSvc, ESvc, PSvc> AsyncTool<CrmToolContext<CSvc, ESvc, PSvc>> for ListCompanies
where
    CSvc: CrmService,
    ESvc: EntityAccessService,
    PSvc: PropertiesService,
{
    type Output = ListCompaniesResponse;

    #[tracing::instrument(skip_all, fields(user_id=?request_context.user_id), err)]
    async fn call(
        &self,
        service_context: ServiceContext<CrmToolContext<CSvc, ESvc, PSvc>>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        tracing::info!(params=?self, "List CRM companies");

        let (team_receipt, role) =
            caller_team_receipt(&*service_context.entity_access_service, &request_context).await?;

        let include_hidden = self.include_hidden.unwrap_or(false);
        if include_hidden && !matches!(role, TeamRole::Admin | TeamRole::Owner) {
            return Err(ToolCallError {
                description: "include_hidden requires team admin or owner role".to_string(),
                internal_error: anyhow::anyhow!("caller is not a team admin/owner"),
            });
        }

        let limit = usize::from(self.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT));
        let user_id: &str = request_context.user_id.0.as_ref();

        // Fetch visible companies (and hidden ones when requested), most
        // recently active first, then filter in memory.
        let mut companies = service_context
            .service
            .list_companies_for_soup(
                &team_receipt,
                user_id,
                &[],
                Some(false),
                None,
                CrmCompanyListSort::UpdatedAt,
                None,
                FETCH_LIMIT,
            )
            .await
            .map_err(crm_error)?;
        if include_hidden {
            let hidden = service_context
                .service
                .list_companies_for_soup(
                    &team_receipt,
                    user_id,
                    &[],
                    Some(true),
                    None,
                    CrmCompanyListSort::UpdatedAt,
                    None,
                    FETCH_LIMIT,
                )
                .await
                .map_err(crm_error)?;
            companies.extend(hidden);
            companies.sort_by(|a, b| {
                b.company
                    .updated_at
                    .cmp(&a.company.updated_at)
                    .then_with(|| b.company.id.cmp(&a.company.id))
            });
        }

        retain_search(&mut companies, self.search.as_deref());

        let total_matching = companies.len();
        let items: Vec<CompanyListItem> = companies
            .into_iter()
            .take(limit)
            .map(to_list_item)
            .collect();

        let summary = if items.is_empty() {
            "No CRM companies match the given filters.".to_string()
        } else if total_matching > items.len() {
            format!(
                "Showing {} of {} matching CRM companies (sorted by most recent interaction). Narrow with search or raise limit.",
                items.len(),
                total_matching
            )
        } else {
            format!(
                "Found {} CRM compan{} (sorted by most recent interaction).",
                items.len(),
                if items.len() == 1 { "y" } else { "ies" }
            )
        };

        Ok(ListCompaniesResponse {
            companies: items,
            summary,
        })
    }
}

/// Keeps the companies whose name or a domain contains the search,
/// case-insensitively; a website address matches by its host, as on the
/// Companies list.
pub(super) fn retain_search(companies: &mut Vec<CrmCompanyForSoup>, search: Option<&str>) {
    if let Some(needle) = search.and_then(company_search_text) {
        let needle = needle.to_lowercase();
        companies.retain(|c| matches_search(c, &needle));
    }
}

fn matches_search(company: &CrmCompanyForSoup, needle: &str) -> bool {
    if company
        .name
        .as_deref()
        .is_some_and(|name| name.to_lowercase().contains(needle))
    {
        return true;
    }
    company
        .company
        .domains
        .iter()
        .any(|d| d.domain.to_lowercase().contains(needle))
}

fn to_list_item(company: CrmCompanyForSoup) -> CompanyListItem {
    CompanyListItem {
        id: company.company.id,
        name: company.name,
        domains: company
            .company
            .domains
            .iter()
            .map(|d| d.domain.clone())
            .collect(),
        hidden: company.company.hidden,
        // The repo fills `company.updated_at` from
        // `crm_companies.last_interaction`, so this really is the latest
        // email interaction, not a row-lifecycle timestamp.
        last_interaction: company.company.updated_at,
    }
}
