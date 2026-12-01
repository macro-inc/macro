//! Billing's reads and keeps in Postgres: `teammate_price`,
//! `teammate_budget`, `teammate_billing_day`, and read-only sums over the
//! runtime entries (`time_entry`, `time_entry_runtime_user_date`), computers'
//! awake minutes (`hosted_runtime_awake_hour`), the teammate's team
//! (`team_agents`, `team_user`) and its brain usage (`ai_usage`).

#[cfg(test)]
mod test;

use std::str::FromStr;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use hosted_runtimes::domain::size::ComputerSize;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::{
    bills::DayReconciliation,
    models::WAKE_MAX,
    ports::BillingStore,
    pricing::{Budget, ComputerPrices, Price, Prices},
};

/// Postgres implementation of [`BillingStore`].
#[derive(Clone)]
pub struct PgBillingStore {
    pool: PgPool,
}

impl PgBillingStore {
    /// The store on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn day_start(day: NaiveDate) -> DateTime<Utc> {
    day.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc()
}

impl BillingStore for PgBillingStore {
    type Err = sqlx::Error;

    async fn team_of(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<Uuid>, Self::Err> {
        sqlx::query_scalar!(
            "SELECT team_id FROM team_agents WHERE user_id = $1",
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
    }

    async fn team_agents(
        &self,
        team_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        let ids = sqlx::query_scalar!(
            r#"
            SELECT user_id AS "user_id!" FROM team_agents WHERE team_id = $1
            UNION
            SELECT agent_user_id FROM teammate_wake
            WHERE team_id = $1 AND first_seen_at >= $2 AND first_seen_at < $3
            UNION
            SELECT computer.agent_user_id FROM hosted_runtime computer
            WHERE computer.team_id = $1 AND computer.agent_user_id IS NOT NULL
              AND EXISTS (
                  SELECT 1 FROM hosted_runtime_awake_hour awake
                  WHERE awake.computer_id = computer.id
                    AND awake.hour >= $2 AND awake.hour < $3
              )
            ORDER BY 1
            "#,
            team_id,
            day_start(from),
            day_start(to),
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

    #[tracing::instrument(name = "teammate.billing.prices", skip(self), err)]
    async fn prices(&self, team_id: Uuid, at: DateTime<Utc>) -> Result<Option<Prices>, Self::Err> {
        // Every price in effect for the team, the team's own first, then
        // one for a size before one for every size, then the latest.
        let rows = sqlx::query!(
            r#"
            SELECT kind::text AS "kind!", computer_size::text AS "size?",
                   rate_minor_per_hour, currency
            FROM teammate_price
            WHERE (team_id = $1 OR team_id IS NULL) AND effective_from <= $2
            ORDER BY (team_id IS NULL), (computer_size IS NULL), effective_from DESC
            "#,
            team_id,
            at,
        )
        .fetch_all(&self.pool)
        .await?;
        let price = |kind: &str, size: Option<ComputerSize>| {
            rows.iter()
                .find(|row| {
                    row.kind == kind
                        && row
                            .size
                            .as_deref()
                            .is_none_or(|of| size.is_some_and(|size| size.as_ref() == of))
                })
                .map(|row| Price {
                    rate_minor_per_hour: row.rate_minor_per_hour,
                    currency: row.currency.clone(),
                })
        };
        let computer = |size| price("computer", Some(size));
        Ok(
            match (
                price("agent", None),
                computer(ComputerSize::Standard),
                computer(ComputerSize::Large),
                computer(ComputerSize::Xl),
            ) {
                (Some(agent), Some(standard), Some(large), Some(xl)) => Some(Prices {
                    agent,
                    computer: ComputerPrices {
                        standard,
                        large,
                        xl,
                    },
                }),
                _ => None,
            },
        )
    }

    #[tracing::instrument(name = "teammate.billing.agent_minutes", skip(self, agent), err)]
    async fn agent_minutes(
        &self,
        agent: &MacroUserIdStr<'_>,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<(NaiveDate, i64)>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT entry_date, sum(minutes)::bigint AS "minutes!"
            FROM time_entry
            WHERE user_id = $1 AND source = 'runtime'
              AND entry_date >= $2 AND entry_date < $3
            GROUP BY entry_date
            ORDER BY entry_date
            "#,
            agent.as_ref(),
            from,
            to,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.entry_date, row.minutes))
            .collect())
    }

    #[tracing::instrument(name = "teammate.billing.computer_minutes", skip(self, agent), err)]
    async fn computer_minutes(
        &self,
        agent: &MacroUserIdStr<'_>,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<(NaiveDate, ComputerSize, i64)>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT (awake.hour AT TIME ZONE 'UTC')::date AS "day!",
                   computer.size::text AS "size!",
                   sum(bit_count(awake.minutes))::bigint AS "minutes!"
            FROM hosted_runtime_awake_hour awake
            JOIN hosted_runtime computer ON computer.id = awake.computer_id
            WHERE computer.agent_user_id = $1
              AND awake.hour >= $2 AND awake.hour < $3
            GROUP BY 1, 2
            ORDER BY 1, 2
            "#,
            agent.as_ref(),
            day_start(from),
            day_start(to),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                ComputerSize::from_str(&row.size)
                    .map(|size| (row.day, size, row.minutes))
                    .map_err(|error| sqlx::Error::Decode(Box::new(error)))
            })
            .collect()
    }

    async fn open_wake_seconds(
        &self,
        agent: &MacroUserIdStr<'_>,
        since: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<i64, Self::Err> {
        // What the server has seen of open wakes since `since` (first call
        // to latest, at most the wake cap), as a union so overlapping wakes
        // count once, plus settled time since then whose entries aren't
        // written yet.
        let open = sqlx::query!(
            r#"
            SELECT GREATEST(first_seen_at, $4) AS "from!",
                   LEAST(last_seen_at, $2, first_seen_at + $3::interval) AS "until!"
            FROM teammate_wake
            WHERE agent_user_id = $1 AND settled_at IS NULL
              AND LEAST(last_seen_at, $2, first_seen_at + $3::interval) > $4
            ORDER BY 1
            "#,
            agent.as_ref(),
            now,
            sqlx::postgres::types::PgInterval {
                months: 0,
                days: 0,
                microseconds: WAKE_MAX.num_microseconds().unwrap_or(i64::MAX),
            },
            since,
        )
        .fetch_all(&self.pool)
        .await?;
        let mut union = 0i64;
        let mut covered: Option<(DateTime<Utc>, DateTime<Utc>)> = None;
        for row in open {
            let (start, end) = (row.from, row.until.max(row.from));
            covered = match covered {
                Some((from, to)) if start <= to => Some((from, to.max(end))),
                Some((from, to)) => {
                    union += (to - from).num_seconds();
                    Some((start, end))
                }
                None => Some((start, end)),
            };
        }
        if let Some((from, to)) = covered {
            union += (to - from).num_seconds();
        }
        let unwritten = sqlx::query_scalar!(
            r#"
            SELECT COALESCE(sum(extract(epoch FROM ended_at - GREATEST(started_at, $2))), 0)::bigint AS "seconds!"
            FROM teammate_wake_segment
            WHERE agent_user_id = $1 AND logged_at IS NULL AND ended_at > $2
            "#,
            agent.as_ref(),
            since,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(union.max(0) + unwritten.max(0))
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
                        told_month = NULL,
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

    async fn mark_told(
        &self,
        agent: &MacroUserIdStr<'_>,
        month: NaiveDate,
    ) -> Result<bool, Self::Err> {
        let marked = sqlx::query!(
            r#"
            UPDATE teammate_budget SET told_month = $2
            WHERE agent_user_id = $1 AND told_month IS DISTINCT FROM $2
            "#,
            agent.as_ref(),
            month,
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(marked > 0)
    }

    #[tracing::instrument(name = "teammate.billing.agents_active_on", skip(self), err)]
    async fn agents_active_on(
        &self,
        day: NaiveDate,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        let from = day_start(day);
        let to = from + TimeDelta::days(1);
        let rows = sqlx::query_scalar!(
            r#"
            SELECT ta.user_id AS "user_id!"
            FROM team_agents ta
            WHERE EXISTS (
                SELECT 1 FROM teammate_wake_segment s
                WHERE s.agent_user_id = ta.user_id AND s.started_at >= $1 AND s.started_at < $2
            ) OR EXISTS (
                SELECT 1 FROM ai_usage u
                WHERE u.user_id = ta.user_id AND u.created_at >= $1 AND u.created_at < $2
                  AND u.feature = 'agent_session'
            )
            ORDER BY ta.user_id
            "#,
            from,
            to,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .filter_map(|raw| {
                MacroUserIdStr::parse_from_str(raw)
                    .ok()
                    .map(CowLike::into_owned)
            })
            .collect())
    }

    #[tracing::instrument(name = "teammate.billing.reconcile_day", skip(self, agent), err)]
    async fn reconcile_day(
        &self,
        agent: &MacroUserIdStr<'_>,
        day: NaiveDate,
    ) -> Result<DayReconciliation, Self::Err> {
        let from = day_start(day);
        let to = from + TimeDelta::days(1);
        let time = sqlx::query!(
            r#"
            SELECT COALESCE(sum(extract(epoch FROM s.ended_at - s.started_at)), 0)::bigint AS "segment_seconds!",
                   COALESCE(sum(GREATEST(1, floor((extract(epoch FROM s.ended_at - s.started_at) + 30) / 60))), 0)::bigint AS "expected!",
                   COALESCE(sum(te.minutes), 0)::bigint AS "entry_minutes!"
            FROM teammate_wake_segment s
            LEFT JOIN time_entry te ON te.id = s.entry_id
            WHERE s.agent_user_id = $1 AND s.started_at >= $2 AND s.started_at < $3
              AND s.logged_at IS NOT NULL
            "#,
            agent.as_ref(),
            from,
            to,
        )
        .fetch_one(&self.pool)
        .await?;
        let usage = sqlx::query!(
            r#"
            SELECT count(*) AS "rows!",
                   count(*) FILTER (WHERE NOT EXISTS (
                       SELECT 1 FROM teammate_wake w
                       WHERE w.id = u.entity AND w.agent_user_id = u.user_id
                   )) AS "unmatched!",
                   COALESCE(sum(u.total), 0)::float8 AS "cost!"
            FROM ai_usage u
            WHERE u.user_id = $1 AND u.created_at >= $2 AND u.created_at < $3
              AND u.feature = 'agent_session'
            "#,
            agent.as_ref(),
            from,
            to,
        )
        .fetch_one(&self.pool)
        .await?;
        let computer: i64 = self
            .computer_minutes(agent, day, day + TimeDelta::days(1))
            .await?
            .iter()
            .map(|(_, _, minutes)| minutes)
            .sum();
        let reconciled = DayReconciliation {
            day,
            segment_seconds: time.segment_seconds,
            expected_entry_minutes: time.expected,
            entry_minutes: time.entry_minutes,
            computer_minutes: computer,
            usage_rows: usage.rows,
            unmatched_usage_rows: usage.unmatched,
            model_cost: usage.cost,
        };
        sqlx::query!(
            r#"
            INSERT INTO teammate_billing_day
                (agent_user_id, day, segment_seconds, expected_entry_minutes, entry_minutes,
                 computer_minutes, usage_rows, unmatched_usage_rows, model_cost)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (agent_user_id, day) DO UPDATE
            SET segment_seconds = EXCLUDED.segment_seconds,
                expected_entry_minutes = EXCLUDED.expected_entry_minutes,
                entry_minutes = EXCLUDED.entry_minutes,
                computer_minutes = EXCLUDED.computer_minutes,
                usage_rows = EXCLUDED.usage_rows,
                unmatched_usage_rows = EXCLUDED.unmatched_usage_rows,
                model_cost = EXCLUDED.model_cost,
                computed_at = now()
            "#,
            agent.as_ref(),
            day,
            reconciled.segment_seconds,
            reconciled.expected_entry_minutes,
            reconciled.entry_minutes,
            reconciled.computer_minutes,
            reconciled.usage_rows,
            reconciled.unmatched_usage_rows,
            reconciled.model_cost,
        )
        .execute(&self.pool)
        .await?;
        Ok(reconciled)
    }
}
