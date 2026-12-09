//! Sums routines' `ai_usage` rows (`domain/usage.rs`). Every read runs in a
//! transaction under a statement timeout: its cost grows with the routine's
//! runs in the window.

#[cfg(test)]
mod test;

use std::str::FromStr;

use ai_billing_core::FALLBACK_TOKEN_PRICES;
use anyhow::{Context, Result, anyhow};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use sqlx::PgPool;

use scheduled_action_core::models::MAX_ACTIVE_SUB_ROUTINES;
use scheduled_action_core::ports::RoutineUsageRepo;
use scheduled_action_core::usage::{
    DayUsage, FINISHED_SUB_ROUTINE_RUNS, ListedRoutineUsage, ModelUsage, RoutineUsageRows,
    RoutineUsageTotal, RunTotal, RunUsageRow, StepUsage, UsageBudget, UsageSource, UsageTotals,
    UsageWindow,
};

pub struct PgRoutineUsage {
    pool: PgPool,
}

impl PgRoutineUsage {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// The summed fields every usage row carries.
macro_rules! totals {
    ($row:expr) => {
        UsageTotals {
            calls: $row.calls,
            cost_micros: $row.cost_micros,
            counted_cost_micros: $row.counted_cost_micros,
            own_key_cost_micros: $row.own_key_cost_micros,
            unpriced_calls: $row.unpriced_calls,
            input_tokens: $row.input_tokens,
            output_tokens: $row.output_tokens,
            cache_read_tokens: $row.cache_read_tokens,
            cache_write_tokens: $row.cache_write_tokens,
        }
    };
}

fn source(source: &str) -> Result<UsageSource> {
    UsageSource::from_str(source).map_err(|_| anyhow!("unknown usage source"))
}

/// A stored step index; one past `u16` (never written) reads as no step.
fn step(step: Option<i16>) -> Option<u16> {
    step.and_then(|step| u16::try_from(step).ok())
}

fn missing(field: &str) -> anyhow::Error {
    anyhow!("usage summary row without its {field}")
}

impl RoutineUsageRepo for PgRoutineUsage {
    #[tracing::instrument(name = "routine.usage.runs.read", err, skip_all, fields(runs = runs.len()))]
    async fn run_usage(
        &self,
        routine: Uuid,
        runs: &[Uuid],
        budget: i32,
    ) -> Result<Vec<RunUsageRow>> {
        let mut tx = self.pool.begin().await?;
        // A page of runs probes two indexes per run, each up to the budget.
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query_file!(
            "src/pg_routine_usage/run_usage.sql",
            routine,
            runs,
            FALLBACK_TOKEN_PRICES.input,
            FALLBACK_TOKEN_PRICES.output,
            FALLBACK_TOKEN_PRICES.cache_read,
            FALLBACK_TOKEN_PRICES.cache_write,
            budget,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        rows.into_iter()
            .map(|row| {
                Ok(RunUsageRow {
                    run_id: row.run_id,
                    source: source(&row.source)?,
                    totals: totals!(row),
                    feature: row.feature,
                    model: row.model,
                    step: step(row.step),
                    follow_up: row.follow_up,
                })
            })
            .collect()
    }

    #[tracing::instrument(name = "routine.usage.summary.read", err, skip_all)]
    async fn routine_usage(
        &self,
        routine: Uuid,
        window: UsageWindow,
        time_zone: chrono_tz::Tz,
        max_runs: usize,
        budget: UsageBudget,
    ) -> Result<RoutineUsageRows> {
        let max_runs = i64::try_from(max_runs).context("too many runs asked for")?;
        let mut tx = self.pool.begin().await?;
        // Bounded by the budget: a full one reads in well under a second.
        sqlx::query!("SET LOCAL statement_timeout = '12s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query_file!(
            "src/pg_routine_usage/routine_usage.sql",
            routine,
            window.from,
            window.to,
            time_zone.name(),
            FALLBACK_TOKEN_PRICES.input,
            FALLBACK_TOKEN_PRICES.output,
            FALLBACK_TOKEN_PRICES.cache_read,
            FALLBACK_TOKEN_PRICES.cache_write,
            max_runs,
            budget.calls,
            budget.runs,
            budget.finished_sub_routines,
            MAX_ACTIVE_SUB_ROUTINES,
            FINISHED_SUB_ROUTINE_RUNS,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        let mut usage = RoutineUsageRows::default();
        for row in rows {
            if row.from > window.from {
                usage.from = Some(row.from);
            }
            usage.partial = row.partial;
            let totals = totals!(row);
            match row.kind.as_str() {
                "window" => {}
                "routine" => usage.routines.push(RoutineUsageTotal {
                    routine_id: row.routine_id.ok_or_else(|| missing("routine"))?,
                    totals,
                }),
                "step" => usage.steps.push(StepUsage {
                    routine_id: row.routine_id.ok_or_else(|| missing("routine"))?,
                    source: source(row.source.as_deref().ok_or_else(|| missing("source"))?)?,
                    step: step(row.step),
                    runs: row.runs,
                    totals,
                }),
                "model" => usage.models.push(ModelUsage {
                    model: row.model.ok_or_else(|| missing("model"))?,
                    feature: row.feature.ok_or_else(|| missing("feature"))?,
                    totals,
                }),
                "day" => usage.days.push(DayUsage {
                    day: row.day.ok_or_else(|| missing("day"))?,
                    direct: row.direct.ok_or_else(|| missing("direct"))?,
                    source: source(row.source.as_deref().ok_or_else(|| missing("source"))?)?,
                    totals,
                }),
                "run" => usage.runs.push(RunTotal {
                    run_id: row.run_id.ok_or_else(|| missing("run"))?,
                    totals,
                }),
                _ => return Err(anyhow!("unknown usage summary row")),
            }
        }
        usage.routines.sort_by(|a, b| {
            b.totals
                .cost_micros
                .cmp(&a.totals.cost_micros)
                .then(a.routine_id.cmp(&b.routine_id))
        });
        usage.steps.sort_by(|a, b| {
            (
                a.routine_id != routine,
                a.step,
                a.source.as_ref(),
                a.routine_id,
            )
                .cmp(&(
                    b.routine_id != routine,
                    b.step,
                    b.source.as_ref(),
                    b.routine_id,
                ))
        });
        usage.models.sort_by(|a, b| {
            b.totals
                .cost_micros
                .cmp(&a.totals.cost_micros)
                .then_with(|| a.model.cmp(&b.model))
                .then_with(|| a.feature.cmp(&b.feature))
        });
        usage.days.sort_by(|a, b| {
            (a.day, !a.direct, a.source.as_ref()).cmp(&(b.day, !b.direct, b.source.as_ref()))
        });
        usage.runs.sort_by(|a, b| {
            b.totals
                .counted_cost_micros
                .cmp(&a.totals.counted_cost_micros)
                .then(b.totals.cost_micros.cmp(&a.totals.cost_micros))
                .then(a.run_id.cmp(&b.run_id))
        });
        Ok(usage)
    }

    #[tracing::instrument(
        name = "routine.usage.list.read",
        err,
        skip_all,
        fields(routines = routines.len())
    )]
    async fn routines_usage(
        &self,
        owner: &MacroUserIdStr<'_>,
        routines: &[Uuid],
        since: DateTime<Utc>,
        budget: UsageBudget,
    ) -> Result<Vec<ListedRoutineUsage>> {
        let mut tx = self.pool.begin().await?;
        // Bounded by the routines asked for and each one's budget.
        sqlx::query!("SET LOCAL statement_timeout = '12s'")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query_file!(
            "src/pg_routine_usage/routines_usage.sql",
            owner.as_ref(),
            routines,
            since,
            FALLBACK_TOKEN_PRICES.input,
            FALLBACK_TOKEN_PRICES.output,
            FALLBACK_TOKEN_PRICES.cache_read,
            FALLBACK_TOKEN_PRICES.cache_write,
            budget.calls,
            budget.runs,
            budget.finished_sub_routines,
            MAX_ACTIVE_SUB_ROUTINES,
            FINISHED_SUB_ROUTINE_RUNS,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rows
            .into_iter()
            .map(|row| ListedRoutineUsage {
                routine_id: row.routine_id,
                partial: row.partial,
                totals: totals!(row),
            })
            .collect())
    }
}
