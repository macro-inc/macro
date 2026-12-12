//! PostgreSQL implementation for system properties repository.

#[cfg(test)]
mod test;

use sqlx::{Pool, Postgres};
use uuid::Uuid;

use crate::map_sqlx_error;
use macro_uuid::generate_uuid_v7;
use properties_outbound::status_facts;
use system_properties_core::{
    model::{PropertyRow, SystemPropertyError, SystemPropertyKey},
    port::SystemPropertiesRepository,
};

/// PostgreSQL implementation of SystemPropertiesRepository.
#[derive(Clone)]
pub struct PgSystemPropertiesRepository {
    pool: Pool<Postgres>,
}

impl PgSystemPropertiesRepository {
    /// Create a new PgSystemPropertiesRepository.
    pub fn new(pool: Pool<Postgres>) -> Self {
        Self { pool }
    }
}

impl SystemPropertiesRepository for PgSystemPropertiesRepository {
    async fn bulk_upsert_properties(
        &self,
        rows: Vec<PropertyRow>,
    ) -> Result<(), SystemPropertyError> {
        if rows.is_empty() {
            return Ok(());
        }

        let ids: Vec<Uuid> = rows.iter().map(|_| generate_uuid_v7()).collect();
        let entity_ids: Vec<&str> = rows.iter().map(|r| r.entity_id()).collect();
        let entity_types: Vec<String> = rows
            .iter()
            .map(|r| {
                serde_json::to_value(r.entity_type())
                    .expect("EntityType serializes to JSON")
                    .as_str()
                    .expect("EntityType serializes to string")
                    .to_string()
            })
            .collect();
        let property_ids: Vec<Uuid> = rows.iter().map(|r| r.property_definition_id()).collect();
        let values: Vec<serde_json::Value> = rows.iter().map(|r| r.values().clone()).collect();
        let (groups, sources) = stored_status_facts(&self.pool, &property_ids, &values).await?;

        sqlx::query!(
            r#"
            INSERT INTO entity_properties (
                id, entity_id, entity_type, property_definition_id, values,
                status_option_group, status_source_option_id
            )
            SELECT 
                u.id,
                u.entity_id,
                u.entity_type::property_entity_type,
                u.property_definition_id,
                u.values,
                u.option_group,
                u.source_option_id
            FROM UNNEST(
                $1::UUID[],
                $2::TEXT[],
                $3::TEXT[],
                $4::UUID[],
                $5::JSONB[],
                $6::TEXT[],
                $7::UUID[]
            ) AS u(id, entity_id, entity_type, property_definition_id, values, option_group, source_option_id)
            ON CONFLICT (entity_id, entity_type, property_definition_id)
            DO UPDATE SET 
                values = EXCLUDED.values,
                status_option_group = EXCLUDED.status_option_group,
                status_source_option_id = EXCLUDED.status_source_option_id,
                updated_at = NOW()
            "#,
            &ids,
            &entity_ids as &[&str],
            &entity_types,
            &property_ids,
            &values,
            &groups as &[Option<String>],
            &sources as &[Option<Uuid>],
        )
        .execute(&self.pool)
        .await.map_err(map_sqlx_error)?;

        Ok(())
    }

    async fn bulk_insert_properties_if_absent(
        &self,
        rows: Vec<PropertyRow>,
    ) -> Result<(), SystemPropertyError> {
        if rows.is_empty() {
            return Ok(());
        }

        let ids: Vec<Uuid> = rows.iter().map(|_| generate_uuid_v7()).collect();
        let entity_ids: Vec<&str> = rows.iter().map(|r| r.entity_id()).collect();
        let entity_types: Vec<String> = rows
            .iter()
            .map(|r| {
                serde_json::to_value(r.entity_type())
                    .expect("EntityType serializes to JSON")
                    .as_str()
                    .expect("EntityType serializes to string")
                    .to_string()
            })
            .collect();
        let property_ids: Vec<Uuid> = rows.iter().map(|r| r.property_definition_id()).collect();
        let values: Vec<serde_json::Value> = rows.iter().map(|r| r.values().clone()).collect();
        let (groups, sources) = stored_status_facts(&self.pool, &property_ids, &values).await?;

        sqlx::query!(
            r#"
            INSERT INTO entity_properties (
                id, entity_id, entity_type, property_definition_id, values,
                status_option_group, status_source_option_id
            )
            SELECT
                u.id,
                u.entity_id,
                u.entity_type::property_entity_type,
                u.property_definition_id,
                u.values,
                u.option_group,
                u.source_option_id
            FROM UNNEST(
                $1::UUID[],
                $2::TEXT[],
                $3::TEXT[],
                $4::UUID[],
                $5::JSONB[],
                $6::TEXT[],
                $7::UUID[]
            ) AS u(id, entity_id, entity_type, property_definition_id, values, option_group, source_option_id)
            ON CONFLICT (entity_id, entity_type, property_definition_id)
            DO NOTHING
            "#,
            &ids,
            &entity_ids as &[&str],
            &entity_types,
            &property_ids,
            &values,
            &groups as &[Option<String>],
            &sources as &[Option<Uuid>],
        )
        .execute(&self.pool)
        .await.map_err(map_sqlx_error)?;

        Ok(())
    }

