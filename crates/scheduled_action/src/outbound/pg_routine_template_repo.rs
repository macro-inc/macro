use anyhow::Result;
use chrono::{DateTime, Utc};
use macro_uuid::Uuid;
use model_entity::EntityAppearance;
use model_owner::Owner;
use serde_json::Value;
use sqlx::PgPool;

use crate::domain::ports::RoutineTemplateRepo;
use crate::domain::templates::{
    DerivedRoutine, PublishedTemplate, RoutineTemplate, TemplateSnapshot, TemplateVersions,
};

#[cfg(test)]
mod test;

/// PostgreSQL store for templates shared from routines. A template is deleted
/// with its source routine; its kept versions outlive unsharing.
pub struct PgRoutineTemplateRepo {
    pool: PgPool,
}

impl PgRoutineTemplateRepo {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct TemplateRow {
    action_id: Uuid,
    owner: String,
    name: String,
    description: String,
    trigger_config: Value,
    task: Value,
    variables: Value,
    version: i64,
    active_count: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    appearance: Option<sqlx::types::Json<EntityAppearance>>,
}

impl TryFrom<TemplateRow> for RoutineTemplate {
    type Error = anyhow::Error;

    fn try_from(row: TemplateRow) -> Result<Self> {
        Ok(Self {
            id: row.action_id,
            author: Owner::from_principal_str(&row.owner)?,
            name: row.name,
            description: row.description,
            trigger: serde_json::from_value(row.trigger_config)?,
            task: row.task,
            variables: serde_json::from_value(row.variables)?,
            version: row.version,
            active_count: u32::try_from(row.active_count)?,
            created_at: row.created_at,
            updated_at: row.updated_at,
            appearance: row.appearance.map(|value| value.0).unwrap_or_default(),
        })
    }
}

impl RoutineTemplateRepo for PgRoutineTemplateRepo {
    async fn upsert_template(&self, snapshot: TemplateSnapshot) -> Result<PublishedTemplate> {
        let trigger = serde_json::to_value(&snapshot.trigger)?;
        let mut tx = self.pool.begin().await?;
        // Locks the stored row so two republishes can't both report the
        // same version change.
        let prior = sqlx::query_scalar!(
            "SELECT version FROM scheduled_action_template WHERE action_id = $1 FOR UPDATE",
            snapshot.action_id,
        )
        .fetch_optional(&mut *tx)
        .await?;
        // Unsharing keeps the kept versions, so sharing again continues
        // from the latest one instead of starting over at 1.
        let kept = match prior {
            Some(_) => None,
            None => sqlx::query_scalar!(
                "SELECT max(version) FROM scheduled_action_template_version WHERE action_id = $1",
                snapshot.action_id,
            )
            .fetch_one(&mut *tx)
            .await?,
        };
        if prior.is_some() {
            // Keeps the stored version's snapshot before it is replaced, for
            // templates shared before snapshots were kept. A version's
            // content never changes, so a kept one is left as it is.
            sqlx::query!(
                r#"
                INSERT INTO scheduled_action_template_version
                    (action_id, version, name, description, trigger_config, task, created_at)
                SELECT action_id, version, name, description, trigger_config, task, updated_at
                FROM scheduled_action_template
                WHERE action_id = $1
                ON CONFLICT (action_id, version) DO NOTHING
                "#,
                snapshot.action_id,
            )
            .execute(&mut *tx)
            .await?;
        }
        let version = sqlx::query_scalar!(
            r#"
            INSERT INTO scheduled_action_template
                (action_id, name, description, trigger_config, task, variables, appearance,
                 version)
            VALUES ($1, $2, $3, $4, $5, $6, $7, COALESCE(
                -- A template shared again: the latest kept version when its
                -- snapshot is unchanged, else the one after it.
                (SELECT h.version + CASE
                            WHEN (h.name, h.description, h.trigger_config, h.task)
                                 IS DISTINCT FROM ($2, $3, $4, $5)
                            THEN 1 ELSE 0 END
                 FROM scheduled_action_template_version h
                 WHERE h.action_id = $1
                 ORDER BY h.version DESC
                 LIMIT 1),
                1))
            ON CONFLICT (action_id) DO UPDATE
            SET name = EXCLUDED.name,
                description = EXCLUDED.description,
                trigger_config = EXCLUDED.trigger_config,
                task = EXCLUDED.task,
                variables = EXCLUDED.variables,
                appearance = EXCLUDED.appearance,
                version = scheduled_action_template.version + CASE
                    WHEN (scheduled_action_template.name, scheduled_action_template.description,
                          scheduled_action_template.trigger_config, scheduled_action_template.task)
                         IS DISTINCT FROM
                         (EXCLUDED.name, EXCLUDED.description, EXCLUDED.trigger_config, EXCLUDED.task)
                    THEN 1 ELSE 0 END,
                updated_at = now()
            RETURNING version
            "#,
            snapshot.action_id,
            snapshot.name,
            snapshot.description,
            trigger,
            snapshot.task,
            serde_json::to_value(&snapshot.variables)?,
            sqlx::types::Json(&snapshot.appearance) as _,
        )
        .fetch_one(&mut *tx)
        .await?;
        let previous = prior.or(kept);
        if previous != Some(version) {
            // A new template or a new version: keep its snapshot.
            sqlx::query!(
                r#"
                INSERT INTO scheduled_action_template_version
                    (action_id, version, name, description, trigger_config, task)
                VALUES ($1, $2, $3, $4, $5, $6)
                ON CONFLICT (action_id, version) DO NOTHING
                "#,
                snapshot.action_id,
                version,
                snapshot.name,
                snapshot.description,
                trigger,
                snapshot.task,
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        let template = self
            .get_template(&snapshot.action_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("template disappeared after it was shared"))?;
        Ok(PublishedTemplate {
            template,
            version_changed: previous.is_some_and(|previous| version > previous),
        })
    }

    async fn delete_template(&self, id: &Uuid) -> Result<()> {
        sqlx::query!(
            "DELETE FROM scheduled_action_template WHERE action_id = $1",
            *id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn get_template(&self, id: &Uuid) -> Result<Option<RoutineTemplate>> {
        sqlx::query_as!(
            TemplateRow,
            r#"
            SELECT t.action_id, a.owner, t.name, t.description, t.trigger_config, t.task,
                   t.variables, t.version, t.created_at, t.updated_at,
                   t.appearance AS "appearance: _",
                   (SELECT count(*) FROM scheduled_action s WHERE s.template_id = t.action_id)
                       AS "active_count!"
            FROM scheduled_action_template t
            JOIN scheduled_action a ON a.id = t.action_id
            WHERE t.action_id = $1
            "#,
            *id,
        )
        .fetch_optional(&self.pool)
        .await?
        .map(RoutineTemplate::try_from)
        .transpose()
    }

    async fn get_template_version(
        &self,
        id: &Uuid,
        version: i64,
    ) -> Result<Option<RoutineTemplate>> {
        sqlx::query_as!(
            TemplateRow,
            r#"
            SELECT t.action_id, a.owner, v.name, v.description, v.trigger_config, v.task,
                   t.variables, v.version, t.created_at, v.created_at AS updated_at,
                   t.appearance AS "appearance: _",
                   (SELECT count(*) FROM scheduled_action s WHERE s.template_id = t.action_id)
                       AS "active_count!"
            FROM scheduled_action_template_version v
            JOIN scheduled_action_template t ON t.action_id = v.action_id
            JOIN scheduled_action a ON a.id = t.action_id
            WHERE v.action_id = $1 AND v.version = $2
            "#,
            *id,
            version,
        )
        .fetch_optional(&self.pool)
        .await?
        .map(RoutineTemplate::try_from)
        .transpose()
    }

    async fn derived_routines(
        &self,
        template_id: &Uuid,
        limit: usize,
    ) -> Result<Vec<DerivedRoutine>> {
        sqlx::query!(
            r#"
            SELECT id, owner, name
            FROM scheduled_action
            WHERE template_id = $1
            ORDER BY created_at, id
            LIMIT $2
            "#,
            *template_id,
            i64::try_from(limit)?,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(DerivedRoutine {
                id: row.id,
                name: row.name,
                owner: Owner::from_principal_str(&row.owner)?,
            })
        })
        .collect()
    }

    async fn template_versions(&self, routine_id: &Uuid) -> Result<TemplateVersions> {
        Ok(sqlx::query_as!(
            TemplateVersions,
            r#"
            SELECT template_version AS accepted, template_ignored_version AS ignored
            FROM scheduled_action
            WHERE id = $1
            "#,
            *routine_id,
        )
        .fetch_optional(&self.pool)
        .await?
        .unwrap_or_default())
    }

    async fn accept_version(&self, routine_id: &Uuid, version: i64) -> Result<()> {
        sqlx::query!(
            r#"
            UPDATE scheduled_action
            SET template_version = GREATEST(template_version, $2)
            WHERE id = $1
            "#,
            *routine_id,
            version,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn ignore_version(&self, routine_id: &Uuid, version: i64) -> Result<()> {
        sqlx::query!(
            r#"
            UPDATE scheduled_action
            SET template_ignored_version = GREATEST(template_ignored_version, $2)
            WHERE id = $1
            "#,
            *routine_id,
            version,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
