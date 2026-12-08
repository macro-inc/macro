//! Postgres implementation of [`CrmSearchRepository`].

use sqlx::PgPool;
use uuid::Uuid;

use crm_core::{
    model::{CrmCompany, CrmCompanyForSoup, CrmDomain, CrmError},
    search_repo::{CrmCompanyNameMatch, CrmCompanySearchCursor, CrmSearchRepository},
};

#[cfg(test)]
mod test;

/// PostgreSQL-backed [`CrmSearchRepository`].
#[derive(Clone)]
pub struct CrmSearchRepositoryImpl {
    /// Pool connected to macrodb.
    pool: PgPool,
    access_pool: PgPool,
}

impl CrmSearchRepositoryImpl {
    /// Creates a new CrmSearchRepositoryImpl.
    pub fn new(pool: PgPool) -> Self {
        Self {
            access_pool: pool.clone(),
            pool,
        }
    }

    /// Keep data reads on their existing pool while checking access on primary.
    pub fn with_access_pool(mut self, primary: PgPool) -> Self {
        self.access_pool = primary;
        self
    }
}

/// Escapes regex metacharacters so `term` is treated literally inside the
/// highlight `regexp_replace`.
fn escape_regex(term: &str) -> String {
    const SPECIAL: &[char] = &[
        '\\', '.', '+', '*', '?', '(', ')', '[', ']', '{', '}', '^', '$', '|',
    ];
    let mut out = String::with_capacity(term.len() * 2);
    for c in term.chars() {
        if SPECIAL.contains(&c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Escapes LIKE wildcards so `term` matches literally. Relies on Postgres's
/// default `\` escape character for ILIKE, so no `ESCAPE` clause is needed.
fn escape_like(term: &str) -> String {
    let mut out = String::with_capacity(term.len() * 2);
    for c in term.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

impl CrmSearchRepository for CrmSearchRepositoryImpl {
    #[tracing::instrument(
        skip(self, term, excluded_terms),
        fields(term_len = term.len(), excluded_terms = excluded_terms.len()),
        err
    )]
    async fn search_company_names(
        &self,
        team_id: &Uuid,
        term: &str,
        excluded_terms: &[String],
        company_ids: &[Uuid],
        hidden: Option<bool>,
        include_hidden: bool,
        limit: i64,
        cursor: Option<CrmCompanySearchCursor>,
    ) -> Result<Vec<CrmCompanyNameMatch>, CrmError> {
        let pattern = format!("%{}%", escape_like(term));
        let excluded_patterns: Vec<String> = excluded_terms
            .iter()
            .map(|excluded| format!("%{}%", escape_like(excluded)))
            .collect();
        let highlight = format!("({})", escape_regex(term));
        let cursor_ts = cursor.map(|c| c.last_updated_at);
        let cursor_id = cursor.map(|c| c.last_id);

        // Display names resolve as: the team-scoped
        // `crm_companies.custom_name` override (manual creation) when
        // set, otherwise the primary
        // (earliest-created) domain's `crm_domain_directory` name,
        // mirroring `list_companies_for_soup` — so we match over the
        // override, the domain string, and the directory name. `$2`
        // (hidden) defaults to visible-only when NULL. The keyset guard
        // ($7/$8) seeks past the previous page under the
        // `(updated_at DESC, id DESC)` sort; NULL = first page. `$10`
        // holds the words a minus leaves out, checked only on the sorted
        // matches behind the first `OFFSET 0`, so the `LIMIT` stops the
        // check once a page is full; the second keeps it a probe of one
        // company's domains, which the planner would otherwise hash over
        // every team's domains.
        let rows = sqlx::query!(
            r#"
            WITH matched AS (
                SELECT candidate.id, candidate.custom_name, candidate.updated_at
                FROM (
                    SELECT c.id, c.custom_name, c.last_interaction AS updated_at
                    FROM crm_companies c
                    WHERE c.team_id = $1
                      AND (
                          (c.hidden = FALSE AND ($2::bool IS NULL OR $2 = FALSE))
                          OR (c.hidden = TRUE AND $2 = TRUE AND $9)
                      )
                      AND (cardinality($3::uuid[]) = 0 OR c.id = ANY($3))
                      AND (
                          c.custom_name ILIKE $4
                          OR EXISTS (
                              SELECT 1
                              FROM crm_domains d
                              LEFT JOIN crm_domain_directory dd
                                  ON LOWER(dd.domain) = LOWER(d.domain)
                              WHERE d.company_id = c.id
                                AND (d.domain ILIKE $4 OR dd.name ILIKE $4)
                          )
                      )
                      AND ($7::timestamptz IS NULL OR (c.last_interaction, c.id) < ($7, $8))
                    ORDER BY c.last_interaction DESC, c.id DESC
                    OFFSET 0
                ) candidate
                WHERE cardinality($10::text[]) = 0
                   OR NOT (
                       COALESCE(candidate.custom_name ILIKE ANY($10::text[]), false)
                       OR EXISTS (
                           SELECT 1
                           FROM crm_domains d
                           LEFT JOIN crm_domain_directory dd
                               ON LOWER(dd.domain) = LOWER(d.domain)
                           WHERE d.company_id = candidate.id
                             AND d.team_id = $1
                             AND (
                                 d.domain ILIKE ANY($10::text[])
                                 OR dd.name ILIKE ANY($10::text[])
                             )
                           OFFSET 0
                       )
                   )
                ORDER BY candidate.updated_at DESC, candidate.id DESC
                LIMIT $5
            ),
            primary_domain AS (
                SELECT DISTINCT ON (d.company_id)
                    d.company_id,
                    COALESCE(dd.name, d.domain) AS display_name
                FROM crm_domains d
                LEFT JOIN crm_domain_directory dd
                    ON LOWER(dd.domain) = LOWER(d.domain)
                WHERE d.company_id IN (SELECT id FROM matched)
                ORDER BY d.company_id, d.created_at ASC NULLS LAST
            )
            SELECT
                m.id                                  AS "id!",
                COALESCE(m.custom_name, pd.display_name, '') AS "name!",
                regexp_replace(
                    COALESCE(m.custom_name, pd.display_name, ''),
                    $6, '<macro_em>\1</macro_em>', 'gi'
                )                                     AS "name_highlighted!",
                m.updated_at                          AS "updated_at!"
            FROM matched m
            LEFT JOIN primary_domain pd ON pd.company_id = m.id
            ORDER BY m.updated_at DESC, m.id DESC
            "#,
            team_id,
            hidden,
            company_ids,
            pattern,
            limit,
            highlight,
            cursor_ts,
            cursor_id,
            include_hidden,
            &excluded_patterns,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(rows
            .into_iter()
            .map(|r| CrmCompanyNameMatch {
                id: r.id,
                name: r.name,
                name_highlighted: r.name_highlighted,
                updated_at: r.updated_at,
            })
            .collect())
    }

    #[tracing::instrument(skip(self), err)]
    async fn enrich_companies(
        &self,
        team_id: &Uuid,
        company_ids: &[Uuid],
        include_hidden: bool,
    ) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
        // Batch form of `get_company_for_team`'s hydration (minus
        // contacts): one row per (company, domain), domains ordered
        // `created_at ASC` so the first row per company carries the
        // primary domain's directory name/description. `first_interaction`
        // / `last_interaction` fill the CrmCompany created_at / updated_at
        // slots — same convention as the soup listing. The outer
        // `(last_interaction DESC, id DESC)` keeps each company's rows
        // contiguous and gives a deterministic order.
        let rows = sqlx::query!(
            r#"
            SELECT
                c.id                AS "company_id!",
                c.team_id           AS "company_team_id!",
                c.email_sync        AS "company_email_sync!",
                c.hidden            AS "company_hidden!",
                c.first_interaction AS "company_created_at!",
                c.last_interaction  AS "company_updated_at!",
                d.id                AS "domain_id?",
                d.domain            AS "domain?",
                d.created_at        AS "domain_created_at?",
                COALESCE(c.custom_name, dd.name) AS "display_name?",
                dd.description      AS "dir_description?",
                dd.icon_url         AS "dir_icon_url?",
                c.custom_logo_file_id AS "custom_logo_file_id?"
            FROM crm_companies c
            LEFT JOIN crm_domains d ON d.company_id = c.id
            LEFT JOIN crm_domain_directory dd
                ON LOWER(dd.domain) = LOWER(d.domain)
            WHERE c.team_id = $1
              AND c.id = ANY($2)
              AND ($3 OR c.hidden = FALSE)
            ORDER BY c.last_interaction DESC, c.id DESC, d.created_at ASC NULLS LAST
            "#,
            team_id,
            company_ids,
            include_hidden,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        // First row per company carries the primary domain's directory
        // metadata; remaining rows only contribute to `domains`.
        let mut result: Vec<CrmCompanyForSoup> = Vec::new();
        for row in rows {
            let cid = row.company_id;
            if result.last().is_none_or(|c| c.company.id != cid) {
                result.push(CrmCompanyForSoup {
                    company: CrmCompany {
                        id: cid,
                        team_id: row.company_team_id,
                        email_sync: row.company_email_sync,
                        hidden: row.company_hidden,
                        created_at: row.company_created_at,
                        updated_at: row.company_updated_at,
                        domains: Vec::new(),
                    },
                    name: row.display_name,
                    description: row.dir_description,
                    icon_url: crate::companies_repo::company_logo_url(
                        row.custom_logo_file_id,
                        row.dir_icon_url,
                    )?,
                    custom_logo_file_id: row.custom_logo_file_id,
                    // Search results aren't resolved against per-user view
                    // history; the soup listing path supplies viewed_at.
                    viewed_at: None,
                });
            }
            // LEFT JOIN yields an all-NULL domain row for companies with
            // zero domains — skip the push then.
            if let (Some(did), Some(domain), Some(created_at)) =
                (row.domain_id, row.domain, row.domain_created_at)
            {
                result.last_mut().unwrap().company.domains.push(CrmDomain {
                    id: did,
                    company_id: cid,
                    domain,
                    created_at,
                });
            }
        }

        Ok(result)
    }
}

impl crm_core::auth::CrmMemberAccess for CrmSearchRepositoryImpl {
    async fn member_has_crm_access(
        &self,
        team_id: Uuid,
        user_id: &str,
    ) -> Result<bool, crm_core::model::CrmError> {
        super::member_access::member_has_crm_access(&self.access_pool, team_id, user_id).await
    }
}
