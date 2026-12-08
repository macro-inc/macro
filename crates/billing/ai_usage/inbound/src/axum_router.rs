//! HTTP API for AI usage ledger queries and admin cost / model re-pricing.
//!
//! - `GET /ai-usage/ledger` is gated by `UserOrInternal`: it permits direct
//!   user sessions, user API keys, code-mode `ScopedMacroApiJwt`, agent
//!   teammates using their own user API key, explicit account-manager grants
//!   (matching `/ai-billing/summary`), and internal callers acting for a user,
//!   and strictly returns that user's own usage rows. Delegated bot and harness
//!   credentials are rejected with `403 Forbidden`; unauthenticated and
//!   identityless internal callers are rejected with `401 Unauthorized`.
//! - `/ai-cost/*` routes are restricted to Macro admins — callers whose user id
//!   resolves to an `@macro.com` email.

use super::models::{UsageLedgerEntry, UsageLedgerResponse, UsageSummary};
use ai_usage_core::{
    AiFeature, DEFAULT_LEDGER_LIMIT, ModelPricing, UsageApiParams, UsageError, UsageLedgerCursor,
    UsageLedgerParams, UsageService, is_valid_ledger_timestamp,
};
use axum::{
    Json, Router,
    extract::{FromRef, Query, State, rejection::QueryRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, SecondsFormat, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Deserializer, Serialize};
use std::{borrow::Cow, sync::Arc};
use utoipa::{IntoParams, ToSchema};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::UserOrInternal,
};

/// Request body for [`get_usage_handler`].
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct UsageRequest {
    /// Inclusive lower bound on `created_at`.
    pub from: Option<DateTime<Utc>>,
    /// Exclusive upper bound on `created_at`.
    pub until: Option<DateTime<Utc>>,
    /// If empty, include all users.
    #[serde(default)]
    pub include_users: Vec<String>,
    /// If empty, include all features.
    #[serde(default)]
    pub features: Vec<AiFeature>,
}

/// Request body for [`set_pricing_handler`].
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetPricingRequest {
    /// The model api id to (re)price.
    pub model: String,
    /// New price per million input tokens (USD). Required for token pricing.
    pub price_per_mil_in: Option<f32>,
    /// New price per million output tokens (USD). Required for token pricing.
    pub price_per_mil_out: Option<f32>,
    /// Price per million cache-read input tokens (USD). Omit it when the model
    /// has no published rate: calls that report cache reads then stay unpriced.
    pub price_per_mil_cache_read: Option<f32>,
    /// Price per million cache-write input tokens (USD). Omit it when the model
    /// has no published rate: calls that report cache writes then stay unpriced.
    pub price_per_mil_cache_write: Option<f32>,
    /// Price per minute of audio (USD), or null for token-only pricing.
    pub price_per_audio_minute: Option<f32>,
    /// Price per vendor credit (USD), or null unless the model bills in credits.
    pub price_per_provider_credit: Option<f32>,
}

impl SetPricingRequest {
    fn pricing(&self) -> Result<ModelPricing, &'static str> {
        let cache_read = self.price_per_mil_cache_read;
        let cache_write = self.price_per_mil_cache_write;
        let no_token_rates = self.price_per_mil_in.is_none_or(|price| price == 0.0)
            && self.price_per_mil_out.is_none_or(|price| price == 0.0)
            && cache_read.is_none()
            && cache_write.is_none();

        match (
            self.price_per_mil_in,
            self.price_per_mil_out,
            self.price_per_audio_minute,
            self.price_per_provider_credit,
        ) {
            (_, _, Some(per_minute), None) if no_token_rates => {
                Ok(ModelPricing::Audio { per_minute })
            }
            (_, _, None, Some(per_credit)) if no_token_rates => {
                Ok(ModelPricing::ProviderCredits { per_credit })
            }
            (Some(input), Some(output), None, None) => Ok(ModelPricing::Tokens {
                input,
                output,
                cache_read,
                cache_write,
            }),
            (_, _, Some(_), _) | (_, _, _, Some(_)) => {
                Err("choose token, audio, or credit pricing")
            }
            _ => Err("provide both token prices, an audio price, or a credit price"),
        }
    }
}

