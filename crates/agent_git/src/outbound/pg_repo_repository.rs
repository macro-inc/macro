//! `agent_repos` rows in MacroDB.

use std::str::FromStr;

use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::jobs::IndexedJob;
use crate::domain::migrations::{IndexedMigration, MigrationNumber, MigrationStatus};
use crate::domain::models::{AgentRepo, RepoTokenHash, StoredCloneToken};
use crate::domain::ports::{MigrationRecords, RepoRepository};

/// Errors from [`PgRepoRepository`].
#[derive(Debug, thiserror::Error)]
pub enum PgRepoRepositoryError {
    /// The query failed.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    /// A stored user id did not parse.
    #[error("stored agent user id is malformed: {0}")]
    MalformedUserId(String),
    /// A stored token digest is malformed; never expose its value in errors.
    #[error(transparent)]
    MalformedTokenHash(#[from] agent_credentials::InvalidAgentCredential),
    /// A stored migration row is malformed.
    #[error("stored brain migration row is malformed: {0}")]
    MalformedMigration(String),
    /// A size did not fit the column.
    #[error("size {0} does not fit in BIGINT")]
    SizeOutOfRange(u64),
}

/// [`RepoRepository`] over MacroDB.
#[derive(Clone)]
pub struct PgRepoRepository {
    pool: PgPool,
}

impl PgRepoRepository {
    /// Wrap the pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// A repo's lock: a Postgres session advisory lock on a pool connection, so
/// it counts against the pool's limit while held. Dropping it closes that
/// connection rather than returning it (a session lock would outlive the
/// guard otherwise), which releases the lock, also when the process dies.
pub struct PgRepoLock {
    _session: sqlx::pool::PoolConnection<sqlx::Postgres>,
}

impl RepoRepository for PgRepoRepository {
    type Err = PgRepoRepositoryError;
    type Lock = PgRepoLock;

    #[tracing::instrument(name = "agent_git.lock_repo", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref())), err)]
    async fn lock_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<PgRepoLock, PgRepoRepositoryError> {
        let mut session = self.pool.acquire().await?;
        session.close_on_drop();
        sqlx::query!(
            r#"SELECT true AS "locked!" FROM pg_advisory_lock(hashtextextended('agent_git:' || $1, 0))"#,
            agent_user_id.as_ref(),
        )
        .fetch_one(&mut *session)
        .await?;
        Ok(PgRepoLock { _session: session })
    }

    #[tracing::instrument(name = "agent_git.try_lock_repo", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), locked = tracing::field::Empty), err)]
    async fn try_lock_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<PgRepoLock>, PgRepoRepositoryError> {
        let mut session = self.pool.acquire().await?;
        let locked = sqlx::query_scalar!(
            r#"SELECT pg_try_advisory_lock(hashtextextended('agent_git:' || $1, 0)) AS "locked!""#,
            agent_user_id.as_ref(),
        )
        .fetch_one(&mut *session)
        .await?;
        tracing::Span::current().record("locked", locked);
        if !locked {
            // Holds nothing, so it can go back to the pool.
            return Ok(None);
        }
        session.close_on_drop();
        Ok(Some(PgRepoLock { _session: session }))
    }

