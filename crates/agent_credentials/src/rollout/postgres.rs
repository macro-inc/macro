//! Agents' creators from MacroDB's `team_agents` rows.

use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;
use uuid::Uuid;

use super::AgentCreators;

#[cfg(test)]
mod test;

/// Reads `team_agents.created_by`, or the team's `owner_id` when the
/// creator's account is gone.
#[derive(Clone)]
pub struct PgAgentCreators {
    pool: PgPool,
}

impl PgAgentCreators {
    /// Read from `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The agent's team and its creator, or `None` for an account with no
    /// `team_agents` row. The one place the creator rule lives: rollout and
    /// billing both answer to it.
    pub async fn seat_of(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<AgentSeat>, Report> {
        // A deleted creator clears `created_by`; the team's owner then decides.
        let Some(row) = sqlx::query!(
            r#"
            SELECT ta.team_id, COALESCE(ta.created_by, t.owner_id) AS "creator!"
            FROM team_agents ta
            JOIN team t ON t.id = ta.team_id
            WHERE ta.user_id = $1
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| Report::new(error).into_dynamic())?
        else {
            return Ok(None);
        };

        let creator = MacroUserIdStr::parse_from_str(&row.creator)
            .map_err(|_| rootcause::report!("a stored creator id is malformed"))?
            .into_owned();
        Ok(Some(AgentSeat {
            team_id: row.team_id,
            creator,
        }))
    }
}

/// Where an agent sits: its team, and the person answerable for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSeat {
    /// The agent's team.
    pub team_id: Uuid,
    /// Its creator, or the team's owner when the creator's account is gone.
    pub creator: MacroUserIdStr<'static>,
}

impl AgentCreators for PgAgentCreators {
    async fn creator_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<MacroUserIdStr<'static>>, Report> {
        Ok(self.seat_of(agent).await?.map(|seat| seat.creator))
    }
}
