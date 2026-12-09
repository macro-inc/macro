//! Credit pauses in Postgres: `teammate_credit_pause`.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;
use uuid::Uuid;

use teammate_billing_core::credits::{
    ClaimedWake, CreditDenial as DomainCreditDenial, CreditPause, CreditPauseStore,
    MAX_WAKE_ATTEMPTS, NewCreditPause, PayerPeriod, PayerPlan as DomainPayerPlan,
    RestoreReason as DomainRestoreReason, UsageRestored,
};

/// The `teammate_credit_denial` Postgres enum, as [`DomainCreditDenial`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "teammate_credit_denial", rename_all = "snake_case")]
enum CreditDenial {
    AllowanceExhausted,
    FreeAllowanceExhausted,
    OverageLimitReached,
    OveragePaymentFailed,
}

impl From<DomainCreditDenial> for CreditDenial {
    fn from(value: DomainCreditDenial) -> Self {
        match value {
            DomainCreditDenial::AllowanceExhausted => Self::AllowanceExhausted,
            DomainCreditDenial::FreeAllowanceExhausted => Self::FreeAllowanceExhausted,
            DomainCreditDenial::OverageLimitReached => Self::OverageLimitReached,
            DomainCreditDenial::OveragePaymentFailed => Self::OveragePaymentFailed,
        }
    }
}

impl From<CreditDenial> for DomainCreditDenial {
    fn from(value: CreditDenial) -> Self {
        match value {
            CreditDenial::AllowanceExhausted => Self::AllowanceExhausted,
            CreditDenial::FreeAllowanceExhausted => Self::FreeAllowanceExhausted,
            CreditDenial::OverageLimitReached => Self::OverageLimitReached,
            CreditDenial::OveragePaymentFailed => Self::OveragePaymentFailed,
        }
    }
}

/// The `teammate_payer_plan` Postgres enum, as [`DomainPayerPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "teammate_payer_plan", rename_all = "snake_case")]
enum PayerPlan {
    Free,
    Premium,
    Business,
    Max,
}

impl From<DomainPayerPlan> for PayerPlan {
    fn from(value: DomainPayerPlan) -> Self {
        match value {
            DomainPayerPlan::Free => Self::Free,
            DomainPayerPlan::Premium => Self::Premium,
            DomainPayerPlan::Business => Self::Business,
            DomainPayerPlan::Max => Self::Max,
        }
    }
}

impl From<PayerPlan> for DomainPayerPlan {
    fn from(value: PayerPlan) -> Self {
        match value {
            PayerPlan::Free => Self::Free,
            PayerPlan::Premium => Self::Premium,
            PayerPlan::Business => Self::Business,
            PayerPlan::Max => Self::Max,
        }
    }
}

/// The `usage_restore_reason` Postgres enum, as [`DomainRestoreReason`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "usage_restore_reason", rename_all = "snake_case")]
enum RestoreReason {
    CreditsAdded,
    AllowanceReset,
    MonthRolledOver,
}

impl From<DomainRestoreReason> for RestoreReason {
    fn from(value: DomainRestoreReason) -> Self {
        match value {
            DomainRestoreReason::CreditsAdded => Self::CreditsAdded,
            DomainRestoreReason::AllowanceReset => Self::AllowanceReset,
            DomainRestoreReason::MonthRolledOver => Self::MonthRolledOver,
        }
    }
}

impl From<RestoreReason> for DomainRestoreReason {
    fn from(value: RestoreReason) -> Self {
        match value {
            RestoreReason::CreditsAdded => Self::CreditsAdded,
            RestoreReason::AllowanceReset => Self::AllowanceReset,
            RestoreReason::MonthRolledOver => Self::MonthRolledOver,
        }
    }
}

/// Errors of the Postgres credit pause store.
#[derive(Debug, thiserror::Error)]
pub enum PgCreditPauseError {
    /// A query failed.
    #[error("credit pause query failed: {0}")]
    Database(#[from] sqlx::Error),
    /// A stored user id does not parse.
    #[error("a stored credit pause names no user id")]
    BadUserId,
}

/// Postgres implementation of [`CreditPauseStore`].
#[derive(Clone)]
pub struct PgCreditPauses {
    pool: PgPool,
}

impl PgCreditPauses {
    /// The store on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn user_id(id: &str) -> Result<MacroUserIdStr<'static>, PgCreditPauseError> {
    MacroUserIdStr::parse_from_str(id)
        .map(|id| id.into_owned())
        .map_err(|_| PgCreditPauseError::BadUserId)
}

impl CreditPauseStore for PgCreditPauses {
    type Err = PgCreditPauseError;

