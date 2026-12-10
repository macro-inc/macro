//! Resolve CRM records and activity scope to the records their items match.
//!
//! Record visibility follows team membership and record visibility.
//! Activity excludes hidden records, including for admins. Email consent
//! and exclusions do not hide CRM records.

use properties_types::EntityType;
use uuid::Uuid;

use super::CompaniesRepositoryImpl;
use crm_core::{
    association::{CrmActivityEdge, CrmAssociation, CrmRecordAssociation},
    contact_listing::CrmContactListScope,
    model::CrmError,
};

impl CompaniesRepositoryImpl {
    /// A transaction on `pool` whose statements stop after 15 seconds, for
    /// the activity scope's reads.
    async fn bounded_read(
        pool: &sqlx::PgPool,
    ) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, CrmError> {
        let mut transaction = pool
            .begin()
            .await
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *transaction)
            .await
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        Ok(transaction)
    }

    pub(super) async fn query_association(
        &self,
        scope: CrmContactListScope<'_>,
        record: CrmAssociation,
    ) -> Result<Option<CrmRecordAssociation>, CrmError> {
        match record {
            CrmAssociation::Company(company_id) => {
                let rows = self.company_contacts(scope, company_id).await?;
                // One row per visible contact, or a single NULL-contact row
                // for a visible company without any; no rows means the
                // company itself is not visible. A merged company's old id
                // reads the company it was merged into.
                let Some((company_id, _)) = rows.first().copied() else {
                    return Ok(None);
                };
                Ok(Some(CrmRecordAssociation::company(
                    company_id,
                    rows.into_iter()
                        .filter_map(|(_, contact_id)| contact_id)
                        .collect(),
                )))
            }
            CrmAssociation::Activity => Ok(None),
            // A merged contact's old id reads the contact it was merged into.
            CrmAssociation::Contact(contact_id) => Ok(self
                .visible_contact(scope, contact_id)
                .await?
                .map(CrmRecordAssociation::contact)),
        }
    }

    #[tracing::instrument(name = "crm.activity_scope", skip_all, err)]
    pub(super) async fn query_activity(
        &self,
        scope: CrmContactListScope<'_>,
    ) -> Result<CrmRecordAssociation, CrmError> {
        let (viewer, team_id) = match scope {
            CrmContactListScope::Viewer(user_id) => (Some(user_id), None),
            CrmContactListScope::Team { team_id, .. } => (None, Some(team_id)),
        };
        // The read's cost follows the team's record count, so bound it.
        let mut transaction = Self::bounded_read(&self.pool).await?;
        // Every step is a probe by key, so the cost stays with the team's own
        // records whatever the planner knows about the tables. The teams are
        // collected into an array first, so every arm starts from its team
        // index. Each contact's addresses and each company's domains are read
        // behind an `OFFSET 0` fence: unfenced, the planner can hash the whole
        // address or domain table, which holds every team's rows. Contacts
        // without a company are narrowed to the team behind a fence too, so
        // the scan cannot start from every team's company-less contacts.
        // Domains and contacts are separate arms so neither is read once per
        // row of the other.
        let rows = sqlx::query!(
            r#"
            WITH scope AS (
                SELECT tu.team_id FROM team_user tu WHERE tu.user_id = $1 AND (tu.crm_access OR tu.team_role <> 'member')
                UNION ALL
                SELECT $2::uuid
            )
            SELECT co.id AS "company_id?", NULL::uuid AS "contact_id?",
                   LOWER(BTRIM(d.domain)) AS "domain?", NULL::text AS "email?"
            FROM crm_companies co
            LEFT JOIN LATERAL (
                SELECT d.domain FROM crm_domains d WHERE d.company_id = co.id OFFSET 0
            ) d ON TRUE
            WHERE NOT co.hidden
              AND co.team_id = ANY(ARRAY(SELECT team_id FROM scope))
              AND (co.visibility = 'team' OR co.user_id = $1)
            UNION ALL
            -- Contacts under a visible company.
            SELECT NULL, ct.id, NULL, address.email
            FROM crm_companies co
            -- Fence contacts by company before applying team and visibility filters.
            CROSS JOIN LATERAL (
                SELECT ct.id, ct.team_id, ct.hidden, ct.visibility, ct.user_id
                FROM crm_contacts ct
                WHERE ct.company_id = co.id
                OFFSET 0
            ) ct
            LEFT JOIN LATERAL (
                SELECT ce.email FROM crm_contact_emails ce WHERE ce.contact_id = ct.id OFFSET 0
            ) address ON TRUE
            WHERE NOT co.hidden
              AND co.team_id = ANY(ARRAY(SELECT team_id FROM scope))
              AND (co.visibility = 'team' OR co.user_id = $1)
              AND ct.team_id = co.team_id AND NOT ct.hidden
              AND (ct.visibility = 'team' OR ct.user_id = $1)
            UNION ALL
            -- Contacts without a company.
            SELECT NULL, ct.id, NULL, address.email
            FROM (
                SELECT ct.id, ct.company_id, ct.hidden, ct.visibility, ct.user_id
                FROM crm_contacts ct
                WHERE ct.team_id = ANY(ARRAY(SELECT team_id FROM scope))
                OFFSET 0
            ) ct
            LEFT JOIN LATERAL (
                SELECT ce.email FROM crm_contact_emails ce WHERE ce.contact_id = ct.id OFFSET 0
            ) address ON TRUE
            WHERE ct.company_id IS NULL
              AND NOT ct.hidden
              AND (ct.visibility = 'team' OR ct.user_id = $1)
            "#,
            viewer,
            team_id,
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        transaction
            .commit()
            .await
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        let mut company_ids = std::collections::BTreeSet::new();
        let mut contact_ids = std::collections::BTreeSet::new();
        let mut domains = std::collections::BTreeSet::new();
        let mut addresses = std::collections::BTreeSet::new();
        for row in rows {
            company_ids.extend(row.company_id);
            contact_ids.extend(row.contact_id);
            domains.extend(row.domain);
            addresses.extend(row.email);
        }
        Ok(CrmRecordAssociation {
            company_ids: company_ids.into_iter().collect(),
            contact_ids: contact_ids.into_iter().collect(),
            domains: domains.into_iter().collect(),
            addresses: addresses.into_iter().collect(),
        })
    }

    /// The items of `entity_types` whose Companies or Contacts property names a
    /// record of the activity scope [`Self::query_activity`] reads.
    #[tracing::instrument(
        name = "crm.activity_property_edges",
        skip_all,
        fields(entity_types = entity_types.len(), edges = tracing::field::Empty),
        err
    )]
    pub(super) async fn query_activity_property_edges(
        &self,
        scope: CrmContactListScope<'_>,
        entity_types: &[EntityType],
    ) -> Result<Vec<CrmActivityEdge>, CrmError> {
        if entity_types.is_empty() {
            return Ok(Vec::new());
        }
        // Authority comes from the primary even when the edge data is read
        // from a replica. Passing only current permitted team ids also fences
        // a stale replica membership after the viewer changes teams.
        let (viewer, team_ids) = match scope {
            CrmContactListScope::Viewer(user_id) => (
                Some(user_id),
                sqlx::query_scalar!(
                    r#"SELECT team_id FROM team_user
                       WHERE user_id = $1 AND (crm_access OR team_role <> 'member')"#,
                    user_id,
                )
                .fetch_all(&self.pool)
                .await
                .map_err(|error| CrmError::StorageLayerError(error.into()))?,
            ),
            CrmContactListScope::Team { team_id, .. } => (None, vec![team_id]),
        };
        if team_ids.is_empty() {
            return Ok(Vec::new());
        }
        // Bounded like the scope read it stands beside: both grow with the
        // scope's records. On the replica when one is set
        // ([`Self::with_activity_edges_replica`]).
        let mut transaction = Self::bounded_read(&self.activity_edges_pool).await?;
        let rows = sqlx::query_file!(
            "src/companies_repo/activity_property_edges.sql",
            &team_ids,
            entity_types as &[EntityType],
            viewer,
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        transaction
            .commit()
            .await
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        tracing::Span::current().record("edges", rows.len());
        Ok(rows
            .into_iter()
            .map(|row| CrmActivityEdge {
                entity_type: row.entity_type,
                entity_id: row.entity_id,
            })
            .collect())
    }

    // Each arm reads the company by primary key behind an `OFFSET 0` fence
    // before the team filter: with stale statistics a custom plan can
    // otherwise scan the team's companies.
    async fn company_contacts(
        &self,
        scope: CrmContactListScope<'_>,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, Option<Uuid>)>, CrmError> {
        let rows = match scope {
            CrmContactListScope::Viewer(user_id) => {
                sqlx::query!(
                    r#"
                    SELECT co.id AS "company_id!", ct.id AS "contact_id?"
                    FROM (
                        SELECT id, team_id, hidden, visibility, user_id
                        FROM crm_companies
                        WHERE id = COALESCE(
                            (SELECT a.company_id FROM crm_company_aliases a WHERE a.retired_id = $2),
                            $2
                        )
                        OFFSET 0
                    ) co
                    JOIN team_user tu ON tu.team_id = co.team_id AND tu.user_id = $1 AND (tu.crm_access OR tu.team_role <> 'member')
                    LEFT JOIN crm_contacts ct
                        ON ct.company_id = co.id
                       AND (NOT ct.hidden OR tu.team_role <> 'member')
                       AND (ct.visibility = 'team' OR ct.user_id = $1)
                    WHERE (NOT co.hidden OR tu.team_role <> 'member')
                      AND (co.visibility = 'team' OR co.user_id = $1)
                    ORDER BY ct.id
                    "#,
                    user_id,
                    company_id,
                )
                .map(|row| (row.company_id, row.contact_id))
                .fetch_all(&self.pool)
                .await
            }
            CrmContactListScope::Team {
                team_id,
                include_hidden,
            } => {
                sqlx::query!(
                    r#"
                    SELECT co.id AS "company_id!", ct.id AS "contact_id?"
                    FROM (
                        SELECT id, team_id, hidden, visibility
                        FROM crm_companies
                        WHERE id = COALESCE(
                            (SELECT a.company_id FROM crm_company_aliases a WHERE a.retired_id = $1),
                            $1
                        )
                        OFFSET 0
                    ) co
                    LEFT JOIN crm_contacts ct
                        ON ct.company_id = co.id AND (NOT ct.hidden OR $3) AND ct.visibility = 'team'
                    WHERE co.team_id = $2
                      AND (NOT co.hidden OR $3)
                      AND co.visibility = 'team'
                    ORDER BY ct.id
                    "#,
                    company_id,
                    team_id,
                    include_hidden,
                )
                .map(|row| (row.company_id, row.contact_id))
                .fetch_all(&self.pool)
                .await
            }
        };
        rows.map_err(|error| CrmError::StorageLayerError(error.into()))
    }

    /// The id of the contact `contact_id` names now, when the scope may see
    /// it. The contact is read by primary key behind an `OFFSET 0` fence
    /// before the team filter: unfenced, stale statistics can pick the team's
    /// `team_id` index and test every contact of the team against the id.
    async fn visible_contact(
        &self,
        scope: CrmContactListScope<'_>,
        contact_id: Uuid,
    ) -> Result<Option<Uuid>, CrmError> {
        let visible = match scope {
            CrmContactListScope::Viewer(user_id) => {
                sqlx::query_scalar!(
                    r#"
                    SELECT ct.id AS "id!"
                    FROM (
                        SELECT id, team_id, company_id, hidden, visibility, user_id
                        FROM crm_contacts
                        WHERE id = COALESCE(
                              (SELECT a.contact_id FROM crm_contact_aliases a WHERE a.retired_id = $2),
                              $2
                          )
                        OFFSET 0
                    ) ct
                    LEFT JOIN crm_companies co ON co.id = ct.company_id
                    JOIN team_user tu ON tu.team_id = ct.team_id AND tu.user_id = $1 AND (tu.crm_access OR tu.team_role <> 'member')
                    WHERE (NOT (ct.hidden OR co.hidden IS TRUE) OR tu.team_role <> 'member')
                      AND (ct.visibility = 'team' OR ct.user_id = $1)
                      AND (ct.company_id IS NULL OR (co.team_id = ct.team_id AND (co.visibility = 'team' OR co.user_id = $1)))
                    "#,
                    user_id,
                    contact_id,
                )
                .fetch_optional(&self.pool)
                .await
            }
            CrmContactListScope::Team {
                team_id,
                include_hidden,
            } => {
                sqlx::query_scalar!(
                    r#"
                    SELECT ct.id AS "id!"
                    FROM (
                        SELECT id, team_id, company_id, hidden, visibility
                        FROM crm_contacts
                        WHERE id = COALESCE(
                              (SELECT a.contact_id FROM crm_contact_aliases a WHERE a.retired_id = $1),
                              $1
                          )
                        OFFSET 0
                    ) ct
                    LEFT JOIN crm_companies co ON co.id = ct.company_id
                    WHERE ct.team_id = $2
                      AND (NOT (ct.hidden OR co.hidden IS TRUE) OR $3)
                      AND ct.visibility = 'team'
                      AND (ct.company_id IS NULL OR (co.team_id = ct.team_id AND co.visibility = 'team'))
                    "#,
                    contact_id,
                    team_id,
                    include_hidden,
                )
                .fetch_optional(&self.pool)
                .await
            }
        };
        visible.map_err(|error| CrmError::StorageLayerError(error.into()))
    }
}
