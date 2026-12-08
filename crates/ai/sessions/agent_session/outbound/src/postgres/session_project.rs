//! Persist the project a session works on.

use super::*;
use agent_session_core::session_project::{ProjectId, SessionProjectRepo};

impl<B: BotFacts + 'static> SessionProjectRepo for PgAgentSessionRepo<B> {
    async fn set_project(
        &self,
        session: AgentSessionId,
        owner: &MacroUserIdStr<'static>,
        project: ProjectId,
    ) -> Result<bool> {
        // The subquery locks the row before reading the previous project, so `changed`
        // compares against the value this write replaces.
        let changed = sqlx::query_scalar!(
            r#"
            UPDATE agent_session AS session SET initiative_id = $3
            FROM (
                SELECT id, initiative_id FROM agent_session
                WHERE id = $1 AND owner_id = $2 FOR UPDATE
            ) AS previous
            WHERE session.id = previous.id
            RETURNING previous.initiative_id IS DISTINCT FROM $3 AS "changed!"
            "#,
            session.as_uuid(),
            owner.as_ref(),
            project.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(anyhow::Error::from)?
        .ok_or(AgentSessionError::Forbidden)?;
        Ok(changed)
    }
}