/// Error response body.
#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    /// Human-readable error description.
    pub error: String,
}

/// Router state containing the usage service and the authorization state used
/// to authenticate callers.
pub struct AiUsageRouterState<T, Auth> {
    /// The usage service implementation.
    pub service: Arc<T>,
    /// The authorization state used by the request extractors.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

// Manual Clone impl so T doesn't need to be Clone (it's behind Arc).
impl<T, Auth> Clone for AiUsageRouterState<T, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<T, Auth> FromRef<AiUsageRouterState<T, Auth>> for Arc<T> {
    fn from_ref(state: &AiUsageRouterState<T, Auth>) -> Self {
        state.service.clone()
    }
}

impl<T, Auth> FromRef<AiUsageRouterState<T, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &AiUsageRouterState<T, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Query parameters for [`list_usage_ledger_handler`].
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UsageLedgerQuery {
    /// Inclusive lower bound on `created_at` (microsecond-aligned RFC 3339 UTC, `1970-01-01T00:00:00Z..=9999-12-31T23:59:59.999999Z`).
    #[serde(default, deserialize_with = "deserialize_optional_micros_rfc3339")]
    pub from: Option<DateTime<Utc>>,
    /// Exclusive upper bound on `created_at` (microsecond-aligned RFC 3339 UTC, `1970-01-01T00:00:00Z..=9999-12-31T23:59:59.999999Z`).
    #[serde(default, deserialize_with = "deserialize_optional_micros_rfc3339")]
    pub until: Option<DateTime<Utc>>,
    /// Optional filter to caller's usage rows attributed to one agent session.
    pub agent_session_id: Option<Uuid>,
    /// When true, return only rows counted toward quota (`count_usage = true`).
    pub counted_only: Option<bool>,
    /// Opaque cursor returned by a previous page.
    pub cursor: Option<String>,
    /// Page size (`1..=500`, default `100`).
    #[param(minimum = 1, maximum = 500, default = 100)]
    pub limit: Option<u32>,
}

/// Parse an RFC 3339 timestamp while rejecting any nonzero sub-microsecond
/// fractional digit (including digits past the 9th decimal place that Chrono
/// would otherwise truncate), leap seconds, and timestamps outside the
/// supported ledger UTC range.
fn parse_micros_rfc3339(raw: &str) -> Result<DateTime<Utc>, &'static str> {
    if let Some((_, after_dot)) = raw.split_once('.') {
        let frac = after_dot
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap_or("");
        if frac.len() > 6 && frac.as_bytes()[6..].iter().any(|&b| b != b'0') {
            return Err("timestamps must be microsecond-aligned UTC without leap seconds");
        }
    }
    let dt = DateTime::parse_from_rfc3339(raw)
        .map_err(|_| "invalid RFC 3339 timestamp")?
        .with_timezone(&Utc);
    if !is_valid_ledger_timestamp(dt) {
        return Err(
            "timestamps must be microsecond-aligned UTC between 1970-01-01T00:00:00Z and 9999-12-31T23:59:59.999999Z",
        );
    }
    Ok(dt)
}

fn deserialize_optional_micros_rfc3339<'de, D>(
    deserializer: D,
) -> Result<Option<DateTime<Utc>>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    raw.map(|s| parse_micros_rfc3339(&s).map_err(serde::de::Error::custom))
        .transpose()
}

fn encode_ledger_cursor(cursor: UsageLedgerCursor) -> String {
    let raw = format!(
        "{}|{}",
        cursor
            .created_at
            .to_rfc3339_opts(SecondsFormat::Micros, true),
        cursor.id
    );
    URL_SAFE_NO_PAD.encode(raw)
}

