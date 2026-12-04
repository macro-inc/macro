//! Reports in Postgres: `teammate_issue_report`, one row per thread. Only
//! facts are kept (who, which problem, how often, posted or not), never a
//! report's text, which is in the posted message alone.

#[cfg(test)]
mod test;

use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{
    models::{
        DEDUPE_WINDOW, Filed, Filing, IssueCategory, MAX_THREADS_OVERALL,
        MAX_THREADS_PER_TEAMMATE, RATE_WINDOW,
    },
    ports::IssueReportRepo,
};

/// Postgres implementation of [`IssueReportRepo`].
#[derive(Clone)]
pub struct PgIssueReports {
    pool: PgPool,
}

impl PgIssueReports {
    /// Reports on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct ThreadRow {
    id: Uuid,
    reports: i32,
    posted: bool,
    last_report_id: Uuid,
}

impl ThreadRow {
    fn filing(&self, reports: i32, replayed: bool) -> Filing {
        Filing::Thread {
            thread: self.id,
            reports: u32::try_from(reports).unwrap_or(u32::MAX),
            posted: self.posted,
            replayed,
        }
    }
}

/// A count as the limits are written.
fn count(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl IssueReportRepo for PgIssueReports {
    type Err = sqlx::Error;

    #[tracing::instrument(name = "teammate.issue_report.store", skip_all, err)]
    async fn file(&self, report: &Filed) -> Result<Filing, Self::Err> {
        let mut tx = self.pool.begin().await?;

        // One problem's reports are filed one at a time, so two reports of
        // a new problem arriving together open one thread, not two.
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))",
            report.fingerprint.to_string(),
        )
        .execute(&mut *tx)
        .await?;

        let open = sqlx::query_as!(
            ThreadRow,
            r#"
            SELECT id, reports, posted_at IS NOT NULL AS "posted!", last_report_id
            FROM teammate_issue_report
            WHERE fingerprint = $1 AND opened_at > $2
            ORDER BY opened_at DESC
            LIMIT 1
            FOR UPDATE
            "#,
            report.fingerprint,
            report.at - DEDUPE_WINDOW,
        )
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(open) = open {
            if open.id == report.id || open.last_report_id == report.id {
                tx.commit().await?;
                return Ok(open.filing(open.reports, true));
            }
            let reports = sqlx::query_scalar!(
                r#"
                UPDATE teammate_issue_report
                SET reports = reports + 1, last_report_id = $2, last_reported_at = $3
                WHERE id = $1
                RETURNING reports
                "#,
                open.id,
                report.id,
                report.at,
            )
            .fetch_one(&mut *tx)
            .await?;
            tx.commit().await?;
            return Ok(open.filing(reports, false));
        }

        let recent = sqlx::query!(
            r#"
            SELECT
                count(*) FILTER (WHERE agent_user_id = $1) AS "teammate!",
                count(*) AS "overall!"
            FROM teammate_issue_report
            WHERE opened_at > $2
            "#,
            report.agent.as_ref(),
            report.at - RATE_WINDOW,
        )
        .fetch_one(&mut *tx)
        .await?;
        if count(recent.teammate) >= MAX_THREADS_PER_TEAMMATE
            || count(recent.overall) >= MAX_THREADS_OVERALL
        {
            tx.commit().await?;
            return Ok(Filing::RateLimited);
        }

        let inserted = sqlx::query!(
            r#"
            INSERT INTO teammate_issue_report
                (id, fingerprint, agent_user_id, team_id, category, opened_at,
                 last_reported_at, last_report_id)
            VALUES ($1, $2, $3, $4, $5, $6, $6, $1)
            ON CONFLICT (id) DO NOTHING
            "#,
            report.id,
            report.fingerprint,
            report.agent.as_ref(),
            report.team_id,
            report.category as IssueCategory,
            report.at,
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();

        // The id is taken: a retry of a report that opened a thread now past
        // its window. It is that thread's, unchanged.
        let filing = if inserted == 0 {
            let row = sqlx::query_as!(
                ThreadRow,
                r#"
                SELECT id, reports, posted_at IS NOT NULL AS "posted!", last_report_id
                FROM teammate_issue_report
                WHERE id = $1
                "#,
                report.id,
            )
            .fetch_one(&mut *tx)
            .await?;
            row.filing(row.reports, true)
        } else {
            Filing::Thread {
                thread: report.id,
                reports: 1,
                posted: false,
                replayed: false,
            }
        };
        tx.commit().await?;
        Ok(filing)
    }

    #[tracing::instrument(name = "teammate.issue_report.mark_posted", skip_all, err)]
    async fn mark_posted(&self, thread: Uuid) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE teammate_issue_report
            SET posted_at = COALESCE(posted_at, now())
            WHERE id = $1
            "#,
            thread,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
