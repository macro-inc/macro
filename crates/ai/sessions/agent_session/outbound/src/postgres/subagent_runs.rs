use super::*;
use agent_session_core::subagent_runs::{ChildRun, ParentSession, SubagentRunRepo};

impl<B: BotFacts + 'static> SubagentRunRepo for PgAgentSessionRepo<B> {
    async fn parent(
        &self,
        parent: AgentSessionId,
    ) -> std::result::Result<Option<ParentSession>, rootcause::Report> {
        match AgentSessionRepo::get(self, parent).await {
            Ok(session) => Ok(Some(ParentSession {
                owner: session.owner_id,
                bot_id: session.bot_id,
                model: session.model,
            })),
            Err(agent_session_core::error::AgentSessionError::NotFound(_)) => Ok(None),
            Err(error) => Err(rootcause::report!(error)
                .context("read the delegating session")
                .into_dynamic()),
        }
    }

    async fn children(
        &self,
        owner: &MacroUserIdStr<'static>,
        parent: AgentSessionId,
    ) -> std::result::Result<Vec<ChildRun>, rootcause::Report> {
        // Served by agent_session_parent_session_idx; a session delegates a
        // handful of runs per turn, so the list stays small.
        let rows = sqlx::query!(
            r#"
            SELECT id, bot_id, model, created_at
            FROM agent_session
            WHERE parent_session_id = $1 AND owner_id = $2
            ORDER BY created_at
            "#,
            parent.as_uuid(),
            owner.as_ref(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| {
            rootcause::report!(error)
                .context("list subagent runs")
                .into_dynamic()
        })?;
        Ok(rows
            .into_iter()
            .map(|row| ChildRun {
                id: AgentSessionId::new_from_uuid(row.id),
                bot_id: BotId::new_from_uuid(row.bot_id),
                model: row.model,
                created_at: row.created_at,
            })
            .collect())
    }

    async fn log(
        &self,
        run: AgentSessionId,
    ) -> std::result::Result<Vec<agent_session_core::model::StoredAgentSessionLog>, rootcause::Report>
    {
        AgentSessionLogRepo::list_by_session(self, run)
            .await
            .map_err(|error| {
                rootcause::report!(error)
                    .context("read a subagent run's log")
                    .into_dynamic()
            })
    }

    async fn set_name(
        &self,
        run: AgentSessionId,
        name: &str,
    ) -> std::result::Result<(), rootcause::Report> {
        AgentSessionRepo::set_name(self, run, name)
            .await
            .map_err(|error| {
                rootcause::report!(error)
                    .context("name a subagent run")
                    .into_dynamic()
            })
    }

    async fn name(
        &self,
        run: AgentSessionId,
    ) -> std::result::Result<Option<String>, rootcause::Report> {
        match AgentSessionRepo::get(self, run).await {
            Ok(session) => Ok(Some(session.name)),
            Err(_) => Ok(None),
        }
    }
}
