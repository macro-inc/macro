//! Append and read the work status reports a session's agent makes.

use super::*;
use crate::domain::session_status::{SessionWorkStatusRepo, WorkStatus, WorkStatusReport};

impl<B: BotFacts + 'static> SessionWorkStatusRepo for PgAgentSessionRepo<B> {
    async fn append_work_status(
        &self,
        session: AgentSessionId,
        status: WorkStatus,
    ) -> Result<WorkStatusReport> {
        // Selecting the session makes a report for a missing one a typed NotFound rather than
        // a foreign key failure.
        let at = sqlx::query_scalar!(
            r#"
            INSERT INTO agent_session_status (session_id, status)
            SELECT id, $2 FROM agent_session WHERE id = $1
            RETURNING created_at
            "#,
            session.as_uuid(),
            status.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .context("append agent session work status")?
        .ok_or(AgentSessionError::NotFound(session))?;
        Ok(WorkStatusReport { status, at })
    }

    async fn latest_work_status(
        &self,
        session: AgentSessionId,
    ) -> Result<Option<WorkStatusReport>> {
        let row = sqlx::query!(
            r#"
            SELECT status, created_at
            FROM agent_session_status
            WHERE session_id = $1
            ORDER BY status_id DESC
            LIMIT 1
            "#,
            session.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await
        .context("read agent session work status")?;
        row.map(|row| {
            let status = row
                .status
                .parse::<WorkStatus>()
                .with_context(|| format!("unknown agent session work status {}", row.status))?;
            Ok(WorkStatusReport {
                status,
                at: row.created_at,
            })
        })
        .transpose()
    }
}
