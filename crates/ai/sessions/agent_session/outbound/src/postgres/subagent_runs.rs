use super::*;
use agent_session_core::subagent_runs::{ChildRun, SubagentRunRepo};

impl<B: BotFacts + 'static> SubagentRunRepo for PgAgentSessionRepo<B> {
    async fn parent_owner(
        &self,
        parent: AgentSessionId,
    ) -> std::result::Result<Option<MacroUserIdStr<'static>>, rootcause::Report> {
        match AgentSessionRepo::get(self, parent).await {
            Ok(session) => Ok(session.owner_id.as_user().cloned()),
            Err(agent_session_core::error::AgentSessionError::NotFound(_)) => Ok(None),
            Err(error) => Err(rootcause::report!(error)
                .context("read parent session owner")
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
            SELECT id, model, created_at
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
