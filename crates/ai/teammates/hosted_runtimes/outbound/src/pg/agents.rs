//! Which agent teammate each computer runs: `agent_user_id` on the computer,
//! or on its reservation while the purchase is confirming.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::{PgComputerError, PgComputerRepo};
use hosted_runtimes_core::ports::{AgentWakeRequest, AgentWakeRequests, WakeRequest};
use hosted_runtimes_core::{agent::ComputerAgents, ids::ComputerId};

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

    /// The newest computer that runs `agent` and is not being destroyed.
    async fn live_computer_of_agent_in(
        executor: impl PgExecutor<'_>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, PgComputerError> {
        let id = sqlx::query_scalar!(
            r#"
            SELECT id FROM hosted_runtime
            WHERE agent_user_id = $1
              AND (state->'phase'->>'phase') <> 'destroying'
            ORDER BY created_at DESC
            LIMIT 1
            "#,
            agent.as_ref(),
        )
        .fetch_optional(executor)
        .await?;
        Ok(id.map(ComputerId::new_from_uuid))
    }
}

impl AgentWakeRequests<PgConnection> for PgComputerAgents {
    type Err = PgComputerError;

    #[tracing::instrument(name = "computer.agent_wake.request", skip_all, fields(cause = <&'static str>::from(request.cause), computer_id = tracing::field::Empty, outcome = tracing::field::Empty), err)]
    async fn request_agent_wake_in(
        &self,
        transaction: &mut PgConnection,
        agent: &MacroUserIdStr<'_>,
        request: &WakeRequest,
        now: DateTime<Utc>,
    ) -> Result<AgentWakeRequest, PgComputerError> {
        let span = tracing::Span::current();
        let outcome = match Self::live_computer_of_agent_in(&mut *transaction, agent).await? {
            None => AgentWakeRequest::NotAComputer,
            Some(computer_id) => {
                span.record("computer_id", tracing::field::display(computer_id));
                if PgComputerRepo::request_wake_in(transaction, computer_id, request, now).await? {
                    AgentWakeRequest::Requested
                } else {
                    AgentWakeRequest::Awake
                }
            }
        };
        span.record("outcome", <&'static str>::from(outcome));
        Ok(outcome)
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

    async fn live_computer_of_agent(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, PgComputerError> {
        PgComputerAgents::new(self.pool.clone())
            .live_computer_of_agent(agent)
            .await
    }
}

/// The harness listings mark an agent teammate's computer by its agent.
impl harnesses_core::ports::ComputerTeamAgents for PgComputerAgents {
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
        use harnesses_core::ports::ComputerTeamAgents;
        // A converted reservation is deleted with the insert, so the two
        // tables never both hold `computer`.
        Ok(self.team_agents_of(&[computer]).await?.remove(&computer))
    }

    #[tracing::instrument(skip(self, agent), err)]
    async fn computer_for_agent(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, PgComputerError> {
        // A purchase still confirming counts: its id is the future computer's.
        let id = sqlx::query_scalar!(
            r#"
            SELECT id AS "id!" FROM hosted_runtime WHERE team_id = $1 AND agent_user_id = $2
            UNION ALL
            SELECT id AS "id!" FROM computer_reservation WHERE team_id = $1 AND agent_user_id = $2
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
    async fn live_computer_of_agent(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, PgComputerError> {
        Self::live_computer_of_agent_in(&self.pool, agent).await
    }
}
