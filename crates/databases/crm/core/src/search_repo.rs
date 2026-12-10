//! Port + domain types for CRM company search (name / domain).

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::model::{CrmCompanyForSoup, CrmError};

/// A single CRM company name/domain match.
#[derive(Debug, Clone)]
pub struct CrmCompanyNameMatch {
    /// The company id.
    pub id: Uuid,
    /// The company's display name.
    pub name: String,
    /// `name` with matched spans wrapped in `<macro_em>…</macro_em>`.
    pub name_highlighted: String,
    /// The company's last-interaction time (its "updated_at"), used as the
    /// sort + keyset-pagination key.
    pub updated_at: DateTime<Utc>,
}

/// Keyset cursor for company-name search. Seeks strictly past the last
/// row of the previous page under the `(updated_at DESC, id DESC)` sort.
/// `None` = first page.
#[derive(Debug, Clone, Copy)]
pub struct CrmCompanySearchCursor {
    /// `updated_at` of the previous page's last row.
    pub last_updated_at: DateTime<Utc>,
    /// Id of the previous page's last row; tiebreaks equal timestamps.
    pub last_id: Uuid,
}

/// Persistence port for CRM company search.
pub trait CrmSearchRepository:
    Clone + Send + Sync + 'static + super::auth::CrmMemberAccess
{
    /// Searches a team's CRM companies visible to `actor` by `term` over the
    /// company name and its domains (`crm_domains.domain`), case-insensitive
    /// substring match, leaving out a company whose name or a domain holds one
    /// of `excluded_terms`. `company_ids` restricts to those ids when
    /// non-empty; `hidden` selects the visible (`None`/`Some(false)`) or hidden
    /// (`Some(true)`) set. Hidden rows are returned only when `include_hidden`
    /// is true (admin/owner); a non-admin requesting `Some(true)` gets no rows.
    /// `actor` of `None` restricts to Team-visible companies. Results are
    /// ordered `(updated_at DESC, id DESC)` and capped at `limit`; pass
    /// `cursor` to seek past a previous page.
    #[expect(
        clippy::too_many_arguments,
        reason = "Company name search takes team, term, excluded terms, exact IDs, archive filter, archive permission, visibility actor, page limit, and keyset cursor"
    )]
    fn search_company_names_for_viewer(
        &self,
        team_id: &Uuid,
        term: &str,
        excluded_terms: &[String],
        company_ids: &[Uuid],
        hidden: Option<bool>,
        include_hidden: bool,
        actor: Option<&str>,
        limit: i64,
        cursor: Option<CrmCompanySearchCursor>,
    ) -> impl Future<Output = Result<Vec<CrmCompanyNameMatch>, CrmError>> + Send;

    /// Hydrate a set of matched company ids (scoped to `team_id` and visible to
    /// `actor`) into the full listing shape — directory display
    /// name/description from the primary (earliest-created) domain plus the
    /// company's domains. This is the batch enrich step: same join shape as the
    /// single-company `get_company_for_team_for_viewer`, minus contacts.
    /// Companies not owned by the team or invisible to `actor` are silently
    /// dropped, as are hidden companies unless `include_hidden` is true
    /// (admin/owner) — matching `get_company_for_team_for_viewer`'s gate, so a
    /// member can't enrich a hidden id. Result order is unspecified — callers
    /// re-order by the match results.
    fn enrich_companies_for_viewer(
        &self,
        team_id: &Uuid,
        company_ids: &[Uuid],
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<Vec<CrmCompanyForSoup>, CrmError>> + Send;
}
