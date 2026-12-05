//! Fenced PR jobs and an indexed installation scheduler for shared rate limits.

use super::*;
use crate::domain::models::{
    ClaimedReviewThreadRefresh, REVIEW_THREAD_DEBOUNCE, REVIEW_THREAD_LEASE,
    REVIEW_THREAD_MAX_DEBOUNCE, ReviewThreadRefreshRequest, ReviewThreadRetry,
};

impl PgGithubSyncRepo {
    pub(super) async fn enqueue_review_thread_refresh(
        &self,
        request: &ReviewThreadRefreshRequest,
    ) -> Result<(), sqlx::Error> {
        self.enqueue_review_thread_refreshes(std::slice::from_ref(request))
            .await
    }

    #[tracing::instrument(name = "github.review_threads.enqueue", skip_all, fields(item_count = requests.len() as i64))]
    pub(super) async fn enqueue_review_thread_refreshes(
        &self,
        requests: &[ReviewThreadRefreshRequest],
    ) -> Result<(), sqlx::Error> {
        if requests.is_empty() {
            return Ok(());
        }
        if requests.len() > 100 {
            return Err(sqlx::Error::Protocol(
                "review-thread admission batch exceeds 100".into(),
            ));
        }
        let mut repositories = Vec::with_capacity(requests.len());
        let mut numbers = Vec::with_capacity(requests.len());
        let mut installations = Vec::with_capacity(requests.len());
        let mut owners = Vec::with_capacity(requests.len());
        let mut repos = Vec::with_capacity(requests.len());
        let mut traces = Vec::with_capacity(requests.len());
        let mut delays = Vec::with_capacity(requests.len());
        for request in requests {
            repositories.push(request.repository_id);
            numbers.push(request.pull_number);
            installations.push(
                i64::try_from(request.installation_id)
                    .map_err(|error| sqlx::Error::Encode(error.into()))?,
            );
            owners.push(request.owner.clone());
            repos.push(request.repo.clone());
            traces.push(request.trace_id.clone().unwrap_or_default());
            delays.push(request.delay.as_secs_f64());
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        // Lock installation schedules before job rows in every writer, in stable order.
        sqlx::query!(
            r#"INSERT INTO github_review_thread_schedule (installation_id, next_due_at)
               SELECT installation_id, min(clock_timestamp() + (delay + $3) * interval '1 second')
               FROM unnest($1::bigint[], $2::double precision[]) AS items(installation_id, delay)
               GROUP BY installation_id ORDER BY installation_id
               ON CONFLICT (installation_id) DO UPDATE
               SET next_due_at = LEAST(github_review_thread_schedule.next_due_at, EXCLUDED.next_due_at)"#,
            &installations, &delays, REVIEW_THREAD_DEBOUNCE.as_secs_f64(),
        ).execute(&mut *tx).await?;
        sqlx::query!(
            r#"INSERT INTO github_review_thread_refresh (
                repository_id, pull_number, installation_id, owner, repo, trace_id,
                due_at, first_requested_at, requested_generation, applied_generation, event_count)
            SELECT repository_id, pull_number, installation_id, owner, repo, NULLIF(trace_id, ''),
                clock_timestamp() + (delay + $8) * interval '1 second',
                clock_timestamp() + delay * interval '1 second', 1, 0, 1
            FROM unnest($1::bigint[], $2::bigint[], $3::bigint[], $4::text[], $5::text[], $6::text[], $7::double precision[])
                AS requests(repository_id, pull_number, installation_id, owner, repo, trace_id, delay)
            ORDER BY installation_id, repository_id, pull_number
            ON CONFLICT (repository_id, pull_number) DO UPDATE SET
                installation_id = EXCLUDED.installation_id,
                owner = EXCLUDED.owner, repo = EXCLUDED.repo, trace_id = EXCLUDED.trace_id,
                first_requested_at = CASE WHEN github_review_thread_refresh.requested_generation = github_review_thread_refresh.claimed_generation
                    THEN clock_timestamp() ELSE LEAST(github_review_thread_refresh.first_requested_at, clock_timestamp()) END,
                due_at = GREATEST(github_review_thread_refresh.retry_not_before,
                    LEAST(clock_timestamp() + $8 * interval '1 second',
                        (CASE WHEN github_review_thread_refresh.requested_generation = github_review_thread_refresh.claimed_generation
                            THEN clock_timestamp() ELSE LEAST(github_review_thread_refresh.first_requested_at, clock_timestamp()) END)
                        + $9 * interval '1 second')),
                attempts = 0,
                requested_generation = github_review_thread_refresh.requested_generation + 1,
                event_count = github_review_thread_refresh.event_count + 1"#,
            &repositories, &numbers, &installations, &owners, &repos, &traces, &delays,
            REVIEW_THREAD_DEBOUNCE.as_secs_f64(), REVIEW_THREAD_MAX_DEBOUNCE.as_secs_f64(),
        ).execute(&mut *tx).await?;
        sqlx::query!(
            r#"UPDATE github_review_thread_schedule schedule SET next_due_at = (
                   SELECT GREATEST(due_at, lease_until) FROM github_review_thread_refresh
                   WHERE installation_id = schedule.installation_id AND requested_generation > applied_generation
                   ORDER BY GREATEST(due_at, lease_until), repository_id, pull_number LIMIT 1
               ) WHERE schedule.installation_id = ANY($1)"#,
            &installations,
        ).execute(&mut *tx).await?;
        tx.commit().await
    }

    pub(super) async fn claim_due_review_threads(
        &self,
        limit: u32,
    ) -> Result<Vec<ClaimedReviewThreadRefresh>, sqlx::Error> {
        let mut claims = Vec::new();
        for _ in 0..limit.min(4) {
            let mut tx = self.pool.begin().await?;
            sqlx::query!("SET LOCAL statement_timeout = '5s'")
                .execute(&mut *tx)
                .await?;
            let installation = sqlx::query_scalar!(
                r#"SELECT installation_id FROM github_review_thread_schedule
                   WHERE GREATEST(next_due_at, retry_not_before) <= statement_timestamp()
                   ORDER BY GREATEST(next_due_at, retry_not_before), installation_id
                   LIMIT 1 FOR UPDATE SKIP LOCKED"#,
            )
            .fetch_optional(&mut *tx)
            .await?;
            let Some(installation) = installation else {
                tx.commit().await?;
                break;
            };
            let row = sqlx::query!(
                r#"WITH due AS (
                    SELECT repository_id, pull_number FROM github_review_thread_refresh
                    WHERE installation_id = $1 AND requested_generation > applied_generation
                      AND GREATEST(due_at, lease_until) <= statement_timestamp()
                    ORDER BY GREATEST(due_at, lease_until), repository_id, pull_number
                    LIMIT 1 FOR UPDATE SKIP LOCKED
                ) UPDATE github_review_thread_refresh AS job SET
                    lease_token = $2, lease_until = clock_timestamp() + $3 * interval '1 second',
                    claimed_generation = job.requested_generation, attempts = job.attempts + 1
                  FROM due WHERE job.repository_id = due.repository_id AND job.pull_number = due.pull_number
                RETURNING job.repository_id, job.pull_number, job.installation_id, job.owner, job.repo, job.trace_id,
                    job.requested_generation, job.event_count, job.attempts, job.lease_token AS "lease_token!",
                    job.lease_until - $3 * interval '1 second' AS "claimed_at!""#,
                installation, uuid::Uuid::now_v7(), REVIEW_THREAD_LEASE.as_secs_f64(),
            ).fetch_optional(&mut *tx).await?;
            Self::refresh_installation_schedule(&mut tx, installation).await?;
            tx.commit().await?;
            if let Some(row) = row {
                claims.push(ClaimedReviewThreadRefresh {
                    request: ReviewThreadRefreshRequest {
                        repository_id: row.repository_id,
                        pull_number: row.pull_number,
                        installation_id: u64::try_from(row.installation_id)
                            .map_err(|error| sqlx::Error::Decode(error.into()))?,
                        owner: row.owner,
                        repo: row.repo,
                        trace_id: row.trace_id,
                        delay: std::time::Duration::ZERO,
                    },
                    generation: row.requested_generation,
                    event_count: row.event_count,
                    lease_token: row.lease_token,
                    claimed_at: row.claimed_at,
                    attempts: u32::try_from(row.attempts)
                        .map_err(|error| sqlx::Error::Decode(error.into()))?,
                });
            }
        }
        Ok(claims)
    }

    async fn refresh_installation_schedule(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        installation: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"UPDATE github_review_thread_schedule SET next_due_at = COALESCE((
                   SELECT GREATEST(due_at, lease_until) FROM github_review_thread_refresh
                   WHERE installation_id = $1 AND requested_generation > applied_generation
                   ORDER BY GREATEST(due_at, lease_until), repository_id, pull_number LIMIT 1
               ), retry_not_before) WHERE installation_id = $1"#,
            installation,
        )
        .execute(&mut **tx)
        .await?;
        sqlx::query!(
            r#"DELETE FROM github_review_thread_schedule
               WHERE installation_id = $1 AND retry_not_before <= statement_timestamp()
                 AND (SELECT repository_id FROM github_review_thread_refresh
                     WHERE installation_id = $1 AND requested_generation > applied_generation
                     ORDER BY GREATEST(due_at, lease_until), repository_id, pull_number LIMIT 1) IS NULL"#,
            installation,
        )
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub(super) async fn review_thread_lease_valid(
        &self,
        claim: &ClaimedReviewThreadRefresh,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (
                SELECT 1 FROM github_review_thread_refresh job
                JOIN github_review_thread_schedule schedule ON schedule.installation_id = job.installation_id
                WHERE repository_id = $1 AND pull_number = $2 AND job.installation_id = $4
                  AND lease_token = $3 AND lease_until > clock_timestamp()
                  AND schedule.retry_not_before <= clock_timestamp()
            ) AS "valid!""#,
            claim.request.repository_id, claim.request.pull_number, claim.lease_token,
            i64::try_from(claim.request.installation_id).map_err(|error| sqlx::Error::Encode(error.into()))?,
        ).fetch_one(&self.pool).await
    }

    pub(super) async fn finish_review_thread_lease(
        &self,
        claim: &ClaimedReviewThreadRefresh,
        retry: Option<ReviewThreadRetry>,
    ) -> Result<(), sqlx::Error> {
        let installation = i64::try_from(claim.request.installation_id)
            .map_err(|error| sqlx::Error::Encode(error.into()))?;
        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query_scalar!("SELECT installation_id FROM github_review_thread_schedule WHERE installation_id = $1 FOR UPDATE", installation)
            .fetch_optional(&mut *tx).await?;
        // Only the current lease can pause its installation; stale failures are inert.
        if let Some(ReviewThreadRetry::RateLimited(delay)) = retry {
            sqlx::query!(
                r#"UPDATE github_review_thread_schedule SET retry_not_before = GREATEST(retry_not_before, clock_timestamp() + $2 * interval '1 second')
                   WHERE installation_id = $1 AND EXISTS (
                       SELECT 1 FROM github_review_thread_refresh WHERE repository_id = $3 AND pull_number = $4
                         AND installation_id = $1 AND lease_token = $5 AND lease_until > clock_timestamp())"#,
                installation, delay.as_secs_f64(), claim.request.repository_id, claim.request.pull_number, claim.lease_token,
            ).execute(&mut *tx).await?;
        }
        if retry.is_none() {
            sqlx::query!(
                r#"DELETE FROM github_review_thread_refresh WHERE repository_id = $1 AND pull_number = $2
                   AND installation_id = $5 AND lease_token = $3 AND lease_until > clock_timestamp()
                   AND requested_generation = $4"#,
                claim.request.repository_id, claim.request.pull_number, claim.lease_token, claim.generation, installation,
            ).execute(&mut *tx).await?;
        }
        sqlx::query!(
            r#"UPDATE github_review_thread_refresh SET
                applied_generation = CASE WHEN $4::double precision IS NULL THEN GREATEST(applied_generation, $5) ELSE applied_generation END,
                event_count = CASE WHEN $4::double precision IS NULL THEN GREATEST(0, event_count - $6) ELSE event_count END,
                retry_not_before = CASE WHEN $4::double precision IS NULL THEN '-infinity'::timestamptz ELSE clock_timestamp() + $4 * interval '1 second' END,
                due_at = CASE WHEN $4::double precision IS NULL THEN due_at ELSE GREATEST(due_at, clock_timestamp() + $4 * interval '1 second') END,
                attempts = CASE WHEN requested_generation > $5 THEN 0 ELSE attempts END,
                lease_token = NULL, lease_until = NULL, claimed_generation = NULL
                WHERE repository_id = $1 AND pull_number = $2 AND installation_id = $7
                  AND lease_token = $3 AND lease_until > clock_timestamp()"#,
            claim.request.repository_id, claim.request.pull_number, claim.lease_token,
            retry.map(|retry| retry.delay().as_secs_f64()), claim.generation, claim.event_count, installation,
        ).execute(&mut *tx).await?;
        Self::refresh_installation_schedule(&mut tx, installation).await?;
        tx.commit().await
    }
}
