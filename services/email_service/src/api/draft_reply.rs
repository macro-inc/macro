//! Draft reply: write a reply draft to a thread's latest message, read which
//! drafts Macro wrote, and the person's settings.
use super::context::{ApiContext, AuthorizationService};
use axum::{
    Json,
    body::{Body, Bytes},
    extract::{FromRequest, Path, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::Utc;
use email_core::draft_reply::{
    DraftReplyError, DraftReplyInput, DraftReplyOrigin, DraftReplyOutcome, DraftReplySettings,
    DraftReplyTrigger,
};
use macro_authorization_inbound::{InternalOnly, MacroAuthorizationExtractor, UserOrInternal};
use utoipa::ToSchema;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Older clients send a JSON content type even when the request has no body.
pub(crate) struct DraftReplyBody(DraftReplyInput);

impl<S: Send + Sync> FromRequest<S> for DraftReplyBody {
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let (parts, body) = request.into_parts();
        let body = Bytes::from_request(Request::from_parts(parts.clone(), body), state)
            .await
            .map_err(IntoResponse::into_response)?;
        if body.is_empty() {
            return Ok(Self(DraftReplyInput::default()));
        }
        Json::<Option<DraftReplyInput>>::from_request(
            Request::from_parts(parts, Body::from(body)),
            state,
        )
        .await
        .map(|Json(input)| Self(input.unwrap_or_default()))
        .map_err(IntoResponse::into_response)
    }
}

/// What a draft request did.
#[derive(Debug, serde::Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DraftReplyResult {
    /// A new reply draft was saved.
    Created,
    /// Replacement text was generated for the existing composer.
    Rewritten,
    /// The latest message already had a reply draft, kept as it is, or
    /// another request is writing one.
    Existing,
    /// Nothing was written ahead of time (internal requests only).
    Skipped,
}

/// The draft a request saved or found.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct DraftReplyResponse {
    /// What happened.
    pub outcome: DraftReplyResult,
    /// The draft; none when nothing was written ahead of time, or another
    /// request is still writing it.
    pub draft_id: Option<Uuid>,
    /// Why nothing was written ahead of time.
    pub reason: Option<&'static str>,
    /// Replacement body for an inline rewrite; absent for older servers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl From<DraftReplyOutcome> for DraftReplyResponse {
    fn from(outcome: DraftReplyOutcome) -> Self {
        match outcome {
            DraftReplyOutcome::Rewritten(text) => Self {
                outcome: DraftReplyResult::Rewritten,
                draft_id: None,
                reason: None,
                text: Some(text),
            },
            DraftReplyOutcome::Created(saved) => Self {
                outcome: DraftReplyResult::Created,
                draft_id: Some(saved.draft_id),
                reason: None,
                text: None,
            },
            DraftReplyOutcome::Existing { draft_id } => Self {
                outcome: DraftReplyResult::Existing,
                draft_id,
                reason: None,
                text: None,
            },
            DraftReplyOutcome::Skipped(reason) => Self {
                outcome: DraftReplyResult::Skipped,
                draft_id: None,
                reason: Some(reason.into()),
                text: None,
            },
        }
    }
}

/// The reply drafts Macro wrote in a thread.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct DraftReplyOrigins {
    origins: Vec<DraftReplyOrigin>,
}

/// A refused request: `code` is what clients branch on.
#[derive(Debug, serde::Serialize, ToSchema)]
pub(crate) struct DraftReplyErrorBody {
    error: String,
    code: String,
}

/// Error codes this route answers with besides AI billing's own.
const ROLLOUT_DISABLED: &str = "rollout_disabled";
const THREAD_NOT_FOUND: &str = "thread_not_found";
const NOTHING_TO_REPLY: &str = "nothing_to_reply";
const MODEL_REFUSED: &str = "model_refused";
const TIMEOUT: &str = "timeout";
const BILLING_UNAVAILABLE: &str = "ai_billing_unavailable";
const MODEL_UNAVAILABLE: &str = "model_unavailable";
const INTERNAL: &str = "internal";

pub(crate) struct DraftReplyApiError(DraftReplyError);

impl IntoResponse for DraftReplyApiError {
    fn into_response(self) -> Response {
        let error = self.0;
        let message = error.to_string();
        let (status, code) = match error {
            DraftReplyError::InvalidInput => (StatusCode::BAD_REQUEST, "invalid_input".to_owned()),
            DraftReplyError::Disabled => (StatusCode::FORBIDDEN, ROLLOUT_DISABLED.to_owned()),
            DraftReplyError::ThreadNotFound => (StatusCode::NOT_FOUND, THREAD_NOT_FOUND.to_owned()),
            DraftReplyError::NothingToReply => (
                StatusCode::UNPROCESSABLE_ENTITY,
                NOTHING_TO_REPLY.to_owned(),
            ),
            // The web app reads this body as an AI usage limit, as it does
            // every metered route's 402.
            DraftReplyError::UsageLimit { code, .. } => (StatusCode::PAYMENT_REQUIRED, code),
            DraftReplyError::BillingUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                BILLING_UNAVAILABLE.to_owned(),
            ),
            DraftReplyError::Refused => {
                (StatusCode::UNPROCESSABLE_ENTITY, MODEL_REFUSED.to_owned())
            }
            DraftReplyError::Timeout => (StatusCode::GATEWAY_TIMEOUT, TIMEOUT.to_owned()),
            DraftReplyError::Upstream(upstream) => {
                (upstream.status_code(), MODEL_UNAVAILABLE.to_owned())
            }
            DraftReplyError::Internal(report) => {
                tracing::error!(error = ?report, "draft reply failed");
                (StatusCode::INTERNAL_SERVER_ERROR, INTERNAL.to_owned())
            }
        };
        (
            status,
            Json(DraftReplyErrorBody {
                error: message,
                code,
            }),
        )
            .into_response()
    }
}

