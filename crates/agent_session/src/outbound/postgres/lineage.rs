//! Find the session an agent invocation ran in, and where its work began.

use super::*;
use crate::domain::lineage::{ActingSession, SessionLineageRepo};
use trigger_context::origin::Root;

#[cfg(test)]
mod test;

impl<B: BotFacts + 'static> SessionLineageRepo for PgAgentSessionRepo<B> {
    #[tracing::instrument(err, skip(self))]
    async fn acting_session(&self, correlation: Uuid) -> Result<Option<ActingSession>> {
        let row = sqlx::query!(
            r#"
            SELECT
                session.id AS session_id,
                session.owner_id,
                source.kind AS "kind?",
                source.depth AS "depth?",
                source.root_user_id AS "root_user_id?",
                source.root_routine_id AS "root_routine_id?",
                source.actor_user_id AS "actor_user_id?",
                source.actor_bot_id AS "actor_bot_id?",
                source.on_behalf_of_user_id AS "on_behalf_of_user_id?",
                source.routine_id AS "routine_id?"
            FROM agent_correlations correlation
            JOIN agent_session session ON session.id = correlation.agent_session_id
            LEFT JOIN agent_session_source source ON source.id = session.source_id
            WHERE correlation.id = $1
            "#,
            correlation,
        )
        .fetch_optional(&self.pool)
        .await
        .context("failed to read the session behind an agent invocation")?;
        let Some(row) = row else {
            return Ok(None);
        };

        // The root is the acting session's own root when an agent opened it.
        // Otherwise the session is where the chain starts, and its root is
        // whoever opened it: a routine, a person, or the person an agent
        // acted for when that agent's session was never recorded. A session
        // with no source at all counts as its owner's.
        let user = |id: Option<String>| id.and_then(|id| MacroUserIdStr::try_from(id).ok());
        let root = match (row.root_user_id, row.root_routine_id) {
            (Some(root), _) => user(Some(root)).map(|user| Root::Person { user }),
            (None, Some(routine)) => Some(Root::Routine { routine }),
            (None, None) => match (row.kind.as_deref(), row.routine_id) {
                (Some("routine"), Some(routine)) => Some(Root::Routine { routine }),
                _ => {
                    let opener = match row.actor_bot_id {
                        None => row.actor_user_id,
                        Some(_) => None,
                    };
                    user(opener)
                        .or_else(|| user(row.on_behalf_of_user_id))
                        .or_else(|| {
                            Owner::from_principal_str(&row.owner_id)
                                .ok()
                                .and_then(|owner| owner.as_user().cloned())
                        })
                        .map(|user| Root::Person { user })
                }
            },
        };
        let Some(root) = root else {
            tracing::warn!(
                agent.session.id = %row.session_id,
                "the session behind an agent invocation has no person or routine at its root"
            );
            return Ok(None);
        };
        Ok(Some(ActingSession {
            session: row.session_id,
            root,
            depth: row
                .depth
                .map_or(0, |depth| u8::try_from(depth).unwrap_or(u8::MAX)),
        }))
    }
}
