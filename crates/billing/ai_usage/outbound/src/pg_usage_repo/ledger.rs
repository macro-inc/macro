//! Single-pass, index-backed, keyset-paginated ledger queries for a single user.
//!
//! Each query scans one dedicated composite keyset index ordered by
//! `(created_at DESC, id DESC)` — `ai_usage_user_created_id_idx`,
//! `ai_usage_counted_user_created_id_idx`,
//! `ai_usage_user_session_created_id_idx`, or
//! `ai_usage_counted_user_session_created_id_idx` — using PostgreSQL row-value
//! keyset comparison `(created_at, id) < ($before_at, $before_id)` so page work
//! stays bounded at `LIMIT` even under timestamp tie groups, absent sessions,
//! uncounted sessions, or generic prepared-statement plans.

use super::{UsageColumns, db_error, parse_usage};
use ai_usage_core::{
    AiFeature, LEDGER_MIN_CREATED_AT, Result, UsageError, UsageLedgerEntry, UsageLedgerParams,
};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use sqlx::PgPool;

/// Exclusive upper-bound sentinel (`10000-01-01T00:00:00Z`) used when a ledger
/// query omits `until`, so PostgreSQL keeps `created_at` in the index condition
/// under generic prepared-statement plans while still including rows at
/// [`ai_usage_core::LEDGER_MAX_CREATED_AT`] (`9999-12-31T23:59:59.999999Z`).
const LEDGER_EXCLUSIVE_MAX_CREATED_AT: DateTime<Utc> =
    match DateTime::from_timestamp(253_402_300_800, 0) {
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

        let agent_user_id =
            self.agent_user_id
                .and_then(|raw| match MacroUserIdStr::try_from(raw) {
                    Ok(id) => Some(id),
                    Err(error) => {
                        tracing::warn!(
                            row_id = %self.id,
                            error = ?error,
                            "ignoring malformed agent_user_id in ai_usage ledger row"
                        );
                        None
                    }
                });

        let routine_step = self
            .routine_step
            .and_then(|step| match u16::try_from(step) {
                Ok(step) => Some(step),
                Err(_) => {
                    tracing::warn!(
                        row_id = %self.id,
                        routine_step = step,
                        "ignoring invalid negative routine_step in ai_usage ledger row"
                    );
                    None
                }
            });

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
            routine_id: self.routine_id,
            routine_root_id: self.routine_root_id,
            routine_run_id: self.routine_run_id,
            routine_step,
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
    let until = params.until.unwrap_or(LEDGER_EXCLUSIVE_MAX_CREATED_AT);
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
    // Every ledger query has an exact composite keyset index ordered by
    // (created_at DESC, id DESC). Penalizing sort, incremental sort, and bitmap
    // scans locally forces PG14 onto the dedicated ordered keyset index across
    // both random_page_cost=1.1 and 4.0, fresh and stale stats, and custom and
    // generic plans (even while the legacy 2-column prefix indexes remain in
    // place during rolling deploy).
    sqlx::query!("SET LOCAL enable_incremental_sort = off")
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    sqlx::query!("SET LOCAL enable_bitmapscan = off")
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    sqlx::query!("SET LOCAL enable_sort = off")
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;

    let rows = match (params.agent_session_id, params.counted_only, params.cursor) {
        (None, false, None) => sqlx::query_as!(
            LedgerRow,
            r#"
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
                  AND created_at >= $2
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
                  AND created_at >= $2
                  AND created_at < $3
                  AND (created_at, id) < ($4, $5)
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
                  AND created_at >= $2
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
                  AND created_at >= $2
                  AND created_at < $3
                  AND (created_at, id) < ($4, $5)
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
                  AND agent_session_id = $2
                  AND created_at >= $3
                  AND created_at < $4
                ORDER BY created_at DESC, id DESC
                LIMIT $5
                "#,
            user_id,
            session_id,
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
                  AND agent_session_id = $2
                  AND created_at >= $3
                  AND created_at < $4
                  AND (created_at, id) < ($5, $6)
                ORDER BY created_at DESC, id DESC
                LIMIT $7
                "#,
            user_id,
            session_id,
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
                  AND agent_session_id = $2
                  AND count_usage = TRUE
                  AND created_at >= $3
                  AND created_at < $4
                ORDER BY created_at DESC, id DESC
                LIMIT $5
                "#,
            user_id,
            session_id,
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
                  AND agent_session_id = $2
                  AND count_usage = TRUE
                  AND created_at >= $3
                  AND created_at < $4
                  AND (created_at, id) < ($5, $6)
                ORDER BY created_at DESC, id DESC
                LIMIT $7
                "#,
            user_id,
            session_id,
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
