//! Spending limits in Postgres: `teammate_budget`, `teammate_team_budget` and
//! `teammate_budget_reached`, and read-only the teammate's team
//! (`team_agents`, `team_user`, `teammate_wake`).

#[cfg(test)]
mod test;

use chrono::{DateTime, NaiveDate, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{ports::SpendingStore, spending::Budget};

/// Postgres implementation of [`SpendingStore`].
#[derive(Clone)]
pub struct PgSpendingStore {
    pool: PgPool,
}

impl PgSpendingStore {
    /// The store on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl SpendingStore for PgSpendingStore {
    type Err = sqlx::Error;

    async fn team_of(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<Uuid>, Self::Err> {
        sqlx::query_scalar!(
            "SELECT team_id FROM team_agents WHERE user_id = $1",
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
    }

    async fn role_on(
        &self,
        person: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> Result<Option<String>, Self::Err> {
        sqlx::query_scalar!(
            r#"SELECT team_role::text AS "role!" FROM team_user WHERE user_id = $1 AND team_id = $2"#,
            person.as_ref(),
            team_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    #[tracing::instrument(name = "teammate.spending.team_agents", skip(self), err)]
    async fn team_agents(
        &self,
        team_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        let ids = sqlx::query_scalar!(
            r#"
            SELECT user_id AS "user_id!" FROM team_agents WHERE team_id = $1
            UNION
            SELECT agent_user_id FROM teammate_wake
            WHERE team_id = $1 AND first_seen_at < $3 AND last_seen_at >= $2
            ORDER BY 1
            "#,
            team_id,
            from,
            to,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(ids
            .iter()
            .filter_map(|id| {
                MacroUserIdStr::parse_from_str(id)
                    .ok()
                    .map(CowLike::into_owned)
            })
            .collect())
    }

    async fn budget(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<Budget>, Self::Err> {
        let row = sqlx::query!(
            "SELECT monthly_limit_minor, currency FROM teammate_budget WHERE agent_user_id = $1",
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| Budget {
            monthly_limit_minor: row.monthly_limit_minor,
            currency: row.currency,
        }))
    }

    async fn set_budget(
        &self,
        agent: &MacroUserIdStr<'_>,
        budget: Option<&Budget>,
    ) -> Result<(), Self::Err> {
        match budget {
            Some(budget) => {
                sqlx::query!(
                    r#"
                    INSERT INTO teammate_budget (agent_user_id, monthly_limit_minor, currency)
                    VALUES ($1, $2, $3)
                    ON CONFLICT (agent_user_id) DO UPDATE
                    SET monthly_limit_minor = EXCLUDED.monthly_limit_minor,
                        currency = EXCLUDED.currency,
                        updated_at = now()
                    "#,
                    agent.as_ref(),
                    budget.monthly_limit_minor,
                    budget.currency,
                )
                .execute(&self.pool)
                .await?;
            }
            None => {
                sqlx::query!(
                    "DELETE FROM teammate_budget WHERE agent_user_id = $1",
                    agent.as_ref(),
                )
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    async fn team_budget(&self, team_id: Uuid) -> Result<Option<Budget>, Self::Err> {
        let row = sqlx::query!(
            "SELECT monthly_limit_minor, currency FROM teammate_team_budget WHERE team_id = $1",
            team_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| Budget {
            monthly_limit_minor: row.monthly_limit_minor,
            currency: row.currency,
        }))
    }

    async fn set_team_budget(
        &self,
        team_id: Uuid,
        budget: Option<&Budget>,
    ) -> Result<(), Self::Err> {
        match budget {
            Some(budget) => {
                sqlx::query!(
                    r#"
                    INSERT INTO teammate_team_budget (team_id, monthly_limit_minor, currency)
                    VALUES ($1, $2, $3)
                    ON CONFLICT (team_id) DO UPDATE
                    SET monthly_limit_minor = EXCLUDED.monthly_limit_minor,
                        currency = EXCLUDED.currency,
                        updated_at = now()
                    "#,
                    team_id,
                    budget.monthly_limit_minor,
                    budget.currency,
                )
                .execute(&self.pool)
                .await?;
            }
            None => {
                sqlx::query!(
                    "DELETE FROM teammate_team_budget WHERE team_id = $1",
                    team_id,
                )
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    async fn mark_reached(
        &self,
        agent: &MacroUserIdStr<'_>,
        month: NaiveDate,
        at: DateTime<Utc>,
    ) -> Result<(DateTime<Utc>, bool), Self::Err> {
        // `xmax = 0` only on a row this statement inserted.
        let row = sqlx::query!(
            r#"
            INSERT INTO teammate_budget_reached (agent_user_id, month, reached_at)
            VALUES ($1, $2, $3)
            ON CONFLICT (agent_user_id, month)
            DO UPDATE SET reached_at = teammate_budget_reached.reached_at
            RETURNING reached_at, (xmax = 0) AS "inserted!"
            "#,
            agent.as_ref(),
            month,
            at,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok((row.reached_at, row.inserted))
    }

    async fn clear_reached(
        &self,
        agents: &[MacroUserIdStr<'_>],
        month: NaiveDate,
    ) -> Result<(), Self::Err> {
        let ids: Vec<String> = agents
            .iter()
            .map(|agent| agent.as_ref().to_string())
            .collect();
        sqlx::query!(
            "DELETE FROM teammate_budget_reached WHERE agent_user_id = ANY($1) AND month = $2",
            &ids,
            month,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