    async fn copy_task_properties(
        &self,
        from_task_id: &str,
        to_task_id: &str,
    ) -> Result<(), SystemPropertyError> {
        let system_task_property_ids: Vec<Uuid> = vec![
            SystemPropertyKey::Assignees.uuid(),
            SystemPropertyKey::Status.uuid(),
            SystemPropertyKey::Priority.uuid(),
            SystemPropertyKey::DueDate.uuid(),
            SystemPropertyKey::ParentTask.uuid(),
            SystemPropertyKey::Subtasks.uuid(),
            SystemPropertyKey::DependsOn.uuid(),
            SystemPropertyKey::Blocking.uuid(),
            SystemPropertyKey::Effort.uuid(),
            SystemPropertyKey::StoryPoints.uuid(),
            SystemPropertyKey::RelevantDocuments.uuid(),
        ];

        // Step 1: Fetch source properties. Do not copy relationships that
        // need authorization and updates to the other task, the source's project
        // (which needs project edit access), or derived Time logged (the copy has
        // no time entries).
        let source_properties = sqlx::query!(
            r#"
            SELECT property_definition_id, values, status_option_group, status_source_option_id
            FROM entity_properties
            WHERE entity_id = $1
              AND entity_type = 'TASK'
              AND property_definition_id NOT IN ($2, $3)
            "#,
            from_task_id,
            SystemPropertyKey::PROJECT_UUID,
            SystemPropertyKey::TIME_LOGGED_UUID
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?
        .into_iter()
        .filter(|property| {
            property.property_definition_id != SystemPropertyKey::DEPENDS_ON_UUID
                && property.property_definition_id != SystemPropertyKey::BLOCKING_UUID
        })
        .collect::<Vec<_>>();

        // Step 2: Copy all properties to destination task (with v7 UUIDs)
        if !source_properties.is_empty() {
            let ids: Vec<Uuid> = source_properties
                .iter()
                .map(|_| generate_uuid_v7())
                .collect();
            let entity_ids: Vec<&str> = source_properties.iter().map(|_| to_task_id).collect();
            let property_ids: Vec<Uuid> = source_properties
                .iter()
                .map(|r| r.property_definition_id)
                .collect();
            let values: Vec<serde_json::Value> = source_properties
                .iter()
                .map(|r| r.values.clone().unwrap_or(serde_json::Value::Null))
                .collect();
            // The copy selects the same Status option, so it has the same facts.
            let groups: Vec<Option<String>> = source_properties
                .iter()
                .map(|r| r.status_option_group.clone())
                .collect();
            let sources: Vec<Option<Uuid>> = source_properties
                .iter()
                .map(|r| r.status_source_option_id)
                .collect();

            sqlx::query!(
                r#"
                INSERT INTO entity_properties (
                    id, entity_id, entity_type, property_definition_id, values,
                    status_option_group, status_source_option_id
                )
                SELECT 
                    u.id,
                    u.entity_id,
                    'TASK'::property_entity_type,
                    u.property_definition_id,
                    u.values,
                    u.option_group,
                    u.source_option_id
                FROM UNNEST(
                    $1::UUID[],
                    $2::TEXT[],
                    $3::UUID[],
                    $4::JSONB[],
                    $5::TEXT[],
                    $6::UUID[]
                ) AS u(id, entity_id, property_definition_id, values, option_group, source_option_id)
                ON CONFLICT (entity_id, entity_type, property_definition_id)
                DO UPDATE SET 
                    values = EXCLUDED.values,
                    status_option_group = EXCLUDED.status_option_group,
                    status_source_option_id = EXCLUDED.status_source_option_id,
                    updated_at = NOW()
                "#,
                &ids,
                &entity_ids as &[&str],
                &property_ids,
                &values,
                &groups as &[Option<String>],
                &sources as &[Option<Uuid>],
            )
            .execute(&self.pool)
            .await.map_err(map_sqlx_error)?;
        }

        // Step 3: Ensure all system task properties exist (insert with null if missing)
        let ids: Vec<Uuid> = system_task_property_ids
            .iter()
            .map(|_| generate_uuid_v7())
            .collect();
        let entity_ids: Vec<&str> = system_task_property_ids
            .iter()
            .map(|_| to_task_id)
            .collect();

        sqlx::query!(
            r#"
            INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
            SELECT 
                u.id,
                u.entity_id,
                'TASK'::property_entity_type,
                u.property_definition_id,
                NULL
            FROM UNNEST(
                $1::UUID[],
                $2::TEXT[],
                $3::UUID[]
            ) AS u(id, entity_id, property_definition_id)
            ON CONFLICT (entity_id, entity_type, property_definition_id)
            DO NOTHING
            "#,
            &ids,
            &entity_ids as &[&str],
            &system_task_property_ids,
        )
        .execute(&self.pool)
        .await.map_err(map_sqlx_error)?;

        Ok(())
    }

    #[tracing::instrument(name = "tasks.status.update", skip_all, fields(task_id = %task_id), err)]
    async fn update_task_status(
        &self,
        task_id: &str,
        status: &str,
    ) -> Result<(), SystemPropertyError> {
        // The option of the task's catalog with that name (deprecated legacy
        // write, see `legacy_status_write`).
        let mut conn = self.pool.acquire().await.map_err(map_sqlx_error)?;
        let option = status_facts::task_catalog_status_option_by_name(&mut conn, task_id, status)
            .await
            .map_err(map_sqlx_error)?
            .ok_or_else(|| SystemPropertyError::Validation(format!("unknown status: {status}")))?;
        let facts = status_facts::StatusFacts::of(&option);
        sqlx::query!(
            r#"
            UPDATE entity_properties
            SET values = jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($2::text)),
                status_option_group = $4,
                status_source_option_id = $5,
                updated_at = NOW()
            WHERE entity_id = $1
            AND property_definition_id = $3
            "#,
            task_id,
            option.id.to_string(),
            SystemPropertyKey::Status.uuid(),
            facts.group,
            facts.source_option_id,
        )
        .execute(&mut *conn)
        .await
        .map_err(map_sqlx_error)?;

        Ok(())
    }

