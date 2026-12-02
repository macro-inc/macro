//! PostgreSQL ledger for immutable project application plans and monotonic progress.

use crate::application::{Repository, Snapshot};
use sqlx::{PgPool, types::Json};
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Primary-backed application ledger.
#[derive(Clone)]
pub struct PgProjectApplications {
    pool: PgPool,
    guards: PgPool,
}

/// Application ledger storage failures.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Database access failed.
    #[error("project application database operation failed")]
    Database(#[from] sqlx::Error),
    /// The proposed plan could not be serialized.
    #[error("project application plan serialization failed")]
    Serialization(#[from] serde_json::Error),
    /// The requested progress batch exceeds the maximum starter count.
    #[error("too many completed task IDs")]
    TooManyTasks,
    /// A concurrent admission disappeared before it could be read.
    #[error("project application admission was not found")]
    MissingAdmission,
}

impl PgProjectApplications {
    /// Keep long-lived guards off the pool needed to persist application progress.
    pub fn new(pool: PgPool) -> Self {
        let guards = sqlx::postgres::PgPoolOptions::new()
            .max_connections(pool.options().get_max_connections().min(8))
            .acquire_timeout(std::time::Duration::from_secs(5))
            .idle_timeout(std::time::Duration::from_secs(60))
            .connect_lazy_with(pool.connect_options().as_ref().clone());
        Self { pool, guards }
    }

    async fn transaction(&self) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, Error> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(transaction.as_mut())
            .await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(transaction.as_mut())
            .await?;
        Ok(transaction)
    }
}
impl Repository for PgProjectApplications {
    type Err = Error;
    type Lease = sqlx::Transaction<'static, sqlx::Postgres>;

    #[tracing::instrument(skip_all, fields(%creation_id), err)]
    async fn acquire(&self, creation_id: Uuid) -> Result<Self::Lease, Self::Err> {
        let mut transaction = self.guards.begin().await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(transaction.as_mut())
            .await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(transaction.as_mut())
            .await?;
        // The lease must outlive every in-flight side effect, even during slow external calls.
        sqlx::query!("SET LOCAL idle_in_transaction_session_timeout = '0'")
            .execute(transaction.as_mut())
            .await?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))::text AS locked",
            creation_id.to_string()
        )
        .fetch_one(transaction.as_mut())
        .await?;
        Ok(transaction)
    }

    async fn find(&self, creation_id: Uuid) -> Result<Option<Snapshot>, Self::Err> {
        let mut transaction = self.transaction().await?;
        let row = sqlx::query!(
            r#"SELECT snapshot AS "snapshot!: Json<Snapshot>", project_created, completed_tasks
               FROM project_template_application WHERE creation_id = $1"#,
            creation_id
        )
        .fetch_optional(transaction.as_mut())
        .await?;
        transaction.commit().await?;
        Ok(row.map(|row| {
            let mut snapshot = row.snapshot.0;
            snapshot.project_created = row.project_created;
            snapshot.completed_tasks = row.completed_tasks;
            snapshot
        }))
    }

    async fn admit(&self, proposed: Snapshot) -> Result<Snapshot, Self::Err> {
        if proposed.tasks.len() > 100 {
            return Err(Error::TooManyTasks);
        }
        let creation_id = proposed.request.creation_id;
        let snapshot = serde_json::to_value(&proposed)?;
        let mut transaction = self.transaction().await?;
        sqlx::query!(
            "INSERT INTO project_template_application (creation_id, user_id, snapshot)
             VALUES ($1, $2, $3) ON CONFLICT (creation_id) DO NOTHING",
            creation_id,
            proposed.user,
            snapshot
        )
        .execute(transaction.as_mut())
        .await?;
        transaction.commit().await?;
        // READ COMMITTED sees the winning committed row after ON CONFLICT waits.
        self.find(creation_id).await?.ok_or(Error::MissingAdmission)
    }

    async fn record_project(&self, creation_id: Uuid) -> Result<(), Self::Err> {
        let mut transaction = self.transaction().await?;
        sqlx::query!(
            "UPDATE project_template_application SET project_created = true WHERE creation_id = $1",
            creation_id
        )
        .execute(transaction.as_mut())
        .await?;
        transaction.commit().await?;
        Ok(())
    }

    async fn record_tasks(&self, creation_id: Uuid, completed: &[Uuid]) -> Result<(), Self::Err> {
        if completed.len() > 100 {
            return Err(Error::TooManyTasks);
        }
        let mut transaction = self.transaction().await?;
        sqlx::query!(
            "UPDATE project_template_application AS application
             SET completed_tasks = ARRAY(
                 SELECT DISTINCT incoming.id
                 FROM unnest(application.completed_tasks || $2::uuid[]) AS incoming(id)
                 WHERE EXISTS (
                     SELECT 1 FROM jsonb_array_elements(application.snapshot->'tasks') AS task
                     WHERE (task->>'id')::uuid = incoming.id
                 )
                 ORDER BY incoming.id
             )
             WHERE application.creation_id = $1",
            creation_id,
            completed
        )
        .execute(transaction.as_mut())
        .await?;
        transaction.commit().await?;
        Ok(())
    }
}
