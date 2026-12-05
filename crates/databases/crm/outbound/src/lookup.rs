//! Postgres implementation of the message store's [`CrmParentReader`].

use std::{future::Future, pin::Pin};

use sqlx::PgPool;
use uuid::Uuid;
use {
    messages_core::models::MessageParent, messages_core::ports::CrmParentFacts,
    messages_core::ports::CrmParentReader,
};

#[cfg(test)]
mod test;

/// PostgreSQL-backed [`CrmParentReader`].
#[derive(Clone)]
pub struct PgCrmParentReader {
    pool: PgPool,
}

impl PgCrmParentReader {
    /// Create a reader over the shared MacroDB pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn company(&self, id: Uuid) -> Result<Option<CrmParentFacts>, sqlx::Error> {
        sqlx::query!(
            r#"
            SELECT c.team_id, c.id AS "company_id?",
                   COALESCE(c.custom_name, dd.name, primary_domain.domain) AS name
            FROM crm_companies c
            LEFT JOIN LATERAL (
                SELECT d.domain FROM crm_domains d
                WHERE d.company_id = c.id
                ORDER BY d.created_at ASC
                LIMIT 1
            ) primary_domain ON TRUE
            LEFT JOIN LATERAL (
                SELECT dd.name FROM crm_domain_directory dd
                WHERE LOWER(dd.domain) = LOWER(primary_domain.domain)
                LIMIT 1
            ) dd ON TRUE
            WHERE c.id = $1
            "#,
            id,
        )
        .fetch_optional(&self.pool)
        .await
        .map(|row| {
            row.map(|row| CrmParentFacts {
                team_id: row.team_id,
                company_id: row.company_id,
                name: row.name.unwrap_or_default(),
            })
        })
    }

    async fn deal_owners(&self, company: Uuid) -> Result<Vec<String>, sqlx::Error> {
        // Starts from the company's references in the partial
        // `idx_ep_database_row_references_gin`, as the pipelines repository's
        // `referencing_rows` does; only a primary cell of a live company
        // pipeline of the company's team counts. A pipeline's Owner is its
        // first person field named Owner, the rule the deal copy used.
        sqlx::query_scalar!(
            r#"WITH entry AS MATERIALIZED (
                   SELECT r.id AS row_id, r.table_id, ep.property_definition_id
                   FROM entity_properties ep
                   JOIN database_rows r
                     ON r.id = (CASE
                         WHEN ep.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                         THEN ep.entity_id
                     END)::uuid
                   WHERE ep.entity_type = 'DATABASE_ROW'
                     AND ep.values ->> 'type' = 'EntityReference'
                     AND ep.values -> 'value' @> jsonb_build_array(jsonb_build_object('entity_id', $1::uuid::text))
               )
               SELECT DISTINCT owner_ref ->> 'entity_id' AS "owner!"
               FROM entry
               JOIN crm_pipeline_entities p ON p.table_id = entry.table_id
               JOIN database_columns pc
                 ON pc.id = p.primary_column_id
                AND pc.property_definition_id = entry.property_definition_id
               CROSS JOIN LATERAL (
                   SELECT cell.values -> 'value' AS refs
                   FROM database_columns c
                   JOIN property_definitions d ON d.id = c.property_definition_id
                   JOIN entity_properties cell
                     ON cell.entity_type = 'DATABASE_ROW'
                    AND cell.entity_id = entry.row_id::text
                    AND cell.property_definition_id = d.id
                   WHERE c.table_id = entry.table_id AND d.data_type = 'ENTITY'
                     AND lower(coalesce(c.display_name, d.display_name)) = 'owner'
                   ORDER BY c.position, c.id
                   LIMIT 1
               ) owner_cell
               CROSS JOIN LATERAL jsonb_array_elements(
                   CASE WHEN jsonb_typeof(owner_cell.refs) = 'array' THEN owner_cell.refs ELSE '[]' END
               ) owner_ref
               WHERE p.record_type = 'company' AND p.trashed_at IS NULL
                 AND p.team_id = (SELECT c.team_id FROM crm_companies c WHERE c.id = $1)
                 AND owner_ref ->> 'entity_type' = 'USER'
                 AND coalesce(owner_ref ->> 'entity_id', '') <> ''"#,
            company,
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn contact(&self, id: Uuid) -> Result<Option<CrmParentFacts>, sqlx::Error> {
        sqlx::query!(
            r#"
            SELECT ct.team_id, ct.company_id, COALESCE(NULLIF(ct.name, ''), ct.email, '') AS "name!"
            FROM crm_contacts ct
            WHERE ct.id = $1
            "#,
            id,
        )
        .fetch_optional(&self.pool)
        .await
        .map(|row| {
            row.map(|row| CrmParentFacts {
                team_id: row.team_id,
                company_id: row.company_id,
                name: row.name,
            })
        })
    }
}

impl CrmParentReader for PgCrmParentReader {
    fn read_crm_parent(
        &self,
        parent: &MessageParent,
    ) -> Pin<Box<dyn Future<Output = Result<Option<CrmParentFacts>, rootcause::Report>> + Send + '_>>
    {
        let parent = parent.clone();
        Box::pin(async move {
            let facts = match parent {
                MessageParent::CrmCompany(id) => self.company(id).await?,
                MessageParent::CrmContact(id) => self.contact(id).await?,
                MessageParent::Channel(_)
                | MessageParent::Document(_)
                | MessageParent::Initiative(_)
                | MessageParent::Call(_) => None,
            };
            Ok(facts)
        })
    }

    fn company_deal_owners(
        &self,
        company_id: Uuid,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, rootcause::Report>> + Send + '_>> {
        Box::pin(async move { Ok(self.deal_owners(company_id).await?) })
    }
}