    async fn project_task_ids(
        &self,
        project_id: Uuid,
        limit: Option<u32>,
    ) -> Result<Vec<String>, SystemPropertyError> {
        // The Project id is a literal so a generic plan can prove the partial
        // predicate of idx_ep_project_value_gin. A bound parameter cannot.
        // Containment on values->'value' matches whole-value containment of
        // {"value": [ref]}: null, non-object, and non-array rows are excluded
        // either way. The literal must stay equal to SystemPropertyKey::PROJECT_UUID.
        let query = sqlx::query_scalar!(
            r#"
            SELECT entity_id
            FROM entity_properties
            WHERE property_definition_id = '00000001-0000-0000-0000-000000000014'
              AND entity_type = 'TASK'
              AND values -> 'value' @> jsonb_build_array(jsonb_build_object(
                  'entity_id', $1::text, 'entity_type', 'INITIATIVE'
              ))
            ORDER BY entity_id
            LIMIT $2
            "#,
            project_id.to_string(),
            limit.map(i64::from),
        );
        if limit.is_none() {
            return query.fetch_all(&self.pool).await.map_err(map_sqlx_error);
        }
        // A bounded read serves reports, which answer within their own
        // statement timeout; this read keeps to the same bound.
        let mut transaction = self.pool.begin().await.map_err(map_sqlx_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *transaction)
            .await
            .map_err(map_sqlx_error)?;
        let rows = query
            .fetch_all(&mut *transaction)
            .await
            .map_err(map_sqlx_error)?;
        transaction.commit().await.map_err(map_sqlx_error)?;
        Ok(rows)
    }

    async fn task_projects(
        &self,
        task_ids: &[String],
    ) -> Result<Vec<(String, String)>, SystemPropertyError> {
        let rows = sqlx::query!(
            r#"
            SELECT entity_id, values->'value'->0->>'entity_id' AS "project_id!"
            FROM entity_properties
            WHERE property_definition_id = $1
              AND entity_type = 'TASK'
              AND entity_id = ANY($2)
              AND values->'value'->0->>'entity_type' = 'INITIATIVE'
            "#,
            SystemPropertyKey::PROJECT_UUID,
            task_ids,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(rows
            .into_iter()
            .map(|row| (row.entity_id, row.project_id))
            .collect())
    }
}

/// The stored Status facts of each row's value, as the two column arrays an
/// insert binds: empty for every definition but Status.
async fn stored_status_facts(
    pool: &sqlx::PgPool,
    property_ids: &[Uuid],
    values: &[serde_json::Value],
) -> Result<(Vec<Option<String>>, Vec<Option<Uuid>>), SystemPropertyError> {
    let mut facts = vec![status_facts::StatusFacts::default(); values.len()];
    let status_rows: Vec<usize> = property_ids
        .iter()
        .enumerate()
        .filter(|(_, id)| **id == SystemPropertyKey::Status.uuid())
        .map(|(index, _)| index)
        .collect();
    if !status_rows.is_empty() {
        let found = status_facts::status_facts(
            pool,
            SystemPropertyKey::Status.uuid(),
            status_rows.iter().map(|index| Some(&values[*index])),
        )
        .await
        .map_err(map_sqlx_error)?;
        for (index, fact) in status_rows.into_iter().zip(found) {
            facts[index] = fact;
        }
    }
    Ok(status_facts::columns(&facts))
}