/// Write a reply draft to the latest message of one of the caller's own
/// threads, on the model their setting names, unless that message already has
/// a reply draft.
#[utoipa::path(post, path = "/email/threads/{thread_id}/draft-reply", tag = "email",
    operation_id = "draft_reply",
    request_body = Option<DraftReplyInput>,
    params(("thread_id" = Uuid, Path, description = "A thread in one of the caller's own inboxes")),
    responses(
        (status = 200, body = DraftReplyResponse),
        (status = 402, body = DraftReplyErrorBody, description = "AI usage limit reached"),
        (status = 403, body = DraftReplyErrorBody),
        (status = 404, body = DraftReplyErrorBody),
        (status = 422, body = DraftReplyErrorBody),
        (status = 503, body = DraftReplyErrorBody),
        (status = 504, body = DraftReplyErrorBody),
    ))]
pub(crate) async fn draft(
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path(thread_id): Path<Uuid>,
    DraftReplyBody(input): DraftReplyBody,
) -> Result<Json<DraftReplyResponse>, DraftReplyApiError> {
    let user = authorization.authorization.user.macro_user_id.clone();
    let outcome = ctx
        .draft_replies
        .draft(user, thread_id, DraftReplyTrigger::Click, Utc::now(), input)
        .await
        .map_err(DraftReplyApiError)?;
    Ok(Json(outcome.into()))
}

/// The reply drafts Macro wrote in one of the caller's threads.
#[utoipa::path(get, path = "/email/threads/{thread_id}/draft-reply/origins", tag = "email",
    operation_id = "draft_reply_origins",
    params(("thread_id" = Uuid, Path, description = "A thread in one of the caller's own inboxes")),
    responses((status = 200, body = DraftReplyOrigins), (status = 403, body = DraftReplyErrorBody)))]
pub(crate) async fn origins(
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path(thread_id): Path<Uuid>,
) -> Result<Json<DraftReplyOrigins>, DraftReplyApiError> {
    let user = authorization.authorization.user.macro_user_id.clone();
    let origins = ctx
        .draft_replies
        .origins(&user, thread_id)
        .await
        .map_err(DraftReplyApiError)?;
    Ok(Json(DraftReplyOrigins { origins }))
}

/// The caller's Draft reply settings.
#[utoipa::path(get, path = "/email/draft-reply/settings", tag = "email",
    operation_id = "get_draft_reply_settings",
    responses((status = 200, body = DraftReplySettings), (status = 403, body = DraftReplyErrorBody)))]
pub(crate) async fn get_settings(
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
) -> Result<Json<DraftReplySettings>, DraftReplyApiError> {
    let user = authorization.authorization.user.macro_user_id.clone();
    ctx.draft_replies
        .settings(&user)
        .await
        .map(Json)
        .map_err(DraftReplyApiError)
}

/// Replace the caller's Draft reply settings.
#[utoipa::path(put, path = "/email/draft-reply/settings", tag = "email",
    operation_id = "put_draft_reply_settings",
    request_body = DraftReplySettings,
    responses((status = 200, body = DraftReplySettings), (status = 403, body = DraftReplyErrorBody)))]
pub(crate) async fn put_settings(
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Json(settings): Json<DraftReplySettings>,
) -> Result<Json<DraftReplySettings>, DraftReplyApiError> {
    let user = authorization.authorization.user.macro_user_id.clone();
    ctx.draft_replies
        .save_settings(&user, settings)
        .await
        .map(Json)
        .map_err(DraftReplyApiError)
}

/// Draft a reply ahead of time for a thread the Focus worker found needs one,
/// as its owner: only when they turned that on, at most the day's cap.
pub(crate) async fn draft_ahead(
    State(ctx): State<ApiContext>,
    internal: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    Path(thread_id): Path<Uuid>,
) -> Result<Json<DraftReplyResponse>, Response> {
    let Some(owner) = internal.authorization.acting_user else {
        // Usage is the owner's: never guess whom to draft for.
        return Err(StatusCode::BAD_REQUEST.into_response());
    };
    let outcome = ctx
        .draft_replies
        .draft(
            owner.macro_user_id,
            thread_id,
            DraftReplyTrigger::Ahead,
            Utc::now(),
            DraftReplyInput::default(),
        )
        .await
        .map_err(|error| DraftReplyApiError(error).into_response())?;
    Ok(Json(outcome.into()))
}
