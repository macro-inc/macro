//! Postgres-backed storage adapter for AI usage and pricing.

mod ledger;
#[cfg(test)]
mod test;

use crate::usage_changes;
use ai_usage_core::{
    AiFeature, CompletionUsage, ModelPricing, Price, Result, Usage, UsageAmount, UsageApiParams,
    UsageError, UsageLedgerEntry, UsageLedgerParams, UsageRepo, normalize_model_id,
};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

pub(super) struct UsageColumns {
    pub model: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_input_tokens: i64,
    pub cache_write_input_tokens: i64,
    pub audio_seconds: Option<f64>,
    pub provider_credits: Option<i64>,
    pub price_per_million_in: Option<f32>,
    pub price_per_million_out: Option<f32>,
    pub price_per_million_cache_read: Option<f32>,
    pub price_per_million_cache_write: Option<f32>,
    pub price_per_audio_minute: Option<f32>,
    pub price_per_provider_credit: Option<f32>,
    pub total: Option<f32>,
    pub created_at: DateTime<Utc>,
}

pub(super) fn parse_usage(cols: UsageColumns) -> Result<Usage> {
    let price = match (
        cols.price_per_million_in,
        cols.price_per_million_out,
        cols.total,
    ) {
        (Some(per_in), Some(per_out), Some(total)) => Some(Price {
            pricing: match (cols.price_per_audio_minute, cols.price_per_provider_credit) {
                (_, Some(per_credit)) => ModelPricing::ProviderCredits { per_credit },
                (Some(per_minute), None) => ModelPricing::Audio { per_minute },
                (None, None) => ModelPricing::Tokens {
                    input: per_in,
                    output: per_out,
                    cache_read: cols.price_per_million_cache_read,
                    cache_write: cols.price_per_million_cache_write,
                },
            },
            total,
        }),
        _ => None,
    };

    let amount = match (cols.audio_seconds, cols.provider_credits) {
        (Some(seconds), _) => UsageAmount::Audio {
            duration: std::time::Duration::try_from_secs_f64(seconds)
                .map_err(|error| UsageError::Other(error.into()))?,
        },
        (None, Some(credits)) => UsageAmount::ProviderCredits {
            credits: credits.max(0) as u64,
        },
        (None, None) => UsageAmount::Tokens {
            input: cols.input_tokens.max(0) as u64,
            output: cols.output_tokens.max(0) as u64,
            cache_read: cols.cache_read_input_tokens.max(0) as u64,
            cache_write: cols.cache_write_input_tokens.max(0) as u64,
        },
    };

    Ok(Usage {
        amount,
        model: cols.model,
        price,
        created_at: cols.created_at,
    })
}

/// Postgres-backed [`UsageRepo`].
#[derive(Clone)]
pub struct PgUsageRepo {
    inner: PgPool,
}

impl PgUsageRepo {
    /// Create a repo over a connection pool.
    pub fn new(inner: PgPool) -> Self {
        PgUsageRepo { inner }
    }
}

impl UsageRepo for PgUsageRepo {
    async fn insert_usage(&self, usage: &CompletionUsage, count_usage: bool) -> Result<()> {
        let id = macro_uuid::generate_uuid_v7();
        let (
            input_tokens,
            output_tokens,
            cache_read_tokens,
            cache_write_tokens,
            audio_seconds,
            provider_credits,
        ) = match usage.cost.amount {
            UsageAmount::Tokens {
                input,
                output,
                cache_read,
                cache_write,
            } => (
                token_column(input),
                token_column(output),
                token_column(cache_read),
                token_column(cache_write),
                None,
                None,
            ),
            UsageAmount::Audio { duration } => (0, 0, 0, 0, Some(duration.as_secs_f64()), None),
            UsageAmount::ProviderCredits { credits } => {
                (0, 0, 0, 0, None, Some(token_column(credits)))
            }
        };
        let (
            per_in,
            per_out,
            per_cache_read,
            per_cache_write,
            per_audio_minute,
            per_provider_credit,
            total,
        ) = match usage.cost.price {
            Some(Price {
                pricing:
                    ModelPricing::Tokens {
                        input,
                        output,
                        cache_read,
                        cache_write,
                    },
                total,
            }) => (
                Some(input),
                Some(output),
                cache_read,
                cache_write,
                None,
                None,
                Some(total),
            ),
            Some(Price {
                pricing: ModelPricing::Audio { per_minute },
                total,
            }) => (
                Some(0.0),
                Some(0.0),
                None,
                None,
                Some(per_minute),
                None,
                Some(total),
            ),
            Some(Price {
                pricing: ModelPricing::ProviderCredits { per_credit },
                total,
            }) => (
                Some(0.0),
                Some(0.0),
                None,
                None,
                None,
                Some(per_credit),
                Some(total),
            ),
            None => (None, None, None, None, None, None, None),
        };

        sqlx::query!(
            r#"
            INSERT INTO ai_usage (
                id, feature, user_id, entity, model,
                input_tokens, output_tokens,
                cache_read_input_tokens, cache_write_input_tokens, audio_seconds,
                provider_credits,
                price_per_million_in, price_per_million_out,
                price_per_million_cache_read, price_per_million_cache_write,
                price_per_audio_minute, price_per_provider_credit, total,
                count_usage, agent_api_key_id, agent_session_id, agent_user_id,
                routine_id, routine_root_id, routine_run_id, routine_step
            )
            VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18,
                $19, $20, $21, $22, $23, $24, $25, $26
            )
            "#,
            id,
            usage.feature.to_string(),
            usage.user.as_ref(),
            usage.entity,
            usage.cost.model,
            input_tokens,
            output_tokens,
            cache_read_tokens,
            cache_write_tokens,
            audio_seconds,
            provider_credits,
            per_in,
            per_out,
            per_cache_read,
            per_cache_write,
            per_audio_minute,
            per_provider_credit,
            total,
            count_usage,
            usage.agent_api_key_id,
            usage.agent_session_id,
            usage.agent_user_id.as_ref().map(|agent| agent.as_ref()),
            usage.routine.map(|routine| routine.routine_id),
            usage.routine.map(|routine| routine.root_id),
            usage.routine.and_then(|routine| routine.run_id),
            usage
                .routine
                .and_then(|routine| routine.step)
                .map(i16::try_from)
                .transpose()
                .map_err(|error| UsageError::Other(error.into()))?,
        )
        .execute(&self.inner)
        .await
        .map_err(db_error)?;