fn decode_ledger_cursor(cursor: &str) -> Result<UsageLedgerCursor, &'static str> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor)
        .map_err(|_| "invalid ledger cursor")?;
    let raw = std::str::from_utf8(&bytes).map_err(|_| "invalid ledger cursor")?;
    let (timestamp, id) = raw.split_once('|').ok_or("invalid ledger cursor")?;
    let created_at = parse_micros_rfc3339(timestamp).map_err(|_| "invalid ledger cursor")?;
    let id = Uuid::parse_str(id).map_err(|_| "invalid ledger cursor")?;
    Ok(UsageLedgerCursor { created_at, id })
}

/// Build the AI usage and admin AI-cost router.
pub fn ai_usage_router<T, Auth, S>(state: AiUsageRouterState<T, Auth>) -> Router<S>
where
    T: UsageService,
    Auth: MacroAuthorizationService,
    S: Send + Sync + Clone + 'static,
{
    Router::new()
        .route("/ai-cost/usage", post(get_usage_handler::<T, Auth>))
        .route("/ai-cost/pricing", post(set_pricing_handler::<T, Auth>))
        .route(
            "/ai-usage/ledger",
            get(list_usage_ledger_handler::<T, Auth>),
        )
        .with_state(state)
}

fn error_response(error: UsageError, context: &str) -> Response {
    let (status, message) = match error {
        UsageError::Forbidden => (StatusCode::FORBIDDEN, "admin access required"),
        UsageError::InvalidPricing => (
            StatusCode::BAD_REQUEST,
            "prices must be finite and non-negative",
        ),
        UsageError::InvalidLedgerQuery(message) => (StatusCode::BAD_REQUEST, message),
        error => {
            tracing::error!(error = ?error, context, "AI usage request failed");
            (StatusCode::INTERNAL_SERVER_ERROR, context)
        }
    };
    (
        status,
        Json(ErrorBody {
            error: message.to_string(),
        }),
    )
        .into_response()
}

fn ledger_error_response(status: StatusCode, message: impl Into<Cow<'static, str>>) -> Response {
    (
        status,
        Json(ErrorResponse {
            message: message.into(),
        }),
    )
        .into_response()
}

fn ledger_usage_error_response(error: UsageError) -> Response {
    match error {
        UsageError::Forbidden => ledger_error_response(StatusCode::FORBIDDEN, "forbidden"),
        UsageError::InvalidLedgerQuery(message) => {
            ledger_error_response(StatusCode::BAD_REQUEST, message)
        }
        error => {
            tracing::error!(error = ?error, "failed to list usage ledger");
            ledger_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to list usage ledger",
            )
        }
    }
}

/// List one page of the authenticated caller's own AI usage ledger.
///
/// Authorized via `UserOrInternal`: permits direct user sessions, user API
/// keys, code-mode `ScopedMacroApiJwt`, agent teammates using their own user
/// API key, explicit account-manager grants (matching `/ai-billing/summary`),
/// and internal services acting for a verified user. Rejects bot and harness
/// credentials with `403 Forbidden`, and unauthenticated or identityless
/// internal callers with `401 Unauthorized`.
#[utoipa::path(
    get,
    path = "/ai-usage/ledger",
    operation_id = "list_ai_usage_ledger",
    params(UsageLedgerQuery),
    responses(
        (status = 200, description = "Page of the caller's AI usage ledger", body = UsageLedgerResponse),
        (status = 400, description = "Invalid query parameter, cursor, or authorization headers", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = ErrorResponse),
        (status = 403, description = "Forbidden (delegated bot or harness credentials are not permitted)", body = ErrorResponse),
        (status = 500, description = "Internal server error", body = ErrorResponse),
    ),
    tag = "ai_usage"
)]
#[tracing::instrument(
    skip(service, user),
    fields(actor = %user.acting_entity())
)]
pub async fn list_usage_ledger_handler<T: UsageService, Auth: MacroAuthorizationService>(
    State(service): State<Arc<T>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    query: Result<Query<UsageLedgerQuery>, QueryRejection>,
) -> Response {
    let Query(query) = match query {
        Ok(query) => query,
        Err(rejection) => {
            return ledger_error_response(StatusCode::BAD_REQUEST, rejection.body_text());
        }
    };

    let cursor = match query
        .cursor
        .as_deref()
        .map(decode_ledger_cursor)
        .transpose()
    {
        Ok(cursor) => cursor,
        Err(message) => {
            return ledger_error_response(StatusCode::BAD_REQUEST, message);
        }
    };

    let params = UsageLedgerParams {
        from: query.from,
        until: query.until,
        agent_session_id: query.agent_session_id,
        counted_only: query.counted_only.unwrap_or(false),
        cursor,
        limit: query.limit.unwrap_or(DEFAULT_LEDGER_LIMIT),
    };

    match service
        .list_user_ledger(user.authorization.user.macro_user_id, params)
        .await
    {
        Ok(page) => Json(UsageLedgerResponse {
            entries: page
                .entries
                .into_iter()
                .map(UsageLedgerEntry::from)
                .collect(),
            next_cursor: page.next_cursor.map(encode_ledger_cursor),
        })
        .into_response(),
        Err(error) => ledger_usage_error_response(error),
    }
}