    #[tracing::instrument(name = "teammate.credits.pause_open", skip_all, err)]
    async fn open(&self, pause: &NewCreditPause) -> Result<bool, Self::Err> {
        // The partial unique index holds one open pause per teammate.
        let opened = sqlx::query_scalar!(
            r#"
            INSERT INTO teammate_credit_pause (id, agent_user_id, denial, paused_at)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (agent_user_id) WHERE restored_at IS NULL DO NOTHING
            RETURNING id
            "#,
            pause.id,
            pause.agent.as_ref(),
            CreditDenial::from(pause.denial) as CreditDenial,
            pause.paused_at,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(opened.is_some())
    }

    #[tracing::instrument(name = "teammate.credits.pause_period", skip_all, err)]
    async fn set_paused_period(&self, pause: Uuid, period: &PayerPeriod) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE teammate_credit_pause
            SET paused_plan = $2, paused_period_start = $3
            WHERE id = $1
            "#,
            pause,
            PayerPlan::from(period.plan) as PayerPlan,
            period.period_start,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(name = "teammate.credits.open_pauses", skip_all, err)]
    async fn open_pauses(&self) -> Result<Vec<CreditPause>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT id, agent_user_id, denial AS "denial: CreditDenial", paused_at,
                paused_plan AS "paused_plan: PayerPlan", paused_period_start
            FROM teammate_credit_pause
            WHERE restored_at IS NULL
            ORDER BY paused_at, id
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(CreditPause {
                    id: row.id,
                    agent: user_id(&row.agent_user_id)?,
                    denial: row.denial.into(),
                    paused_at: row.paused_at,
                    paused_period: match (row.paused_plan, row.paused_period_start) {
                        (Some(plan), Some(period_start)) => Some(PayerPeriod {
                            plan: plan.into(),
                            period_start,
                        }),
                        _ => None,
                    },
                })
            })
            .collect()
    }

    #[tracing::instrument(name = "teammate.credits.pause_close", skip_all, err)]
    async fn close(&self, pause: Uuid, restored: &UsageRestored) -> Result<bool, Self::Err> {
        // Only the close that finds it open changes it.
        let closed = sqlx::query!(
            r#"
            UPDATE teammate_credit_pause
            SET restored_id = $2, restored_at = $3, reason = $4, remaining_minor = $5
            WHERE id = $1 AND restored_at IS NULL
            "#,
            pause,
            restored.id,
            restored.restored_at,
            RestoreReason::from(restored.reason) as RestoreReason,
            restored.remaining_minor,
        )
        .execute(&self.pool)
        .await?;
        Ok(closed.rows_affected() == 1)
    }

    #[tracing::instrument(name = "teammate.credits.claim_wakes", skip_all, err)]
    async fn claim_wakes(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<ClaimedWake>, Self::Err> {
        // Due: never tried, or 2^attempts minutes since the last attempt.
        // Rows another replica is claiming are skipped, not waited on.
        let rows = sqlx::query!(
            r#"
            UPDATE teammate_credit_pause
            SET wake_attempts = wake_attempts + 1, last_wake_attempt_at = $1::timestamptz
            WHERE id IN (
                SELECT id FROM teammate_credit_pause
                WHERE restored_at IS NOT NULL
                    AND woken_at IS NULL
                    AND wake_attempts < $2
                    AND (
                        last_wake_attempt_at IS NULL
                        OR last_wake_attempt_at
                            <= $1::timestamptz - make_interval(mins => (1 << wake_attempts))
                    )
                ORDER BY last_wake_attempt_at NULLS FIRST
                LIMIT $3
                FOR UPDATE SKIP LOCKED
            )
            RETURNING id, agent_user_id, wake_attempts
            "#,
            now,
            MAX_WAKE_ATTEMPTS,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(ClaimedWake {
                    id: row.id,
                    agent: user_id(&row.agent_user_id)?,
                    attempts: row.wake_attempts,
                })
            })
            .collect()
    }

    #[tracing::instrument(name = "teammate.credits.woken", skip_all, err)]
    async fn woken(&self, pause: Uuid, at: DateTime<Utc>) -> Result<(), Self::Err> {
        sqlx::query!(
            "UPDATE teammate_credit_pause SET woken_at = $2 WHERE id = $1",
            pause,
            at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(name = "teammate.credits.restored", skip_all, err)]
    async fn restored(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<UsageRestored>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT restored_id AS "id!", restored_at AS "restored_at!: DateTime<Utc>",
                reason AS "reason!: RestoreReason", remaining_minor
            FROM teammate_credit_pause
            WHERE agent_user_id = $1
                AND restored_id IS NOT NULL
                AND ($2::uuid IS NULL OR restored_id > $2)
            ORDER BY restored_id
            LIMIT $3
            "#,
            agent.as_ref(),
            after,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| UsageRestored {
                id: row.id,
                restored_at: row.restored_at,
                reason: row.reason.into(),
                remaining_minor: row.remaining_minor,
            })
            .collect())
    }
}
