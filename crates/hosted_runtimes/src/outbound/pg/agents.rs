//! Which agent teammate each computer runs: `agent_user_id` on the computer,
//! or on its reservation while the purchase is confirming.

use std::collections::HashMap;

use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use super::{PgComputerError, PgComputerRepo};
use crate::domain::{agent::ComputerAgents, ids::ComputerId};

/// [`ComputerAgents`] on its own, for services that only ask which agent a
/// computer runs and need none of [`PgComputerRepo`]'s lifecycle storage.
#[derive(Debug, Clone)]
pub struct PgComputerAgents {
    pool: PgPool,
}

impl PgComputerAgents {
    /// Read computers' agents from `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl ComputerAgents for PgComputerRepo {
    type Error = PgComputerError;

    async fn agent_of(
        &self,
        computer: ComputerId,
    ) -> Result<Option<MacroUserIdStr<'static>>, PgComputerError> {
        PgComputerAgents::new(self.pool.clone())
            .agent_of(computer)
            .await
    }

    async fn computer_for_agent(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, PgComputerError> {
        PgComputerAgents::new(self.pool.clone())
            .computer_for_agent(team_id, agent)
            .await
    }

    async fn has_live_computer(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<bool, PgComputerError> {
        PgComputerAgents::new(self.pool.clone())
            .has_live_computer(team_id, agent)
            .await
    }

    async fn declined_settling(&self, agent: &MacroUserIdStr<'_>) -> Result<bool, PgComputerError> {
        PgComputerAgents::new(self.pool.clone())
            .declined_settling(agent)
            .await
    }
}

/// The harness listings mark an agent teammate's computer by its agent.
impl harnesses::domain::ports::ComputerTeamAgents for PgComputerAgents {
    type Err = PgComputerError;

    #[tracing::instrument(skip_all, fields(computers = computers.len()), err)]
    async fn team_agents_of(
        &self,
        computers: &[ComputerId],
    ) -> Result<HashMap<ComputerId, MacroUserIdStr<'static>>, PgComputerError> {
        let ids: Vec<Uuid> = computers
            .iter()
            .map(|computer| computer.as_uuid())
            .collect();
        // A purchase still confirming counts, as in `agent_of`: its id is
        // the future computer's.
        let rows = sqlx::query!(
            r#"
            SELECT id AS "id!", agent_user_id AS "agent_user_id!"
            FROM hosted_runtime
            WHERE id = ANY($1) AND agent_user_id IS NOT NULL
            UNION ALL
            SELECT id AS "id!", agent_user_id AS "agent_user_id!"
            FROM computer_reservation
            WHERE id = ANY($1) AND agent_user_id IS NOT NULL
            "#,
            &ids,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let agent = MacroUserIdStr::try_from(row.agent_user_id).map_err(|_| {
                    PgComputerError::Corrupt("agent_user_id is not a Macro user id".to_owned())
                })?;
                Ok((ComputerId::new_from_uuid(row.id), agent))
            })
            .collect()
    }
}

impl ComputerAgents for PgComputerAgents {
    type Error = PgComputerError;

    #[tracing::instrument(skip(self), err)]
    async fn agent_of(
        &self,
        computer: ComputerId,
    ) -> Result<Option<MacroUserIdStr<'static>>, PgComputerError> {
        let agent = sqlx::query_scalar!(
            r#"
            SELECT agent_user_id FROM hosted_runtime WHERE id = $1
            UNION ALL
            SELECT agent_user_id FROM computer_reservation WHERE id = $1
            LIMIT 1
            "#,
            computer.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        agent
            .map(|agent| {
                MacroUserIdStr::try_from(agent).map_err(|_| {
                    PgComputerError::Corrupt("agent_user_id is not a Macro user id".to_owned())
                })
            })
            .transpose()
    }

    #[tracing::instrument(skip(self, agent), err)]
    async fn computer_for_agent(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, PgComputerError> {
        // A purchase still confirming counts, ahead of a computer released
        // for a refused charge that it replaces: its id is the future
        // computer's.
        let id = sqlx::query_scalar!(
            r#"
            SELECT id AS "id!" FROM (
                SELECT id, 0 AS rank FROM computer_reservation
                WHERE team_id = $1 AND agent_user_id = $2
                UNION ALL
                SELECT id, 1 FROM hosted_runtime WHERE team_id = $1 AND agent_user_id = $2
            ) linked
            ORDER BY rank
            LIMIT 1
            "#,
            team_id,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(id.map(ComputerId::new_from_uuid))
    }

    #[tracing::instrument(skip(self, agent), err)]
    async fn has_live_computer(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<bool, PgComputerError> {
        Ok(sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM hosted_runtime
                WHERE team_id = $1 AND agent_user_id = $2
                  AND (state->'phase'->>'phase') <> 'destroying'
            ) AS "live!"
            "#,
            team_id,
            agent.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?)
    }

    #[tracing::instrument(skip(self, agent), err)]
    async fn declined_settling(&self, agent: &MacroUserIdStr<'_>) -> Result<bool, PgComputerError> {
        // One computer per agent (unique index); its outbox rows are
        // deleted as they finish, so the effect table stays small. Only the
        // agents worker's hold reads the link: the fleet's teardown doesn't,
        // and an agent's payment failure queues no notice.
        Ok(sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM hosted_runtime runtime
                JOIN hosted_runtime_effect effect ON effect.computer_id = runtime.id
                WHERE runtime.agent_user_id = $1 AND runtime.state->>'failure' = 'payment'
                  AND effect.worker = 'agents'
            ) AS "settling!"
            "#,
            agent.as_ref(),
        )
        .fetch_one(&self.pool)
        .await?)
    }
}
