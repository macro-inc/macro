//! Rows of the Soup company listings, and the listing in name order.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::CompaniesRepositoryImpl;
use crm_core::{
    companies_repo::{CrmCompanyHiddenFilter, CrmCompanySoupCursor},
    model::{CrmCompany, CrmCompanyForSoup, CrmDomain, CrmError},
};

/// One company and one of its domains, contiguous per company with the
/// primary domain first.
pub(super) struct CompanySoupRow {
    pub(super) company_id: Uuid,
    pub(super) company_team_id: Uuid,
    pub(super) company_email_sync: bool,
    pub(super) company_hidden: bool,
    pub(super) company_private: bool,
    pub(super) company_created_at: DateTime<Utc>,
    pub(super) company_updated_at: DateTime<Utc>,
    pub(super) domain_id: Option<Uuid>,
    pub(super) domain: Option<String>,
    pub(super) domain_created_at: Option<DateTime<Utc>>,
    pub(super) display_name: Option<String>,
    pub(super) dir_description: Option<String>,
    pub(super) dir_icon_url: Option<String>,
    pub(super) custom_logo_file_id: Option<Uuid>,
    pub(super) viewed_at: Option<DateTime<Utc>>,
}

/// The first row of each company carries the primary domain's directory
/// metadata; the rest only add to its domains.
pub(super) fn fold_company_soup_rows(
    rows: Vec<CompanySoupRow>,
) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
    let mut result: Vec<CrmCompanyForSoup> = Vec::new();
    for row in rows {
        let company_id = row.company_id;
        if result.last().is_none_or(|c| c.company.id != company_id) {
            result.push(CrmCompanyForSoup {
                company: CrmCompany {
                    id: company_id,
                    team_id: row.company_team_id,
                    email_sync: row.company_email_sync,
                    hidden: row.company_hidden,
                    created_at: row.company_created_at,
                    updated_at: row.company_updated_at,
                    domains: Vec::new(),
                },
                name: row.display_name,
                description: row.dir_description,
                icon_url: super::company_logo_url(row.custom_logo_file_id, row.dir_icon_url)?,
                custom_logo_file_id: row.custom_logo_file_id,
                viewed_at: row.viewed_at,
                private: row.company_private,
            });
        }
        // LEFT JOIN gives an all-NULL domain row for companies with
        // zero domains — skip the push then.
        if let (Some(company), Some(id), Some(domain), Some(created_at)) = (
            result.last_mut(),
            row.domain_id,
            row.domain,
            row.domain_created_at,
        ) {
            company.company.domains.push(CrmDomain {
                id,
                company_id,
                domain,
                created_at,
            });
        }
    }
    Ok(result)
}

impl CompaniesRepositoryImpl {
    /// [`CrmCompanyListSort::Name`](crm_core::companies_repo::CrmCompanyListSort::Name)
    /// for `list_companies_for_soup`.
    #[expect(clippy::too_many_arguments, reason = "the listing's own arguments")]
    pub(super) async fn list_companies_by_name(
        &self,
        team_id: &Uuid,
        user_id: &str,
        actor: Option<&str>,
        company_ids: &[Uuid],
        hidden: CrmCompanyHiddenFilter,
        search: Option<&str>,
        ascending: bool,
        cursor: Option<CrmCompanySoupCursor>,
        limit: i64,
    ) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
        let cursor_ts = cursor.as_ref().map(|c| c.last_sort_ts);
        let cursor_id = cursor.as_ref().map(|c| c.last_id.to_string());
        let cursor_name = cursor.and_then(|c| c.last_name);
        let hidden_param = hidden.as_sql_param();
        // The name of every candidate is read before the page is cut, so the
        // read grows with the team.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let rows = sqlx::query_file_as!(
            CompanySoupRow,
            "src/companies_repo/list_companies_by_name.sql",
            team_id,
            company_ids,
            limit,
            ascending,
            hidden_param,
            cursor_ts,
            cursor_id,
            cursor_name,
            user_id,
            search,
            actor,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        fold_company_soup_rows(rows)
    }
}
