//! The sessions agents run for the tasks they were assigned.

use super::*;
use crate::domain::assignment_sessions::{AssignmentSessionRepo, RunningAssignmentSession};

impl<B: BotFacts + 'static> AssignmentSessionRepo for PgAgentSessionRepo<B> {
    #[tracing::instrument(skip(self), fields(running = tracing::field::Empty), err)]
    async fn running_assignment_sessions(
        &self,
        task_id: &str,
        keep: Option<BotId>,
    ) -> Result<Vec<RunningAssignmentSession>> {
        // An assignment opens its discussion on the task and roots the
        // session there, so the task's top-level messages bound the search.
        let rows = sqlx::query!(
            r#"
            SELECT session.id, session.bot_id, session.owner_id
            FROM comms_messages AS discussion
            JOIN agent_session AS session ON session.thread_id = discussion.id
            JOIN agent_session_source AS origin ON origin.id = session.source_id
            WHERE discussion.parent_entity_type = 'document'
              AND discussion.parent_entity_id = $1
              AND discussion.thread_id IS NULL
              AND origin.kind IN ('task_assigned', 'project_inherited')
              AND origin.task_id = $1
              AND session.bot_id IS DISTINCT FROM $2
              AND (
                  session.turn_state IN ('starting', 'running', 'blocked')
                  OR (session.turn_state = 'disconnected' AND session.turn_interrupted)
              )
            ORDER BY session.created_at, session.id
            "#,
            task_id,
            keep.map(|bot| bot.as_uuid()),
        )
        .fetch_all(&self.pool)
        .await
        .context("failed to read a task's running assignment sessions")?;
        tracing::Span::current().record("running", rows.len());
        rows.into_iter()
            .map(|row| {
                Ok(RunningAssignmentSession {
                    id: AgentSessionId::new_from_uuid(row.id),
                    bot_id: BotId::new_from_uuid(row.bot_id),
                    owner: Owner::from_principal_str(&row.owner_id)
                        .context("agent session has an unparseable owner")?,
                })
            })
            .collect()
    }
}