        if count_usage {
            // The row committed. The announcement never fails or delays the
            // write: it is sent off this path, coalesced per seat.
            usage_changes::announce_counted(&self.inner, usage.user.clone());
        }

        Ok(())
    }

    async fn get_pricing(&self, model: &str) -> Result<Option<ModelPricing>> {
        let row = sqlx::query!(
            r#"
            SELECT
                price_per_million_in AS "price_per_million_in!",
                price_per_million_out AS "price_per_million_out!",
                price_per_million_cache_read,
                price_per_million_cache_write,
                price_per_audio_minute,
                price_per_provider_credit
            FROM ai_effective_pricing
            WHERE model = $1
            "#,
            normalize_model_id(model),
        )
        .fetch_optional(&self.inner)
        .await
        .map_err(db_error)?;

        Ok(row.map(
            |r| match (r.price_per_audio_minute, r.price_per_provider_credit) {
                (_, Some(per_credit)) => ModelPricing::ProviderCredits { per_credit },
                (Some(per_minute), None) => ModelPricing::Audio { per_minute },
                (None, None) => ModelPricing::Tokens {
                    input: r.price_per_million_in,
                    output: r.price_per_million_out,
                    cache_read: r.price_per_million_cache_read,
                    cache_write: r.price_per_million_cache_write,
                },
            },
        ))
    }

    async fn set_pricing(&self, model: &str, pricing: ModelPricing) -> Result<()> {
        let (
            per_in,
            per_out,
            per_cache_read,
            per_cache_write,
            per_audio_minute,
            per_provider_credit,
        ) = match pricing {
            ModelPricing::Tokens {
                input,
                output,
                cache_read,
                cache_write,
            } => (input, output, cache_read, cache_write, None, None),
            ModelPricing::Audio { per_minute } => (0.0, 0.0, None, None, Some(per_minute), None),
            ModelPricing::ProviderCredits { per_credit } => {
                (0.0, 0.0, None, None, None, Some(per_credit))
            }
        };
        let mut tx = self.inner.begin().await.map_err(db_error)?;

        sqlx::query!(
            r#"
            INSERT INTO ai_pricing (
                model, price_per_million_in, price_per_million_out,
                price_per_million_cache_read, price_per_million_cache_write,
                price_per_audio_minute, price_per_provider_credit
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (model) DO UPDATE
            SET price_per_million_in = EXCLUDED.price_per_million_in,
                price_per_million_out = EXCLUDED.price_per_million_out,
                price_per_million_cache_read = EXCLUDED.price_per_million_cache_read,
                price_per_million_cache_write = EXCLUDED.price_per_million_cache_write,
                price_per_audio_minute = EXCLUDED.price_per_audio_minute,
                price_per_provider_credit = EXCLUDED.price_per_provider_credit,
                updated_at = NOW()
            "#,
            model,
            per_in,
            per_out,
            per_cache_read,
            per_cache_write,
            per_audio_minute,
            per_provider_credit,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;

        // Recompute the price of every recorded row for this model, at its
        // discounted rates.
        sqlx::query!(
            r#"
            UPDATE ai_usage
            SET price_per_million_in = e.price_per_million_in,
                price_per_million_out = e.price_per_million_out,
                price_per_million_cache_read = e.price_per_million_cache_read,
                price_per_million_cache_write = e.price_per_million_cache_write,
                price_per_audio_minute = e.price_per_audio_minute,
                price_per_provider_credit = e.price_per_provider_credit,
                total = CASE
                    WHEN (ai_usage.audio_seconds IS NULL) <> (e.price_per_audio_minute IS NULL) THEN NULL
                    WHEN (ai_usage.provider_credits IS NULL) <> (e.price_per_provider_credit IS NULL) THEN NULL
                    WHEN ai_usage.cache_read_input_tokens > 0 AND e.price_per_million_cache_read IS NULL THEN NULL
                    WHEN ai_usage.cache_write_input_tokens > 0 AND e.price_per_million_cache_write IS NULL THEN NULL
                    ELSE (ai_usage.input_tokens::real / 1000000.0::real) * e.price_per_million_in
                      + (ai_usage.output_tokens::real / 1000000.0::real) * e.price_per_million_out
                      + (ai_usage.cache_read_input_tokens::real / 1000000.0::real) * COALESCE(e.price_per_million_cache_read, 0)
                      + (ai_usage.cache_write_input_tokens::real / 1000000.0::real) * COALESCE(e.price_per_million_cache_write, 0)
                      + (COALESCE(ai_usage.audio_seconds, 0) / 60.0 * COALESCE(e.price_per_audio_minute, 0))::real
                      + (COALESCE(ai_usage.provider_credits, 0)::double precision * COALESCE(e.price_per_provider_credit, 0))::real
                END
            FROM ai_effective_pricing e
            WHERE ai_usage.model = $1 AND e.model = $1
            "#,
            model,
        )
        .execute(&mut *tx)
        .await.map_err(db_error)?;

        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    async fn query_usage(&self, params: &UsageApiParams) -> Result<Vec<CompletionUsage>> {
        let users: Vec<String> = params
            .include_users
            .iter()
            .map(|u| u.as_ref().to_string())
            .collect();
        let features: Vec<String> = params.features.iter().map(|f| f.to_string()).collect();

        let rows = sqlx::query!(
            r#"
            SELECT
                feature,
                user_id,
                entity,
                agent_api_key_id,
                agent_session_id,
                agent_user_id,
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
            WHERE ($1::timestamptz IS NULL OR created_at >= $1)
              AND ($2::timestamptz IS NULL OR created_at < $2)
              AND (cardinality($3::text[]) = 0 OR user_id = ANY($3))
              AND (cardinality($4::text[]) = 0 OR feature = ANY($4))
            ORDER BY created_at DESC
            "#,
            params.from,
            params.until,
            &users,
            &features,
        )
        .fetch_all(&self.inner)
        .await
        .map_err(db_error)?;

        rows.into_iter()
            .map(|r| {
                let feature: AiFeature = r
                    .feature
                    .parse()
                    .map_err(|e| UsageError::Other(anyhow::anyhow!("invalid feature: {e}")))?;
                let user = MacroUserIdStr::try_from(r.user_id)
                    .map_err(|e| UsageError::Other(anyhow::anyhow!("invalid user id: {e}")))?;
                let cost = parse_usage(UsageColumns {
                    model: r.model,
                    input_tokens: r.input_tokens,
                    output_tokens: r.output_tokens,
                    cache_read_input_tokens: r.cache_read_input_tokens,
                    cache_write_input_tokens: r.cache_write_input_tokens,
                    audio_seconds: r.audio_seconds,
                    provider_credits: r.provider_credits,
                    price_per_million_in: r.price_per_million_in,
                    price_per_million_out: r.price_per_million_out,
                    price_per_million_cache_read: r.price_per_million_cache_read,
                    price_per_million_cache_write: r.price_per_million_cache_write,
                    price_per_audio_minute: r.price_per_audio_minute,
                    price_per_provider_credit: r.price_per_provider_credit,
                    total: r.total,
                    created_at: r.created_at,
                })?;

                Ok(CompletionUsage {
                    feature,
                    user,
                    entity: r.entity,
                    agent_api_key_id: r.agent_api_key_id,
                    agent_session_id: r.agent_session_id,
                    agent_user_id: r
                        .agent_user_id
                        .map(MacroUserIdStr::try_from)
                        .transpose()
                        .map_err(|e| UsageError::Other(anyhow::anyhow!("invalid agent id: {e}")))?,
                    // The admin report doesn't show it; routine usage is read
                    // by the routine's own queries.
                    routine: None,
                    cost,
                })
            })
            .collect()
    }

    async fn query_user_ledger(
        &self,
        user: &MacroUserIdStr<'_>,
        params: &UsageLedgerParams,
        fetch_limit: u32,
    ) -> Result<Vec<UsageLedgerEntry>> {
        ledger::query_user_ledger(&self.inner, user, params, fetch_limit).await
    }
}

/// Token and credit counts are `BIGINT`; a count past `i64::MAX` saturates.
fn token_column(tokens: u64) -> i64 {
    i64::try_from(tokens).unwrap_or(i64::MAX)
}

pub(super) fn db_error(e: sqlx::Error) -> UsageError {
    UsageError::Db(rootcause::report!(e).into_dynamic())
}
