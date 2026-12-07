//! PostgreSQL implementation for system properties repository.

#[cfg(test)]
mod test;

use properties_types::api::PropertyValue;
use sqlx::{Pool, Postgres};
use uuid::Uuid;

use crate::map_sqlx_error;
use macro_uuid::generate_uuid_v7;
use system_properties_core::model::StatusOption;
use system_properties_core::{
    model::{EmailSourceTask, PropertyRow, SystemPropertyError, SystemPropertyKey},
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

        sqlx::query!(
            r#"
            INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
            SELECT 
                u.id,
                u.entity_id,
                u.entity_type::property_entity_type,
                u.property_definition_id,
                u.values
            FROM UNNEST(
                $1::UUID[],
                $2::TEXT[],
                $3::TEXT[],
                $4::UUID[],
                $5::JSONB[]
            ) AS u(id, entity_id, entity_type, property_definition_id, values)
            ON CONFLICT (entity_id, entity_type, property_definition_id)
            DO UPDATE SET 
                values = EXCLUDED.values,
                updated_at = NOW()
            "#,
            &ids,
            &entity_ids as &[&str],
            &entity_types,
            &property_ids,
            &values,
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

        sqlx::query!(
            r#"
            INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
            SELECT
                u.id,
                u.entity_id,
                u.entity_type::property_entity_type,
                u.property_definition_id,
                u.values
            FROM UNNEST(
                $1::UUID[],
                $2::TEXT[],
                $3::TEXT[],
                $4::UUID[],
                $5::JSONB[]
            ) AS u(id, entity_id, entity_type, property_definition_id, values)
            ON CONFLICT (entity_id, entity_type, property_definition_id)
            DO NOTHING
            "#,
            &ids,
            &entity_ids as &[&str],
            &entity_types,
            &property_ids,
            &values,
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
            SELECT property_definition_id, values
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

            sqlx::query!(
                r#"
                INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
                SELECT 
                    u.id,
                    u.entity_id,
                    'TASK'::property_entity_type,
                    u.property_definition_id,
                    u.values
                FROM UNNEST(
                    $1::UUID[],
                    $2::TEXT[],
                    $3::UUID[],
                    $4::JSONB[]
                ) AS u(id, entity_id, property_definition_id, values)
                ON CONFLICT (entity_id, entity_type, property_definition_id)
                DO UPDATE SET 
                    values = EXCLUDED.values,
                    updated_at = NOW()
                "#,
                &ids,
                &entity_ids as &[&str],
                &property_ids,
                &values,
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

    #[tracing::instrument(name = "tasks.status.update", skip_all, fields(task_id = %task_id, status = ?status), err)]
    async fn update_task_status(
        &self,
        task_id: &str,
        status: StatusOption,
    ) -> Result<(), SystemPropertyError> {
        let value = PropertyValue::SelectOption(vec![status.uuid()]);

        let value = serde_json::to_value(&value).map_err(SystemPropertyError::Serialization)?;

        sqlx::query!(
            r#"
            UPDATE entity_properties
            SET values = $2, updated_at = NOW()
            WHERE entity_id = $1
            AND property_definition_id = $3
            "#,
            task_id,
            value,
            SystemPropertyKey::Status.uuid(),
        )
        .execute(&self.pool)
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

    async fn email_source_tasks(
        &self,
        owner: &str,
        days: u16,
        limit: u16,
    ) -> Result<Vec<EmailSourceTask>, SystemPropertyError> {
        // Only the owner's 2,000 most recently updated live documents are
        // candidates (idx_document_owner_updated_live; a task made in the
        // window was updated in it too), so an owner with a month of
        // thousands of documents costs a bounded number of probes. A task's
        // Source and Project are read together from its own few properties
        // by entity id, which leaves the planner no property-definition scan
        // to choose when statistics are stale.
        let rows = sqlx::query!(
            r#"
            WITH recent AS MATERIALIZED (
                SELECT d.id, d."createdAt"
                FROM "Document" d
                WHERE d.owner = $1
                  AND d."deletedAt" IS NULL
                  AND d."updatedAt" >= now() - make_interval(days => $2)
                ORDER BY d."updatedAt" DESC, d.id DESC
                LIMIT 2000
            )
            SELECT
                recent.id AS "task_id!",
                task.thread_id AS "thread_id!",
                task.project_id
            FROM recent
            JOIN document_sub_type dst ON dst.document_id = recent.id AND dst.sub_type = 'task'
            CROSS JOIN LATERAL (
                SELECT
                    max(p.values->'value'->0->>'entity_id') FILTER (
                        WHERE p.property_definition_id = $3
                          AND p.values->'value'->0->>'entity_type' = 'THREAD'
                    ) AS thread_id,
                    max(p.values->'value'->0->>'entity_id') FILTER (
                        WHERE p.property_definition_id = $4
                          AND p.values->'value'->0->>'entity_type' = 'INITIATIVE'
                    ) AS project_id
                FROM entity_properties p
                WHERE p.entity_id = recent.id
                  AND p.entity_type = 'TASK'
            ) task
            WHERE recent."createdAt" >= now() - make_interval(days => $2)
              AND task.thread_id IS NOT NULL
            ORDER BY recent."createdAt" DESC
            LIMIT $5
            "#,
            owner,
            i32::from(days),
            SystemPropertyKey::SOURCE_UUID,
            SystemPropertyKey::PROJECT_UUID,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;
        Ok(rows
            .into_iter()
            // Writes store canonical ids; anything else names no thread or
            // project.
            .filter_map(|row| {
                Some(EmailSourceTask {
                    task_id: row.task_id,
                    thread_id: row.thread_id.parse().ok()?,
                    project_id: row.project_id.and_then(|id| id.parse().ok()),
                })
            })
            .collect())
    }
}
