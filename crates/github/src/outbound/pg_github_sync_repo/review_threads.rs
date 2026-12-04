//! Short, fenced transactions for durable review-thread refresh jobs.

use super::*;
use crate::domain::models::{ClaimedReviewThreadRefresh, ReviewThreadRefreshRequest};

impl PgGithubSyncRepo {
    // Database errors can include repository slugs; callers report fixed categories.
    #[tracing::instrument(name = "github.review_threads.enqueue", skip_all,
        fields(repository_id = request.repository_id, number = request.pull_number))]
    pub(super) async fn enqueue_review_thread_refresh(
        &self,
        request: &ReviewThreadRefreshRequest,
    ) -> Result<(), sqlx::Error> {
        let installation_id = i64::try_from(request.installation_id)
            .map_err(|error| sqlx::Error::Encode(error.into()))?;
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            r#"
            INSERT INTO github_review_thread_refresh (
                repository_id, pull_number, installation_id, owner, repo, due_at,
                requested_generation, applied_generation, event_count
            ) VALUES ($1, $2, $3, $4, $5, clock_timestamp() + interval '3 seconds', 1, 0, 1)
            ON CONFLICT (repository_id, pull_number) DO UPDATE SET
                installation_id = EXCLUDED.installation_id,
                owner = EXCLUDED.owner, repo = EXCLUDED.repo,
                due_at = GREATEST(github_review_thread_refresh.due_at, clock_timestamp() + interval '3 seconds'),
                requested_generation = github_review_thread_refresh.requested_generation + 1,
                event_count = github_review_thread_refresh.event_count + 1
            "#,
            request.repository_id,
            request.pull_number,
            installation_id,
            request.owner,
            request.repo,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    pub(super) async fn claim_due_review_threads(
        &self,
        limit: u32,
    ) -> Result<Vec<ClaimedReviewThreadRefresh>, sqlx::Error> {
        let limit = i64::from(limit.min(4));
        if limit == 0 {
            return Ok(Vec::new());
        }
        let token = uuid::Uuid::now_v7();
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        // The same expression indexes both pending debounce waits and active leases.
        // A queue containing only future/leased work therefore does not scan its backlog.
        let rows = sqlx::query!(
            r#"
            WITH due AS (
                SELECT repository_id, pull_number
                FROM github_review_thread_refresh
                WHERE requested_generation > applied_generation
                  AND GREATEST(due_at, lease_until) <= statement_timestamp()
                ORDER BY GREATEST(due_at, lease_until), repository_id, pull_number
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
            UPDATE github_review_thread_refresh AS job SET
                lease_token = $2,
                lease_until = clock_timestamp() + interval '60 seconds'
            FROM due
            WHERE job.repository_id = due.repository_id AND job.pull_number = due.pull_number
            RETURNING job.repository_id, job.pull_number, job.installation_id,
                job.owner, job.repo, job.requested_generation, job.event_count,
                job.lease_token AS "lease_token!",
                job.lease_until - interval '60 seconds' AS "claimed_at!"
            "#,
            limit,
            token,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        rows.into_iter()
            .map(|row| {
                Ok(ClaimedReviewThreadRefresh {
                    request: ReviewThreadRefreshRequest {
                        repository_id: row.repository_id,
                        pull_number: row.pull_number,
                        installation_id: u64::try_from(row.installation_id)
                            .map_err(|error| sqlx::Error::Decode(error.into()))?,
                        owner: row.owner,
                        repo: row.repo,
                    },
                    generation: row.requested_generation,
                    event_count: row.event_count,
                    lease_token: row.lease_token,
                    claimed_at: row.claimed_at,
                })
            })
            .collect()
    }

    pub(super) async fn review_thread_lease_valid(
        &self,
        claim: &ClaimedReviewThreadRefresh,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (
                SELECT 1 FROM github_review_thread_refresh
                WHERE repository_id = $1 AND pull_number = $2
                  AND lease_token = $3 AND lease_until > clock_timestamp()
            ) AS "valid!""#,
            claim.request.repository_id,
            claim.request.pull_number,
            claim.lease_token,
        )
        .fetch_one(&self.pool)
        .await
    }

    pub(super) async fn finish_review_thread_lease(
        &self,
        claim: &ClaimedReviewThreadRefresh,
        success: bool,
    ) -> Result<(), sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        if success {
            // Keep only pending work. A concurrent invalidation either raised the
            // generation before this lock, or inserts a new job after commit.
            sqlx::query!(
                r#"DELETE FROM github_review_thread_refresh
                   WHERE repository_id = $1 AND pull_number = $2
                     AND lease_token = $3 AND lease_until > clock_timestamp()
                     AND requested_generation = $4"#,
                claim.request.repository_id,
                claim.request.pull_number,
                claim.lease_token,
                claim.generation,
            )
            .execute(&mut *tx)
            .await?;
        }
        // A later invalidation keeps its generation and count. An expired worker
        // cannot clear a replacement claim or mark its work applied.
        sqlx::query!(
            r#"
            UPDATE github_review_thread_refresh SET
                applied_generation = CASE WHEN $4 THEN GREATEST(applied_generation, $5) ELSE applied_generation END,
                event_count = CASE WHEN $4 THEN GREATEST(0, event_count - $6) ELSE event_count END,
                due_at = CASE WHEN $4 THEN due_at
                              ELSE GREATEST(due_at, clock_timestamp() + interval '5 seconds') END,
                lease_token = NULL, lease_until = NULL
            WHERE repository_id = $1 AND pull_number = $2
              AND lease_token = $3 AND lease_until > clock_timestamp()
            "#,
            claim.request.repository_id, claim.request.pull_number, claim.lease_token,
            success, claim.generation, claim.event_count,
        ).execute(&mut *tx).await?;
        tx.commit().await
    }
}
