//! Company and contact chip titles for many ids in one statement per kind.
//!
//! Visibility is the single reads' (`get_crm_company_access` and
//! `get_crm_contact_access` in `entity_access`, then `get_company_for_team`
//! and `get_contact_for_team`): the viewer must belong to the record's team,
//! have effective CRM access, and a plain member sees no hidden company,
//! hidden contact, or contact under a hidden company. Admins and owners see
//! hidden records. Private records and people under a private company are
//! visible only to their owner, including when the viewer is an admin or owner
//! of the team.
//!
//! The id of a company or contact merged away previews the record it was
//! merged into, with that record's visibility.
//!
//! Each statement reads its records by primary key behind an `OFFSET 0`
//! fence, then checks the team. Unfenced, a custom plan can AND the ids with
//! the viewer team's whole `team_id` index, which grows with the team; the
//! planner assumes few of the ids belong to it.

use uuid::Uuid;

use super::CompaniesRepositoryImpl;
use crm_core::{
    model::CrmError,
    previews::{CrmCompanyPreview, CrmContactPreview},
};

impl CompaniesRepositoryImpl {
    #[tracing::instrument(name = "crm.preview_companies", skip_all, fields(id_count = company_ids.len()), err)]
    pub(super) async fn query_company_previews(
        &self,
        viewer_id: &str,
        company_ids: &[Uuid],
    ) -> Result<Vec<CrmCompanyPreview>, CrmError> {
        // The name is the company read's: the team's override, else the
        // directory name of the first domain by `created_at`, which also
        // titles a company with neither. Each company reads only its own
        // domains, through `crm_domains_company_id_idx`.
        sqlx::query_as!(
            CrmCompanyPreview,
            r#"
            SELECT
                requested.id AS "id!",
                requested.merged_into AS "merged_into?",
                COALESCE(c.custom_name, dd.name) AS "name?",
                primary_domain.domain AS "primary_domain?",
                c.last_interaction AS "updated_at!"
            FROM (
                SELECT
                    ids.id,
                    (
                        SELECT a.company_id
                        FROM crm_company_aliases a
                        WHERE a.retired_id = ids.id
                    ) AS merged_into
                FROM (SELECT DISTINCT id FROM unnest($2::uuid[]) AS ids (id)) ids
                OFFSET 0
            ) requested
            CROSS JOIN LATERAL (
                SELECT id, team_id, custom_name, hidden, last_interaction
                FROM crm_companies
                WHERE id = COALESCE(requested.merged_into, requested.id)
                  AND (visibility = 'team' OR user_id = $1)
                OFFSET 0
            ) c
            JOIN team_user tu
                ON tu.team_id = c.team_id
               AND tu.user_id = $1
               AND (tu.crm_access OR tu.team_role <> 'member')
            LEFT JOIN LATERAL (
                SELECT d.domain
                FROM crm_domains d
                WHERE d.company_id = c.id
                ORDER BY d.created_at, d.id
                LIMIT 1
            ) primary_domain ON TRUE
            LEFT JOIN crm_domain_directory dd
                ON LOWER(dd.domain) = LOWER(primary_domain.domain)
            WHERE NOT c.hidden OR tu.team_role <> 'member'
            "#,
            viewer_id,
            company_ids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| CrmError::StorageLayerError(error.into()))
    }

    #[tracing::instrument(name = "crm.preview_contacts", skip_all, fields(id_count = contact_ids.len()), err)]
    pub(super) async fn query_contact_previews(
        &self,
        viewer_id: &str,
        contact_ids: &[Uuid],
    ) -> Result<Vec<CrmContactPreview>, CrmError> {
        sqlx::query_as!(
            CrmContactPreview,
            r#"
            SELECT
                requested.id AS "id!",
                requested.merged_into AS "merged_into?",
                ct.name,
                ct.email,
                ct.updated_at AS "updated_at!"
            FROM (
                SELECT
                    ids.id,
                    (
                        SELECT a.contact_id
                        FROM crm_contact_aliases a
                        WHERE a.retired_id = ids.id
                    ) AS merged_into
                FROM (SELECT DISTINCT id FROM unnest($2::uuid[]) AS ids (id)) ids
                OFFSET 0
            ) requested
            CROSS JOIN LATERAL (
                SELECT id, team_id, company_id, name, email, hidden, updated_at
                FROM crm_contacts
                WHERE id = COALESCE(requested.merged_into, requested.id)
                  AND (visibility = 'team' OR user_id = $1)
                OFFSET 0
            ) ct
            JOIN team_user tu
                ON tu.team_id = ct.team_id
               AND tu.user_id = $1
               AND (tu.crm_access OR tu.team_role <> 'member')
            LEFT JOIN crm_companies co
                ON co.id = ct.company_id
            WHERE (NOT (ct.hidden OR co.hidden IS TRUE) OR tu.team_role <> 'member')
              AND (co.id IS NULL OR co.visibility = 'team' OR co.user_id = $1)
            "#,
            viewer_id,
            contact_ids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| CrmError::StorageLayerError(error.into()))
    }
}