    #[tracing::instrument(skip_all, err)]
    async fn find_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<AgentRepo>, PgRepoRepositoryError> {
        let row = sqlx::query!(
            r#"
            SELECT agent_user_id, team_id, token_hash, size_bytes, created_at, last_push_at
            FROM agent_repos
            WHERE agent_user_id = $1
            "#,
            agent_user_id.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        let stored_user_id = MacroUserIdStr::try_from(row.agent_user_id.clone())
            .map_err(|_| PgRepoRepositoryError::MalformedUserId(row.agent_user_id))?;

        Ok(Some(AgentRepo {
            agent_user_id: stored_user_id,
            team_id: row.team_id,
            token_hash: RepoTokenHash::from_stored(row.token_hash)?,
            size_bytes: row.size_bytes.and_then(|size| u64::try_from(size).ok()),
            created_at: row.created_at,
            last_push_at: row.last_push_at,
        }))
    }

    #[tracing::instrument(skip_all, err)]
    async fn upsert_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        token_hash: &RepoTokenHash,
    ) -> Result<bool, PgRepoRepositoryError> {
        let stored = sqlx::query_scalar!(
            r#"
            INSERT INTO agent_repos (agent_user_id, team_id, token_hash)
            VALUES ($1, $2, $3)
            ON CONFLICT (agent_user_id) DO UPDATE
                SET token_hash = EXCLUDED.token_hash
                WHERE agent_repos.team_id = EXCLUDED.team_id
            RETURNING agent_user_id
            "#,
            agent_user_id.as_ref(),
            team_id,
            token_hash.as_str(),
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(stored.is_some())
    }

    #[tracing::instrument(skip_all, err)]
    async fn insert_repo_if_missing(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        token_hash: &RepoTokenHash,
    ) -> Result<(), PgRepoRepositoryError> {
        sqlx::query!(
            r#"INSERT INTO agent_repos (agent_user_id, team_id, token_hash)
               VALUES ($1, $2, $3) ON CONFLICT (agent_user_id) DO NOTHING"#,
            agent_user_id.as_ref(),
            team_id,
            token_hash.as_str(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn record_push(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        size_bytes: u64,
    ) -> Result<(), PgRepoRepositoryError> {
        let size = i64::try_from(size_bytes)
            .map_err(|_| PgRepoRepositoryError::SizeOutOfRange(size_bytes))?;

        sqlx::query!(
            r#"
            UPDATE agent_repos
            SET size_bytes = $2, last_push_at = now()
            WHERE agent_user_id = $1
            "#,
            agent_user_id.as_ref(),
            size,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    #[tracing::instrument(name = "agent_git.clone_token.insert", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), minted_by = %agent_credentials::telemetry_id(minted_by.as_ref()), %expires_at), err)]
    async fn insert_clone_token(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        token_hash: &RepoTokenHash,
        minted_by: &MacroUserIdStr<'_>,
        expires_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), PgRepoRepositoryError> {
        sqlx::query!(
            r#"
            INSERT INTO agent_repo_clone_tokens (token_hash, agent_user_id, minted_by, expires_at)
            VALUES ($1, $2, $3, $4)
            "#,
            token_hash.as_str(),
            agent_user_id.as_ref(),
            minted_by.as_ref(),
            expires_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(name = "agent_git.clone_token.find", skip_all, fields(found = tracing::field::Empty), err)]
    async fn find_clone_token(
        &self,
        token_hash: &RepoTokenHash,
    ) -> Result<Option<StoredCloneToken>, PgRepoRepositoryError> {
        let row = sqlx::query!(
            r#"
            SELECT agent_user_id, minted_by, expires_at, spent_at
            FROM agent_repo_clone_tokens
            WHERE token_hash = $1
            "#,
            token_hash.as_str(),
        )
        .fetch_optional(&self.pool)
        .await?;
        tracing::Span::current().record("found", row.is_some());
        let Some(row) = row else {
            return Ok(None);
        };
        let agent_user_id = MacroUserIdStr::try_from(row.agent_user_id.clone())
            .map_err(|_| PgRepoRepositoryError::MalformedUserId(row.agent_user_id))?;
        let minted_by = MacroUserIdStr::try_from(row.minted_by.clone())
            .map_err(|_| PgRepoRepositoryError::MalformedUserId(row.minted_by))?;
        Ok(Some(StoredCloneToken {
            agent_user_id,
            minted_by,
            expires_at: row.expires_at,
            spent_at: row.spent_at,
        }))
    }

    #[tracing::instrument(name = "agent_git.clone_token.spend", skip_all, fields(repo_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), spent = tracing::field::Empty), err)]
    async fn spend_clone_token(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        token_hash: &RepoTokenHash,
    ) -> Result<bool, PgRepoRepositoryError> {
        let spent = sqlx::query!(
            r#"
            UPDATE agent_repo_clone_tokens
            SET spent_at = now()
            WHERE token_hash = $1
              AND agent_user_id = $2
              AND spent_at IS NULL
              AND expires_at > now()
            "#,
            token_hash.as_str(),
            agent_user_id.as_ref(),
        )
        .execute(&self.pool)
        .await?
        .rows_affected()
            == 1;
        tracing::Span::current().record("spent", spent);
        Ok(spent)
    }

    #[tracing::instrument(skip_all, err)]
    async fn indexed_jobs(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<(String, String)>, PgRepoRepositoryError> {
        let rows = sqlx::query!(
            "SELECT job_id, blob_sha FROM agent_job_index WHERE agent_user_id = $1",
            agent_user_id.as_ref(),
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.job_id, row.blob_sha))
            .collect())
    }

    #[tracing::instrument(skip_all, fields(jobs = jobs.len(), removed = removed.len()), err)]
    async fn replace_indexed_jobs(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        jobs: &[IndexedJob],
        removed: &[String],
    ) -> Result<(), PgRepoRepositoryError> {
        let mut transaction = self.pool.begin().await?;
        if !removed.is_empty() {
            sqlx::query!(
                "DELETE FROM agent_job_index WHERE agent_user_id = $1 AND job_id = ANY($2)",
                agent_user_id.as_ref(),
                removed,
            )
            .execute(&mut *transaction)
            .await?;
        }
        for job in jobs {
            let last = job.last_report.as_ref();
            sqlx::query!(
                r#"
                INSERT INTO agent_job_index (
                    agent_user_id, job_id, blob_sha, commit_sha, label, status,
                    blocker_text, last_report_kind, last_report_text, last_report_at,
                    macro_task_id, cost_usd, queued_at, updated_at
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
                ON CONFLICT (agent_user_id, job_id) DO UPDATE SET
                    blob_sha = EXCLUDED.blob_sha,
                    commit_sha = EXCLUDED.commit_sha,
                    label = EXCLUDED.label,
                    status = EXCLUDED.status,
                    blocker_text = EXCLUDED.blocker_text,
                    last_report_kind = EXCLUDED.last_report_kind,
                    last_report_text = EXCLUDED.last_report_text,
                    last_report_at = EXCLUDED.last_report_at,
                    macro_task_id = EXCLUDED.macro_task_id,
                    cost_usd = EXCLUDED.cost_usd,
                    queued_at = EXCLUDED.queued_at,
                    updated_at = EXCLUDED.updated_at,
                    indexed_at = now()
                "#,
                agent_user_id.as_ref(),
                job.job_id,
                job.blob_sha,
                job.commit_sha,
                job.label,
                job.status.as_ref(),
                job.blocker_text,
                last.map(|report| report.kind.as_ref()),
                last.map(|report| report.text.as_str()),
                last.map(|report| report.at),
                job.macro_task_id,
                job.cost_usd,
                job.queued_at,
                job.updated_at,
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn delete_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), PgRepoRepositoryError> {
        sqlx::query!(
            "DELETE FROM agent_repos WHERE agent_user_id = $1",
            agent_user_id.as_ref(),
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}

/// A stored migration number that is not positive.
fn stored_number(number: i32) -> Result<MigrationNumber, PgRepoRepositoryError> {
    u32::try_from(number)
        .ok()
        .and_then(|number| MigrationNumber::new(number).ok())
        .ok_or(PgRepoRepositoryError::MalformedMigration(
            number.to_string(),
        ))
}

fn database_number(number: MigrationNumber) -> Result<i32, PgRepoRepositoryError> {
    i32::try_from(number.get())
        .map_err(|_| PgRepoRepositoryError::MalformedMigration(number.to_string()))
}

fn stored_agent(agent_user_id: String) -> Result<MacroUserIdStr<'static>, PgRepoRepositoryError> {
    MacroUserIdStr::try_from(agent_user_id.clone())
        .map_err(|_| PgRepoRepositoryError::MalformedUserId(agent_user_id))
}

impl MigrationRecords for PgRepoRepository {
    type Err = PgRepoRepositoryError;
    type Lock = PgRepoLock;

    async fn lock_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<PgRepoLock, PgRepoRepositoryError> {
        RepoRepository::lock_repo(self, agent_user_id).await
    }

    #[tracing::instrument(skip_all, err)]
    async fn repo_exists(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<bool, PgRepoRepositoryError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM agent_repos WHERE agent_user_id = $1) AS "exists!""#,
            agent_user_id.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?)
    }

    #[tracing::instrument(skip_all, err)]
    async fn migrations(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<IndexedMigration>, PgRepoRepositoryError> {
        let rows = sqlx::query!(
            r#"
            SELECT migration_id, status, decided_at, decided_by, reason, commit_sha,
                   manifest_blob
            FROM teammate_repo_migration
            WHERE agent_user_id = $1
            "#,
            agent_user_id.as_ref(),
        )
        .fetch_all(&self.pool)
        .await?;
        // A row this build can't read is left out, not the list; indexing
        // then re-reads its record from git.
        let mut migrations = Vec::with_capacity(rows.len());
        for row in rows {
            let number = match stored_number(row.migration_id) {
                Ok(number) => number,
                Err(error) => {
                    tracing::warn!(
                        table = "teammate_repo_migration",
                        migration_id = row.migration_id,
                        %error,
                        "skipping a brain migration row with a malformed number"
                    );
                    continue;
                }
            };
            let status = match MigrationStatus::from_str(&row.status) {
                Ok(status) => status,
                Err(error) => {
                    tracing::warn!(
                        table = "teammate_repo_migration",
                        migration_id = row.migration_id,
                        status = %row.status,
                        %error,
                        "skipping a brain migration row with an unknown status"
                    );
                    continue;
                }
            };
            migrations.push(IndexedMigration {
                number,
                status,
                decided_at: row.decided_at,
                decided_by: row.decided_by,
                reason: row.reason,
                commit_sha: row.commit_sha,
                manifest_blob: row.manifest_blob,
            });
        }
        Ok(migrations)
    }

    #[tracing::instrument(skip_all, fields(rows = rows.len(), removed = removed.len()), err)]
    async fn replace_migrations(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        rows: &[IndexedMigration],
        removed: &[MigrationNumber],
    ) -> Result<(), PgRepoRepositoryError> {
        let removed = removed
            .iter()
            .map(|number| database_number(*number))
            .collect::<Result<Vec<_>, _>>()?;
        let mut transaction = self.pool.begin().await?;
        if !removed.is_empty() {
            sqlx::query!(
                "DELETE FROM teammate_repo_migration WHERE agent_user_id = $1 AND migration_id = ANY($2)",
                agent_user_id.as_ref(),
                &removed,
            )
            .execute(&mut *transaction)
            .await?;
        }
        for row in rows {
            sqlx::query!(
                r#"
                INSERT INTO teammate_repo_migration (
                    agent_user_id, migration_id, status, decided_at, decided_by, reason,
                    commit_sha, manifest_blob
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                ON CONFLICT (agent_user_id, migration_id) DO UPDATE SET
                    status = EXCLUDED.status,
                    decided_at = EXCLUDED.decided_at,
                    decided_by = EXCLUDED.decided_by,
                    reason = EXCLUDED.reason,
                    commit_sha = EXCLUDED.commit_sha,
                    manifest_blob = EXCLUDED.manifest_blob,
                    indexed_at = now()
                "#,
                agent_user_id.as_ref(),
                database_number(row.number)?,
                row.status.as_ref(),
                row.decided_at,
                row.decided_by,
                row.reason,
                row.commit_sha,
                row.manifest_blob,
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(migration = number.get(), limit), err)]
    async fn unanswered(
        &self,
        number: MigrationNumber,
        limit: u32,
    ) -> Result<Vec<MacroUserIdStr<'static>>, PgRepoRepositoryError> {
        let agents = sqlx::query_scalar!(
            r#"
            SELECT r.agent_user_id
            FROM agent_repos r
            WHERE NOT EXISTS (
                SELECT 1 FROM teammate_repo_migration m
                WHERE m.agent_user_id = r.agent_user_id AND m.migration_id = $1
            )
            ORDER BY r.created_at, r.agent_user_id
            LIMIT $2
            "#,
            database_number(number)?,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        agents.into_iter().map(stored_agent).collect()
    }
}
