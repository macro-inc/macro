//! Authenticated HTTP translation route.
use std::{sync::Arc, time::Duration};

use ai_billing_inbound::admission::admission_status;
use axum::{
    Json, RequestPartsExt, Router,
    extract::{DefaultBodyLimit, FromRef, FromRequestParts, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
};
use axum_extra::extract::Cached;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    ActingUser, MacroAuthorizationExtractor, MacroAuthorizationState,
};
use rate_limit_core::{
    RateLimitConfig, RateLimitKey, RateLimitResult, RateLimitService, models::RateLimitOk,
};
use rate_limit_inbound::{RateLimitExtractable, RateLimitExtractor};
use rootcause::Report;
use serde::Serialize;
use utoipa::ToSchema;

use message_translation_core::{
    TranslateRequest, TranslateResponse, TranslationCache, TranslationError, TranslationService,
    Translator,
};

/// Router state for translation.
pub struct TranslationRouterState<C, M, R, Auth> {
    service: Arc<TranslationService<C, M>>,
    limiter: R,
    authorization: MacroAuthorizationState<Auth>,
}

impl<C, M, R: Clone, Auth> Clone for TranslationRouterState<C, M, R, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            limiter: self.limiter.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<C, M, R, Auth> TranslationRouterState<C, M, R, Auth> {
    /// Compose translation with the shared Redis limiter and verified identity.
    pub fn new(
        service: Arc<TranslationService<C, M>>,
        limiter: R,
        authorization: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            service,
            limiter,
            authorization,
        }
    }
}

impl<C, M, R, Auth> FromRef<TranslationRouterState<C, M, R, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &TranslationRouterState<C, M, R, Auth>) -> Self {
        state.authorization.clone()
    }
}

impl<
    C: Send + Sync + 'static,
    M: Send + Sync + 'static,
    R: RateLimitService,
    Auth: MacroAuthorizationService,
> RateLimitService for TranslationRouterState<C, M, R, Auth>
{
    async fn check_rate_limit(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Result<RateLimitResult, Report> {
        self.limiter.check_rate_limit(key, config).await
    }
    async fn rollback_ticket(&self, ticket: RateLimitOk) -> Result<(), Report> {
        self.limiter.rollback_ticket(ticket).await
    }
}

/// Per-user translation quota, counted on all requests including cache hits.
pub struct PerUserTranslationLimit<Auth>(MacroAuthorizationExtractor<Auth, ActingUser>);

impl<S, Auth> RateLimitExtractable<S> for PerUserTranslationLimit<Auth>
where
    S: Send + Sync + 'static,
    Auth: MacroAuthorizationService,
    MacroAuthorizationState<Auth>: FromRef<S>,
{
    fn config() -> RateLimitConfig {
        RateLimitConfig::new(600, Duration::from_secs(3600))
    }
    fn key(&self) -> RateLimitKey {
        RateLimitKey::builder(&"per-user-message-translation")
            .append(&self.0.authorization.user.macro_user_id.as_ref())
            .finish()
    }
}

impl<S, Auth> FromRequestParts<S> for PerUserTranslationLimit<Auth>
where
    S: Send + Sync + 'static,
    Auth: MacroAuthorizationService,
    MacroAuthorizationState<Auth>: FromRef<S>,
{
    type Rejection = Response;
    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        let Cached(authorization): Cached<MacroAuthorizationExtractor<Auth, ActingUser>> = parts
            .extract_with_state(state)
            .await
            .map_err(IntoResponse::into_response)?;
        Ok(Self(authorization))
    }
}

/// Mount `POST /translate`.
pub fn translation_router<C, M, R, Auth, S>(
    state: TranslationRouterState<C, M, R, Auth>,
) -> Router<S>
where
    C: TranslationCache + 'static,
    M: Translator + 'static,
    R: RateLimitService + Clone,
    Auth: MacroAuthorizationService,
    S: Send + Sync + Clone + 'static,
{
    Router::new()
        .route("/translate", post(translate_handler::<C, M, R, Auth>))
        .layer(DefaultBodyLimit::max(4 * 1024))
        .with_state(state)
}

/// Stable error code with no input or model response content.
#[derive(Serialize, ToSchema)]
pub struct TranslationErrorBody {
    /// Stable machine-readable error.
    pub code: &'static str,
}

/// HTTP translation failure.
pub struct TranslationFailure(StatusCode, &'static str);

impl From<TranslationError> for TranslationFailure {
    fn from(error: TranslationError) -> Self {
        match error {
            TranslationError::InvalidRequest => Self(StatusCode::BAD_REQUEST, "invalid_request"),
            TranslationError::NotFound => Self(StatusCode::NOT_FOUND, "source_not_found"),
            TranslationError::Source => Self(StatusCode::SERVICE_UNAVAILABLE, "source_unavailable"),
            TranslationError::Admission(error) => {
                Self(admission_status(error), "ai_admission_denied")
            }
            TranslationError::TooLong => Self(StatusCode::PAYLOAD_TOO_LARGE, "message_too_long"),
            TranslationError::Preparation => Self(
                StatusCode::SERVICE_UNAVAILABLE,
                "translation_preparation_unavailable",
            ),
            TranslationError::Provider => {
                Self(StatusCode::BAD_GATEWAY, "translation_provider_failed")
            }
            TranslationError::Cache => Self(
                StatusCode::SERVICE_UNAVAILABLE,
                "translation_cache_unavailable",
            ),
        }
    }
}

impl IntoResponse for TranslationFailure {
    fn into_response(self) -> Response {
        (self.0, Json(TranslationErrorBody { code: self.1 })).into_response()
    }
}

/// Translate a stored message to an app locale: Markdown or sanitized HTML in the message's own format, or null when it is already in the target language.
#[utoipa::path(post, path = "/translate", operation_id = "translate_message", tag = "translation", request_body = TranslateRequest,
    responses(
        (status = 200, description = "The translated message, or already in the target language", body = TranslateResponse),
        (status = 400, body = TranslationErrorBody),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Source message is missing, deleted, or inaccessible", body = TranslationErrorBody),
        (status = 402, body = TranslationErrorBody),
        (status = 413, description = "Request body too large, or message too long to translate", body = TranslationErrorBody),
        (status = 429, description = "Per-user hourly rate limit exceeded"),
        (status = 500, description = "Rate limiter unavailable"),
        (status = 502, body = TranslationErrorBody),
        (status = 503, body = TranslationErrorBody)
    ))]
pub async fn translate_handler<C, M, R, Auth>(
    Cached(caller): Cached<MacroAuthorizationExtractor<Auth, ActingUser>>,
    _limit: RateLimitExtractor<
        PerUserTranslationLimit<Auth>,
        TranslationRouterState<C, M, R, Auth>,
    >,
    State(state): State<TranslationRouterState<C, M, R, Auth>>,
    request: Result<Json<TranslateRequest>, JsonRejection>,
) -> Result<Json<TranslateResponse>, TranslationFailure>
where
    C: TranslationCache,
    M: Translator,
    R: RateLimitService + Clone,
    Auth: MacroAuthorizationService,
{
    let Json(request) = request.map_err(|rejection| {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            TranslationFailure(StatusCode::PAYLOAD_TOO_LARGE, "request_too_large")
        } else {
            TranslationFailure(StatusCode::BAD_REQUEST, "invalid_request")
        }
    })?;
    Ok(Json(
        state
            .service
            .translate(caller.authorization.user.macro_user_id, request)
            .await?,
    ))
}