/// Query recorded AI usage. Admin only.
#[utoipa::path(
    post,
    path = "/ai-cost/usage",
    request_body = UsageRequest,
    responses(
        (status = 200, description = "Usage summary", body = UsageSummary),
        (status = 400, description = "Invalid request", body = ErrorBody),
        (status = 403, description = "Admin access required", body = ErrorBody),
        (status = 500, description = "Internal server error", body = ErrorBody),
    ),
    tag = "ai_usage"
)]
#[tracing::instrument(
    skip(service, user),
    fields(actor = %user.acting_entity())
)]
pub async fn get_usage_handler<T: UsageService, Auth: MacroAuthorizationService>(
    State(service): State<Arc<T>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Json(req): Json<UsageRequest>,
) -> Response {
    let include_users: std::result::Result<Vec<MacroUserIdStr<'static>>, _> = req
        .include_users
        .into_iter()
        .map(MacroUserIdStr::try_from)
        .collect();
    let include_users = match include_users {
        Ok(u) => u,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: format!("invalid user id: {e}"),
                }),
            )
                .into_response();
        }
    };

    let params = UsageApiParams {
        from: req.from,
        until: req.until,
        include_users,
        features: req.features,
    };

    match service
        .get_usage(user.authorization.user.macro_user_id, params)
        .await
    {
        Ok(summary) => Json(UsageSummary::from(summary)).into_response(),
        Err(error) => error_response(error, "failed to query usage"),
    }
}

/// Set the pricing for a model and recompute its recorded rows. Admin only.
#[utoipa::path(
    post,
    path = "/ai-cost/pricing",
    request_body = SetPricingRequest,
    responses(
        (status = 200, description = "Pricing updated"),
        (status = 400, description = "Invalid pricing", body = ErrorBody),
        (status = 403, description = "Admin access required", body = ErrorBody),
        (status = 500, description = "Internal server error", body = ErrorBody),
    ),
    tag = "ai_usage"
)]
#[tracing::instrument(
    skip(service, user),
    fields(actor = %user.acting_entity())
)]
pub async fn set_pricing_handler<T: UsageService, Auth: MacroAuthorizationService>(
    State(service): State<Arc<T>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Json(req): Json<SetPricingRequest>,
) -> Response {
    let pricing = match req.pricing() {
        Ok(pricing) => pricing,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(ErrorBody {
                    error: error.into(),
                }),
            )
                .into_response();
        }
    };
    match service
        .set_pricing(user.authorization.user.macro_user_id, req.model, pricing)
        .await
    {
        Ok(()) => StatusCode::OK.into_response(),
        Err(error) => error_response(error, "failed to set pricing"),
    }
}

#[cfg(test)]
mod test;
