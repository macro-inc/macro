//! Primary PostgreSQL persistence for project templates.
#![deny(missing_docs)]

pub mod application;
use project_templates_core::{ProjectTemplate, ProjectTemplateConfiguration, Repository};
use sqlx::{PgPool, types::Json};
use uuid::Uuid;

/// Primary-backed template storage; the domain service owns authorization.
pub struct PgProjectTemplates(
    /// Primary database pool.
    pub PgPool,
);

/// PostgreSQL storage and typed-configuration encoding failures.
#[derive(Debug, thiserror::Error)]
pub enum PostgresError {
    /// A database read or write failed.
    #[error("project template database operation failed")]
    Database(#[from] sqlx::Error),
    /// Typed configuration could not be encoded as JSON.
    #[error("project template configuration encoding failed")]
    Serialization(#[from] serde_json::Error),
}

impl PgProjectTemplates {
    async fn transaction(
        &self,
    ) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, PostgresError> {
        let mut transaction = self.0.begin().await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(transaction.as_mut())
            .await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(transaction.as_mut())
            .await?;
        Ok(transaction)
    }
}
impl Repository for PgProjectTemplates {
    type Err = PostgresError;

    async fn list(
        &self,
        user: &str,
        team: Option<Uuid>,
        after: Option<Uuid>,
    ) -> Result<Vec<ProjectTemplate>, Self::Err> {
        let mut transaction = self.transaction().await?;
        let rows = sqlx::query!(
            r#"WITH cursor AS MATERIALIZED (
                SELECT created_at, id FROM project_template
                WHERE id = $3 AND (user_id = $1 OR team_id = $2)
            ), page AS (
                (SELECT id, user_id, team_id, creator_id, name, configuration, revision, created_at, updated_at
                 FROM project_template
                 WHERE user_id = $1
                 AND (created_at, id) > (
                     COALESCE((SELECT created_at FROM cursor), CASE WHEN $3::uuid IS NULL THEN '-infinity'::timestamptz ELSE 'infinity'::timestamptz END),
                     COALESCE($3, '00000000-0000-0000-0000-000000000000'::uuid))
                 ORDER BY created_at, id LIMIT 100)
                UNION ALL
                (SELECT id, user_id, team_id, creator_id, name, configuration, revision, created_at, updated_at
                 FROM project_template
                 WHERE team_id = $2
                 AND (created_at, id) > (
                     COALESCE((SELECT created_at FROM cursor), CASE WHEN $3::uuid IS NULL THEN '-infinity'::timestamptz ELSE 'infinity'::timestamptz END),
                     COALESCE($3, '00000000-0000-0000-0000-000000000000'::uuid))
                 ORDER BY created_at, id LIMIT 100)
            )
            SELECT id AS "id!", user_id, team_id, creator_id, name AS "name!",
                configuration AS "configuration!: Json<ProjectTemplateConfiguration>",
                revision AS "revision!", created_at AS "created_at!", updated_at AS "updated_at!"
            FROM page ORDER BY created_at, id LIMIT 100"#,
            user, team, after
        ).fetch_all(transaction.as_mut()).await?;
        transaction.commit().await?;
        Ok(rows
            .into_iter()
            .map(|row| ProjectTemplate {
                id: row.id,
                user_id: row.user_id,
                team_id: row.team_id,
                creator_id: row.creator_id,
                name: row.name,
                configuration: row.configuration.0,
                revision: row.revision,
                created_at: row.created_at,
                updated_at: row.updated_at,
                can_manage: false,
            })
            .collect())
    }

    async fn get(&self, id: Uuid) -> Result<Option<ProjectTemplate>, Self::Err> {
        let row = sqlx::query!(
            r#"SELECT id, user_id, team_id, creator_id, name,
               configuration AS "configuration!: Json<ProjectTemplateConfiguration>", revision,
               created_at, updated_at FROM project_template WHERE id = $1"#,
            id
        )
        .fetch_optional(&self.0)
        .await?;
        Ok(row.map(|row| ProjectTemplate {
            id: row.id,
            user_id: row.user_id,
            team_id: row.team_id,
            creator_id: row.creator_id,
            name: row.name,
            configuration: row.configuration.0,
            revision: row.revision,
            created_at: row.created_at,
            updated_at: row.updated_at,
            can_manage: false,
        }))
    }

    async fn create(&self, t: &ProjectTemplate) -> Result<bool, Self::Err> {
        let configuration = serde_json::to_value(&t.configuration)?;
        let mut transaction = self.transaction().await?;
        let changed = sqlx::query!(
            "INSERT INTO project_template (id, user_id, team_id, creator_id, name, configuration)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO NOTHING",
            t.id,
            t.user_id,
            t.team_id,
            t.creator_id,
            t.name,
            configuration
        )
        .execute(transaction.as_mut())
        .await?
        .rows_affected()
            == 1;
        transaction.commit().await?;
        Ok(changed)
    }

    async fn update(&self, t: &ProjectTemplate, expected: i64) -> Result<bool, Self::Err> {
        let configuration = serde_json::to_value(&t.configuration)?;
        let mut transaction = self.transaction().await?;
        let changed = sqlx::query!(
            "UPDATE project_template SET name = $3, configuration = $4, revision = revision + 1, updated_at = now()
             WHERE id = $1 AND revision = $2",
            t.id, expected, t.name, configuration
        ).execute(transaction.as_mut()).await?.rows_affected() == 1;
        transaction.commit().await?;
        Ok(changed)
    }

    async fn delete(&self, t: &ProjectTemplate, expected: i64) -> Result<bool, Self::Err> {
        let mut transaction = self.transaction().await?;
        let changed = sqlx::query!(
            "DELETE FROM project_template WHERE id = $1 AND revision = $2",
            t.id,
            expected
        )
        .execute(transaction.as_mut())
        .await?
        .rows_affected()
            == 1;
        transaction.commit().await?;
        Ok(changed)
    }
}
