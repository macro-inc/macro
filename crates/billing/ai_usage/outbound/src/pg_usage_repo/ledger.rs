//! Index-backed, keyset-paginated ledger queries for a single user.
//!
//! Each query first bounds the page's oldest `created_at` in a `MATERIALIZED`
//! `page_bounds` CTE ordered strictly by `created_at DESC LIMIT $limit` — matching
//! the existing `(user_id, created_at DESC)`, partial counted, and
//! `(agent_session_id, created_at)` indexes with no sort node. The outer query
//! then fetches rows from that timestamp upward and applies the deterministic
//! `(created_at DESC, id DESC)` tie-breaker over only that page-sized slice, so
//! Postgres never falls back to sorting a user's entire history when row
//! estimates are small or stale.

use super::{UsageColumns, db_error, parse_usage};
use ai_usage_core::{
    AiFeature, Result, RoutineUsage, UsageError, UsageLedgerEntry, UsageLedgerParams,
};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use sqlx::PgPool;

/// Concrete lower bound used when a ledger query omits `from` so Postgres keeps
/// `created_at` in the index condition under generic prepared-statement plans.
const LEDGER_MIN_CREATED_AT: DateTime<Utc> = DateTime::UNIX_EPOCH;

/// Concrete upper bound (`9999-12-31T23:59:59Z`) used when a ledger query omits
/// `until` so Postgres keeps `created_at` in the index condition under generic
/// prepared-statement plans.
const LEDGER_MAX_CREATED_AT: DateTime<Utc> = match DateTime::from_timestamp(253_402_300_799, 0) {
    Some(ts) => ts,
    None => unreachable!(),
};

struct LedgerRow {
    id: Uuid,
    feature: String,
    entity: Option<Uuid>,
    agent_api_key_id: Option<Uuid>,
    agent_session_id: Option<Uuid>,
    agent_user_id: Option<String>,
    routine_id: Option<Uuid>,
    routine_root_id: Option<Uuid>,
    routine_run_id: Option<Uuid>,
    routine_step: Option<i16>,
    count_usage: bool,
    model: String,
    input_tokens: i64,
    output_tokens: i64,
    cache_read_input_tokens: i64,
    cache_write_input_tokens: i64,
    audio_seconds: Option<f64>,
    provider_credits: Option<i64>,
    price_per_million_in: Option<f32>,
    price_per_million_out: Option<f32>,
    price_per_million_cache_read: Option<f32>,
    price_per_million_cache_write: Option<f32>,
    price_per_audio_minute: Option<f32>,
    price_per_provider_credit: Option<f32>,
    total: Option<f32>,
    created_at: DateTime<Utc>,
}

impl LedgerRow {
    fn into_entry(self) -> Result<UsageLedgerEntry> {
        let feature: AiFeature = self
            .feature
            .parse()
            .map_err(|e| UsageError::Other(anyhow::anyhow!("invalid feature: {e}")))?;

        let agent_user_id = self
            .agent_user_id
            .map(MacroUserIdStr::try_from)
            .transpose()
            .map_err(|e| UsageError::Other(anyhow::anyhow!("invalid agent id: {e}")))?;

        let routine = match (self.routine_id, self.routine_root_id) {
            (Some(routine_id), Some(root_id)) => {
                let step = self
                    .routine_step
                    .map(u16::try_from)
                    .transpose()
                    .map_err(|error| UsageError::Other(error.into()))?;
                Some(RoutineUsage {
                    routine_id,
                    root_id,
                    run_id: self.routine_run_id,
                    step,
                })
            }
            _ => None,
        };

        let cost = parse_usage(UsageColumns {
            model: self.model,
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            cache_read_input_tokens: self.cache_read_input_tokens,
            cache_write_input_tokens: self.cache_write_input_tokens,
            audio_seconds: self.audio_seconds,
            provider_credits: self.provider_credits,
            price_per_million_in: self.price_per_million_in,
            price_per_million_out: self.price_per_million_out,
            price_per_million_cache_read: self.price_per_million_cache_read,
            price_per_million_cache_write: self.price_per_million_cache_write,
            price_per_audio_minute: self.price_per_audio_minute,
            price_per_provider_credit: self.price_per_provider_credit,
            total: self.total,
            created_at: self.created_at,
        })?;

        Ok(UsageLedgerEntry {
            id: self.id,
            feature,
            entity: self.entity,
            agent_session_id: self.agent_session_id,
            agent_user_id,
            routine,
            count_usage: self.count_usage,
            paid_by_agent_api_key: self.agent_api_key_id.is_some(),
            cost,
        })
    }
}

