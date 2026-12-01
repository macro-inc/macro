//! PostgreSQL running slots for the fan-out cap.

use agent_session::domain::{error::Result, model::AgentSessionId};
use anyhow::Context as _;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

use crate::domain::fanout::{FanoutSlots, MaxLiveFanout, SlotClaim};

#[cfg(test)]
mod test;

/// How long a claimed slot counts as running though its session's turn
/// state does not say a turn is under way. The state is projected from the
/// session log once the prompt is handed over, which for a new session
/// comes after its sandbox starts, so this outlasts a cold start. Past it,
/// a slot whose session shows no turn is taken as abandoned, for example by
/// a replica that stopped mid-dispatch, and stops counting.
const CLAIM_GRACE_SECONDS: f64 = 300.0;

/// Slots in `agent_session_fanout_slot`. A claimed slot counts until its
/// session releases it, which it does when its queue empties; past the
/// grace, only while its turn is under way. Claims for one person are
/// serialized by an advisory lock on that person, so concurrent claims on
/// any replica see each other.
pub struct PgFanoutSlots {
    pool: PgPool,
    max_live: MaxLiveFanout,
}

impl PgFanoutSlots {
    /// Slots held to `max_live` per person.
    pub fn new(pool: PgPool, max_live: MaxLiveFanout) -> Self {
        Self { pool, max_live }
    }
}

#[async_trait::async_trait]
impl FanoutSlots for PgFanoutSlots {
    #[tracing::instrument(err, skip(self, user))]
    async fn claim(
        &self,
        user: &MacroUserIdStr<'static>,
        session: AgentSessionId,
    ) -> Result<SlotClaim> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .context("failed to begin a fan-out slot claim")?;
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended('agent_session_fanout_slot:' || $1, 0))",
            user.as_ref(),
        )
        .execute(&mut *transaction)
        .await
        .context("failed to lock the person's fan-out slots")?;

        // Running: a slot claimed within the grace, or whose session's turn
        // is under way. Ahead: sessions already waiting longer than this one, which a
        // free slot goes to first.
        let counts = sqlx::query!(
            r#"
            SELECT
                (
                    SELECT COUNT(*)
                    FROM agent_session_fanout_slot slot
                    JOIN agent_session session ON session.id = slot.session_id
                    WHERE slot.user_id = $1
                    AND slot.session_id <> $2
                    AND slot.claimed_at IS NOT NULL
                    AND (
                        session.turn_state IN ('starting', 'running', 'stopping')
                        OR slot.claimed_at > now() - make_interval(secs => $3)
                    )
                ) AS "running!",
                (
                    SELECT COUNT(*)
                    FROM agent_session_fanout_slot slot
                    JOIN agent_session session ON session.id = slot.session_id
                    WHERE slot.user_id = $1
                    AND slot.session_id <> $2
                    AND slot.waiting_since IS NOT NULL
                    AND session.archived_by IS NULL
                    AND slot.waiting_since < COALESCE(
                        (SELECT mine.waiting_since FROM agent_session_fanout_slot mine
                         WHERE mine.session_id = $2),
                        now()
                    )
                ) AS "ahead!"
            "#,
            user.as_ref(),
            session.as_uuid(),
            CLAIM_GRACE_SECONDS,
        )
        .fetch_one(&mut *transaction)
        .await
        .context("failed to count the person's fan-out slots")?;

        let max_live = i64::from(self.max_live.get());
        let claim = if counts.running.saturating_add(counts.ahead) < max_live {
            sqlx::query!(
                r#"
                INSERT INTO agent_session_fanout_slot (session_id, user_id, claimed_at)
                VALUES ($1, $2, now())
                ON CONFLICT (session_id) DO UPDATE
                SET claimed_at = now(), waiting_since = NULL
                "#,
                session.as_uuid(),
                user.as_ref(),
            )
            .execute(&mut *transaction)
            .await
            .context("failed to claim a fan-out slot")?;
            SlotClaim::Running
        } else {
            sqlx::query!(
                r#"
                INSERT INTO agent_session_fanout_slot (session_id, user_id, waiting_since)
                VALUES ($1, $2, now())
                ON CONFLICT (session_id) DO UPDATE
                SET claimed_at = NULL,
                    waiting_since = COALESCE(agent_session_fanout_slot.waiting_since, now())
                "#,
                session.as_uuid(),
                user.as_ref(),
            )
            .execute(&mut *transaction)
            .await
            .context("failed to wait for a fan-out slot")?;
            SlotClaim::Waiting {
                ahead: u32::try_from(counts.ahead).unwrap_or(u32::MAX),
            }
        };
        transaction
            .commit()
            .await
            .context("failed to commit a fan-out slot claim")?;
        Ok(claim)
    }

    #[tracing::instrument(err, skip(self))]
    async fn release(&self, session: AgentSessionId) -> Result<()> {
        sqlx::query!(
            r#"
            UPDATE agent_session_fanout_slot SET claimed_at = NULL, waiting_since = NULL
            WHERE session_id = $1 AND (claimed_at IS NOT NULL OR waiting_since IS NOT NULL)
            "#,
            session.as_uuid(),
        )
        .execute(&self.pool)
        .await
        .context("failed to release a fan-out slot")?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn give_back(&self, session: AgentSessionId) -> Result<()> {
        sqlx::query!(
            r#"
            UPDATE agent_session_fanout_slot SET claimed_at = NULL
            WHERE session_id = $1 AND claimed_at IS NOT NULL
            "#,
            session.as_uuid(),
        )
        .execute(&self.pool)
        .await
        .context("failed to give back a fan-out slot")?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self, user))]
    async fn waiting(
        &self,
        user: &MacroUserIdStr<'static>,
        limit: u16,
    ) -> Result<Vec<AgentSessionId>> {
        let sessions = sqlx::query_scalar!(
            r#"
            SELECT slot.session_id
            FROM agent_session_fanout_slot slot
            JOIN agent_session session ON session.id = slot.session_id
            WHERE slot.user_id = $1
            AND slot.waiting_since IS NOT NULL
            AND session.archived_by IS NULL
            ORDER BY slot.waiting_since, slot.session_id
            LIMIT $2
            "#,
            user.as_ref(),
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await
        .context("failed to read the person's fan-out line")?;
        Ok(sessions
            .into_iter()
            .map(AgentSessionId::new_from_uuid)
            .collect())
    }

    #[tracing::instrument(err, skip(self))]
    async fn waiting_users(&self, limit: u16) -> Result<Vec<MacroUserIdStr<'static>>> {
        let users = sqlx::query_scalar!(
            r#"
            SELECT slot.user_id AS "user_id!"
            FROM agent_session_fanout_slot slot
            JOIN agent_session session ON session.id = slot.session_id
            WHERE slot.waiting_since IS NOT NULL
            AND session.archived_by IS NULL
            GROUP BY slot.user_id
            ORDER BY MIN(slot.waiting_since)
            LIMIT $1
            "#,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await
        .context("failed to read who waits for fan-out slots")?;
        Ok(users
            .into_iter()
            .filter_map(|user| MacroUserIdStr::try_from(user).ok())
            .collect())
    }

    fn max_live(&self) -> MaxLiveFanout {
        self.max_live
    }
}
