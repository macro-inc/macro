//! Where a session's work began, and whether an account is a teammate's.

use super::*;
use agent_session_core::lineage::{ActingSession, SessionLineageRepo};
use trigger_context::origin::Root;

#[cfg(test)]
mod test;

impl<B: BotFacts + 'static> SessionLineageRepo for PgAgentSessionRepo<B> {
    #[tracing::instrument(err, skip(self))]
    async fn acting_session(&self, session: Uuid) -> Result<Option<ActingSession>> {
        let row = sqlx::query!(
            r#"
            SELECT
                session.owner_id,
                origin_row.depth AS "depth?",
                to_jsonb(origin_row) AS "source_row?: Json<source::SourceRow>"
            FROM agent_session session
            LEFT JOIN agent_session_source origin_row ON origin_row.id = session.source_id
            WHERE session.id = $1
            "#,
            session,
        )
        .fetch_optional(&self.pool)
        .await
        .context("failed to read the session an agent acted from")?;
        let Some(row) = row else {
            return Ok(None);
        };

        // The chain's root is read from the session's own origin, as every
        // other read of it is. A session with no known origin (a warm
        // session, or one from before origins were recorded) was opened by
        // nobody an agent chain can name, so its owner stands as the root
        // and it counts as depth 0.
        let origin = row
            .source_row
            .map(|Json(source)| source.into_origin())
            .unwrap_or_default();
        let root = match origin.chain_root() {
            Some(root) => root,
            None => {
                tracing::info!(
                    agent.session.id = %session,
                    "an agent acted from a session with no known origin; its owner is the root"
                );
                let owner = Owner::from_principal_str(&row.owner_id)
                    .context("agent session owner is not a principal")?;
                let Some(user) = owner.as_user().cloned() else {
                    tracing::warn!(
                        agent.session.id = %session,
                        "an agent acted from a session no person owns; its chain has no root"
                    );
                    return Ok(None);
                };
                Root::Person { user }
            }
        };
        // Depth only grows from 0, and only teammates' chains are held to a
        // limit, far below 255; another chain deeper than that reads as 255
        // rather than failing the assignment made from it.
        let depth = match row.depth {
            None => 0,
            Some(depth) => u8::try_from(depth.max(0)).unwrap_or(u8::MAX),
        };
        Ok(Some(ActingSession {
            session,
            root,
            depth,
        }))
    }

    #[tracing::instrument(err, skip_all)]
    async fn is_teammate(&self, user: &MacroUserIdStr<'static>) -> Result<bool> {
        let teammate = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM team_agents WHERE user_id = $1) AS "teammate!""#,
            user.as_ref(),
        )
        .fetch_one(&self.pool)
        .await
        .context("failed to read whether an account is an agent teammate")?;
        Ok(teammate)
    }
}