pub(super) async fn query_user_ledger(
    pool: &PgPool,
    user: &MacroUserIdStr<'_>,
    params: &UsageLedgerParams,
    fetch_limit: u32,
) -> Result<Vec<UsageLedgerEntry>> {
    let user_id = user.as_ref();
    let from = params.from.unwrap_or(LEDGER_MIN_CREATED_AT);
    let until = params.until.unwrap_or(LEDGER_MAX_CREATED_AT);
    let limit = i64::from(fetch_limit);

    let mut tx = pool.begin().await.map_err(db_error)?;
    sqlx::query!("SET TRANSACTION READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    sqlx::query!("SET LOCAL statement_timeout = '15s'")
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;

    let rows = match (params.agent_session_id, params.counted_only, params.cursor) {
        (None, false, None) => sqlx::query_as!(
            LedgerRow,
            r#"
                WITH page_bounds AS MATERIALIZED (
                    SELECT created_at
                    FROM ai_usage
                    WHERE user_id = $1
                      AND created_at >= $2
                      AND created_at < $3
                    ORDER BY created_at DESC
                    LIMIT $4
                )
                SELECT
                    id,
                    feature,
                    entity,
                    agent_api_key_id,
                    agent_session_id,
                    agent_user_id,
                    routine_id,
                    routine_root_id,
                    routine_run_id,
                    routine_step,
                    count_usage,
                    model,
                    input_tokens,
                    output_tokens,
                    cache_read_input_tokens,
                    cache_write_input_tokens,
                    audio_seconds,
                    provider_credits,
                    price_per_million_in,
                    price_per_million_out,
                    price_per_million_cache_read,
                    price_per_million_cache_write,
                    price_per_audio_minute,
                    price_per_provider_credit,
                    total,
                    created_at
                FROM ai_usage
                WHERE user_id = $1
                  AND created_at >= (SELECT MIN(created_at) FROM page_bounds)
                  AND created_at < $3
                ORDER BY created_at DESC, id DESC
                LIMIT $4
                "#,
            user_id,
            from,
            until,
            limit,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?,
        (None, false, Some(cursor)) => sqlx::query_as!(
            LedgerRow,
            r#"
                WITH page_bounds AS MATERIALIZED (
                    SELECT created_at
                    FROM ai_usage
                    WHERE user_id = $1
                      AND created_at >= $2
                      AND created_at < $3
                      AND created_at <= $4
                      AND (created_at < $4 OR id < $5)
                    ORDER BY created_at DESC
                    LIMIT $6
                )
                SELECT
                    id,
                    feature,
                    entity,
                    agent_api_key_id,
                    agent_session_id,
                    agent_user_id,
                    routine_id,
                    routine_root_id,
                    routine_run_id,
                    routine_step,
                    count_usage,
                    model,
                    input_tokens,
                    output_tokens,
                    cache_read_input_tokens,
                    cache_write_input_tokens,
                    audio_seconds,
                    provider_credits,
                    price_per_million_in,
                    price_per_million_out,
                    price_per_million_cache_read,
                    price_per_million_cache_write,
                    price_per_audio_minute,
                    price_per_provider_credit,
                    total,
                    created_at
                FROM ai_usage
                WHERE user_id = $1
                  AND created_at >= (SELECT MIN(created_at) FROM page_bounds)
                  AND created_at < $3
                  AND created_at <= $4
                  AND (created_at < $4 OR id < $5)
                ORDER BY created_at DESC, id DESC
                LIMIT $6
                "#,
            user_id,
            from,
            until,
            cursor.created_at,
            cursor.id,
            limit,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?,
        (None, true, None) => sqlx::query_as!(
            LedgerRow,
            r#"
                WITH page_bounds AS MATERIALIZED (
                    SELECT created_at
                    FROM ai_usage
                    WHERE user_id = $1
                      AND count_usage = TRUE
                      AND created_at >= $2
                      AND created_at < $3
                    ORDER BY created_at DESC
                    LIMIT $4
                )
                SELECT
                    id,
                    feature,
                    entity,
                    agent_api_key_id,
                    agent_session_id,
                    agent_user_id,
                    routine_id,
                    routine_root_id,
                    routine_run_id,
                    routine_step,
                    count_usage,
                    model,
                    input_tokens,
                    output_tokens,
                    cache_read_input_tokens,
                    cache_write_input_tokens,
                    audio_seconds,
                    provider_credits,
                    price_per_million_in,
                    price_per_million_out,
                    price_per_million_cache_read,
                    price_per_million_cache_write,
                    price_per_audio_minute,
                    price_per_provider_credit,
                    total,
                    created_at
                FROM ai_usage
                WHERE user_id = $1
                  AND count_usage = TRUE
                  AND created_at >= (SELECT MIN(created_at) FROM page_bounds)
                  AND created_at < $3
                ORDER BY created_at DESC, id DESC
                LIMIT $4
                "#,
            user_id,
            from,
            until,
            limit,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?,
        (None, true, Some(cursor)) => sqlx::query_as!(
            LedgerRow,
            r#"
                WITH page_bounds AS MATERIALIZED (
                    SELECT created_at
                    FROM ai_usage
                    WHERE user_id = $1
                      AND count_usage = TRUE
                      AND created_at >= $2
                      AND created_at < $3
                      AND created_at <= $4
                      AND (created_at < $4 OR id < $5)
                    ORDER BY created_at DESC
                    LIMIT $6
                )
                SELECT
                    id,
                    feature,
                    entity,
                    agent_api_key_id,
                    agent_session_id,
                    agent_user_id,
                    routine_id,
                    routine_root_id,
                    routine_run_id,
                    routine_step,
                    count_usage,
                    model,
                    input_tokens,
                    output_tokens,
                    cache_read_input_tokens,
                    cache_write_input_tokens,
                    audio_seconds,
                    provider_credits,
                    price_per_million_in,
                    price_per_million_out,
                    price_per_million_cache_read,
                    price_per_million_cache_write,
                    price_per_audio_minute,
                    price_per_provider_credit,
                    total,
                    created_at
                FROM ai_usage
                WHERE user_id = $1
                  AND count_usage = TRUE
                  AND created_at >= (SELECT MIN(created_at) FROM page_bounds)
                  AND created_at < $3
                  AND created_at <= $4
                  AND (created_at < $4 OR id < $5)
                ORDER BY created_at DESC, id DESC
                LIMIT $6
                "#,
            user_id,
            from,
            until,
            cursor.created_at,
            cursor.id,
            limit,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?,
        (Some(session_id), false, None) => sqlx::query_as!(
            LedgerRow,
            r#"
                WITH page_bounds AS MATERIALIZED (
                    SELECT created_at
                    FROM ai_usage
                    WHERE agent_session_id = $1
                      AND user_id = $2
                      AND created_at >= $3
                      AND created_at < $4
                    ORDER BY created_at DESC
                    LIMIT $5
                )
                SELECT
                    id,
                    feature,
                    entity,
                    agent_api_key_id,
                    agent_session_id,
                    agent_user_id,
                    routine_id,
                    routine_root_id,
                    routine_run_id,
                    routine_step,
                    count_usage,
                    model,
                    input_tokens,
                    output_tokens,
                    cache_read_input_tokens,
                    cache_write_input_tokens,
                    audio_seconds,
                    provider_credits,
                    price_per_million_in,
                    price_per_million_out,
                    price_per_million_cache_read,
                    price_per_million_cache_write,
                    price_per_audio_minute,
                    price_per_provider_credit,
                    total,
                    created_at
                FROM ai_usage
                WHERE agent_session_id = $1
                  AND user_id = $2
                  AND created_at >= (SELECT MIN(created_at) FROM page_bounds)
                  AND created_at < $4
                ORDER BY created_at DESC, id DESC
                LIMIT $5
                "#,
            session_id,
            user_id,
            from,
            until,
            limit,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?,
        (Some(session_id), false, Some(cursor)) => sqlx::query_as!(
            LedgerRow,
            r#"
                WITH page_bounds AS MATERIALIZED (
                    SELECT created_at
                    FROM ai_usage
                    WHERE agent_session_id = $1
                      AND user_id = $2
                      AND created_at >= $3
                      AND created_at < $4
                      AND created_at <= $5
                      AND (created_at < $5 OR id < $6)
                    ORDER BY created_at DESC
                    LIMIT $7
                )
                SELECT
                    id,
                    feature,
                    entity,
                    agent_api_key_id,
                    agent_session_id,
                    agent_user_id,
                    routine_id,
                    routine_root_id,
                    routine_run_id,
                    routine_step,
                    count_usage,
                    model,
                    input_tokens,
                    output_tokens,
                    cache_read_input_tokens,
                    cache_write_input_tokens,
                    audio_seconds,
                    provider_credits,
                    price_per_million_in,
                    price_per_million_out,
                    price_per_million_cache_read,
                    price_per_million_cache_write,
                    price_per_audio_minute,
                    price_per_provider_credit,
                    total,
                    created_at
                FROM ai_usage
                WHERE agent_session_id = $1
                  AND user_id = $2
                  AND created_at >= (SELECT MIN(created_at) FROM page_bounds)
                  AND created_at < $4
                  AND created_at <= $5
                  AND (created_at < $5 OR id < $6)
                ORDER BY created_at DESC, id DESC
                LIMIT $7
                "#,
            session_id,
            user_id,
            from,
            until,
            cursor.created_at,
            cursor.id,
            limit,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?,
        (Some(session_id), true, None) => sqlx::query_as!(
            LedgerRow,
            r#"
                WITH page_bounds AS MATERIALIZED (
                    SELECT created_at
                    FROM ai_usage
                    WHERE agent_session_id = $1
                      AND user_id = $2
                      AND count_usage = TRUE
                      AND created_at >= $3
                      AND created_at < $4
                    ORDER BY created_at DESC
                    LIMIT $5
                )
                SELECT
                    id,
                    feature,
                    entity,
                    agent_api_key_id,
                    agent_session_id,
                    agent_user_id,
                    routine_id,
                    routine_root_id,
                    routine_run_id,
                    routine_step,
                    count_usage,
                    model,
                    input_tokens,
                    output_tokens,
                    cache_read_input_tokens,
                    cache_write_input_tokens,
                    audio_seconds,
                    provider_credits,
                    price_per_million_in,
                    price_per_million_out,
                    price_per_million_cache_read,
                    price_per_million_cache_write,
                    price_per_audio_minute,
                    price_per_provider_credit,
                    total,
                    created_at
                FROM ai_usage
                WHERE agent_session_id = $1
                  AND user_id = $2
                  AND count_usage = TRUE
                  AND created_at >= (SELECT MIN(created_at) FROM page_bounds)
                  AND created_at < $4
                ORDER BY created_at DESC, id DESC
                LIMIT $5
                "#,
            session_id,
            user_id,
            from,
            until,
            limit,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?,
        (Some(session_id), true, Some(cursor)) => sqlx::query_as!(
            LedgerRow,
            r#"
                WITH page_bounds AS MATERIALIZED (
                    SELECT created_at
                    FROM ai_usage
                    WHERE agent_session_id = $1
                      AND user_id = $2
                      AND count_usage = TRUE
                      AND created_at >= $3
                      AND created_at < $4
                      AND created_at <= $5
                      AND (created_at < $5 OR id < $6)
                    ORDER BY created_at DESC
                    LIMIT $7
                )
                SELECT
                    id,
                    feature,
                    entity,
                    agent_api_key_id,
                    agent_session_id,
                    agent_user_id,
                    routine_id,
                    routine_root_id,
                    routine_run_id,
                    routine_step,
                    count_usage,
                    model,
                    input_tokens,
                    output_tokens,
                    cache_read_input_tokens,
                    cache_write_input_tokens,
                    audio_seconds,
                    provider_credits,
                    price_per_million_in,
                    price_per_million_out,
                    price_per_million_cache_read,
                    price_per_million_cache_write,
                    price_per_audio_minute,
                    price_per_provider_credit,
                    total,
                    created_at
                FROM ai_usage
                WHERE agent_session_id = $1
                  AND user_id = $2
                  AND count_usage = TRUE
                  AND created_at >= (SELECT MIN(created_at) FROM page_bounds)
                  AND created_at < $4
                  AND created_at <= $5
                  AND (created_at < $5 OR id < $6)
                ORDER BY created_at DESC, id DESC
                LIMIT $7
                "#,
            session_id,
            user_id,
            from,
            until,
            cursor.created_at,
            cursor.id,
            limit,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?,
    };

    tx.commit().await.map_err(db_error)?;
    rows.into_iter().map(LedgerRow::into_entry).collect()
}
