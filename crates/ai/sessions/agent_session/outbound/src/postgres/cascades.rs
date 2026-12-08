//! A session's routine run cascade, on its source row.

use super::*;
use agent_attribution::{Cascade, CascadePath};
use agent_session_core::cascades::SessionCascades;

#[cfg(test)]
mod test;

#[async_trait::async_trait]
impl<B: BotFacts + 'static> SessionCascades for PgAgentSessionRepo<B> {
    #[tracing::instrument(err, skip(self, cascade), fields(
        routine_cascade_id = ?cascade.map(|cascade| cascade.id),
        routine_cascade_depth = ?cascade.map(|cascade| cascade.depth()),
    ))]
    async fn record(&self, session: Uuid, cascade: Option<Cascade>) -> Result<()> {
        // One row per session, by its primary key through the session's.
        let path = cascade.map(|cascade| cascade.path.as_slice().to_vec());
        sqlx::query!(
            r#"
            UPDATE agent_session_source source
            SET cascade_id = $2, cascade_run_id = $3, cascade_path = $4
            FROM agent_session session
            WHERE session.id = $1 AND source.id = session.source_id
              AND (source.cascade_run_id IS DISTINCT FROM $3
                   OR source.cascade_id IS DISTINCT FROM $2)
            "#,
            session,
            cascade.map(|cascade| cascade.id),
            cascade.map(|cascade| cascade.run_id),
            path.as_deref(),
        )
        .execute(&self.pool)
        .await
        .context("failed to keep a session's routine cascade")?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn cascade(&self, session: Uuid) -> Result<Option<Cascade>> {
        let row = sqlx::query!(
            r#"
            SELECT source.cascade_id AS "cascade_id?", source.cascade_run_id AS "cascade_run_id?",
                   source.cascade_path AS "cascade_path?"
            FROM agent_session session
            JOIN agent_session_source source ON source.id = session.source_id
            WHERE session.id = $1
            "#,
            session,
        )
        .fetch_optional(&self.pool)
        .await
        .context("failed to read a session's routine cascade")?;
        let Some(row) = row else {
            return Ok(None);
        };
        let (Some(id), Some(run_id), Some(path)) =
            (row.cascade_id, row.cascade_run_id, row.cascade_path)
        else {
            return Ok(None);
        };
        let path =
            CascadePath::new(&path).context("a session's stored cascade path is malformed")?;
        Ok(Some(Cascade { id, run_id, path }))
    }
}
