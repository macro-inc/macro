//! Reads prospectively counted AI usage from `ai_usage` at provider cost.

#[cfg(test)]
mod test;

use crate::domain::plan_change::{
    PlanChange, PlanUsageSegment, RecordedPlanChange, meter_plan_usage,
};
use crate::domain::{BillingError, BillingPeriod, PlanTier, Result, SeatUsage, UsageReader};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use std::collections::HashMap;

/// Counted rows recorded before a model had pricing carry a NULL total. Price
/// them at the Opus 5 rate rather than for free; `set_pricing` backfills them later.
///
/// These mirror the `claude-opus-5` row seeded into `ai_pricing` by
/// `20260724182218_seed_claude_opus_5_pricing.sql` ($5 in / $25 out per
/// million tokens) and its cache rates from
/// `20261005221204_ai_prompt_cache_pricing.sql` ($0.50 read / $6.25 write),
/// the dearest model the picker offered when the fallback was chosen. Keep
/// them in step with those seeds.
const FALLBACK_PRICE_PER_MILLION_IN: f64 = 5.0;
const FALLBACK_PRICE_PER_MILLION_OUT: f64 = 25.0;
const FALLBACK_PRICE_PER_MILLION_CACHE_READ: f64 = 0.5;
const FALLBACK_PRICE_PER_MILLION_CACHE_WRITE: f64 = 6.25;

/// Postgres-backed [`UsageReader`] over the `ai_usage` table.
#[derive(Clone)]
pub struct PgUsageReader {
    pool: PgPool,
}

impl PgUsageReader {
    /// Create a reader over a connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Each agent teammate's actual spend in `period`: every one of its calls,
    /// counted against an allowance or not (`count_usage` says only that), in
    /// cents at API prices, priced as [`UsageReader::usage_cost_cents_by_user`]
    /// prices it. An agent's calls are its creator's usage (`user_id`) kept
    /// per agent (`agent_user_id`); calls recorded before that are its own
    /// (`user_id` is the agent, `agent_user_id` empty) and count too. Agents
    /// with no spend are left out. Its caller is the teammate spending cap
    /// (`teammate_billing`, PR #12870, which merges after this one): a limit
    /// holds on what the teammate spent, even where usage is not counted.
    pub async fn spend_cents_by_agent(
        &self,
        agents: &[MacroUserIdStr<'static>],
        period: BillingPeriod,
    ) -> Result<Vec<(MacroUserIdStr<'static>, i64)>> {
        if agents.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = agents.iter().map(|a| a.as_ref().to_string()).collect();
        let rows = sqlx::query!(
            r#"
            WITH calls AS (
                SELECT agent_user_id AS agent, total, input_tokens, output_tokens,
                       cache_read_input_tokens, cache_write_input_tokens
                FROM ai_usage
                WHERE agent_user_id = ANY($1)
                  AND created_at >= $2 AND created_at < $3
                UNION ALL
                SELECT user_id AS agent, total, input_tokens, output_tokens,
                       cache_read_input_tokens, cache_write_input_tokens
                FROM ai_usage
                WHERE user_id = ANY($1) AND agent_user_id IS NULL
                  AND created_at >= $2 AND created_at < $3
            )
            SELECT agent AS "agent_user_id!",
                   COALESCE(SUM(COALESCE(
                       total::float8,
                       input_tokens::float8 / 1000000.0 * $4
                           + output_tokens::float8 / 1000000.0 * $5
                           + cache_read_input_tokens::float8 / 1000000.0 * $6
                           + cache_write_input_tokens::float8 / 1000000.0 * $7
                   )), 0)::float8 AS "usd!"
            FROM calls
            GROUP BY agent
            "#,
            &ids,
            period.start,
            period.end,
            FALLBACK_PRICE_PER_MILLION_IN,
            FALLBACK_PRICE_PER_MILLION_OUT,
            FALLBACK_PRICE_PER_MILLION_CACHE_READ,
            FALLBACK_PRICE_PER_MILLION_CACHE_WRITE,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| BillingError::Storage(e.into()))?;
        rows.into_iter()
            .map(|row| {
                let agent = MacroUserIdStr::try_from(row.agent_user_id)
                    .map_err(|e| BillingError::Storage(e.into()))?;
                Ok((agent, crate::domain::pricing::cost_cents(row.usd)))
            })
            .filter(|row| !matches!(row, Ok((_, 0))))
            .collect()
    }
}

impl UsageReader for PgUsageReader {
    async fn usage_cost_cents_by_user(
        &self,
        users: &[MacroUserIdStr<'static>],
        period: BillingPeriod,
    ) -> Result<Vec<SeatUsage>> {
        if users.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = users.iter().map(|u| u.as_ref().to_string()).collect();
        // One statement gives history and usage the same database snapshot,
        // even when a webhook records another transition during this read.
        let rows = sqlx::query_file!(
            "src/outbound/pg_usage_reader/usage.sql",
            &ids,
            period.start,
            period.end,
            FALLBACK_PRICE_PER_MILLION_IN,
            FALLBACK_PRICE_PER_MILLION_OUT,
            FALLBACK_PRICE_PER_MILLION_CACHE_READ,
            FALLBACK_PRICE_PER_MILLION_CACHE_WRITE,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| BillingError::Storage(e.into()))?;
        let mut changes: HashMap<String, Vec<RecordedPlanChange>> = HashMap::new();
        let mut segments: HashMap<String, (bool, Vec<PlanUsageSegment>)> = HashMap::new();
        for row in rows {
            match (
                row.is_plan_change,
                row.previous_plan,
                row.new_plan,
                row.usd,
                row.public_funding,
            ) {
                (true, Some(from), Some(to), None, None) => {
                    changes
                        .entry(row.user_id)
                        .or_default()
                        .push(RecordedPlanChange {
                            change: PlanChange {
                                from: parse_plan(&from)?,
                                to: parse_plan(&to)?,
                                at: row.start,
                                period,
                            },
                            previous_included_cents: row.previous_included_cost_cents,
                            new_included_cents: row.new_included_cost_cents,
                        });
                }
                (false, None, None, Some(usd), Some(public)) => {
                    segments
                        .entry(row.user_id)
                        .or_insert_with(|| (public, Vec::new()))
                        .1
                        .push(PlanUsageSegment {
                            start: row.start,
                            usd,
                        });
                }
                _ => {
                    return Err(BillingError::Storage(anyhow::anyhow!(
                        "invalid plan usage row"
                    )));
                }
            }
        }
        let mut result = Vec::new();
        for (id, (public, segments)) in segments {
            let history = changes.get(&id).map(Vec::as_slice).unwrap_or_default();
            let usage = meter_plan_usage(history, &segments, public);
            if usage.used_cents == 0 && usage.chargeable_cents == 0 {
                continue;
            }
            result.push(SeatUsage {
                user: MacroUserIdStr::try_from(id).map_err(|e| BillingError::Storage(e.into()))?,
                used_cents: usage.used_cents,
                chargeable_cost_cents: (!history.is_empty()).then_some(usage.chargeable_cents),
            });
        }
        Ok(result)
    }
}

fn parse_plan(plan: &str) -> Result<PlanTier> {
    match plan {
        "free" => Ok(PlanTier::Free),
        "premium" => Ok(PlanTier::Premium),
        "business" => Ok(PlanTier::Business),
        "max" => Ok(PlanTier::Max),
        _ => Err(BillingError::Storage(anyhow::anyhow!(
            "invalid recorded plan"
        ))),
    }
}
