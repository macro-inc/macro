//! Axum routers for call endpoints.
//!
//! Two routers are exposed so the consumer can attach different middleware:
//!
//! - [`call_router`] — authenticated call operations (get/create, leave/end).
//!   Requires auth middleware.
//! - [`webhook_router`] — RTC provider webhook ingestion.
//!   Does **not** require auth middleware (LiveKit signs requests itself).

#[cfg(test)]
mod test;

/// Meeting invitation HTTP endpoints.
pub mod meetings;

/// The caller's call recording settings.
pub mod recording_settings;

/// The owner's complete call sharing policy.
pub mod share_permissions;

/// The owner resuming a live call's stopped recording.
pub mod resume_recording;
/// The owner stopping a live call's recording.
pub mod stop_recording;

use std::borrow::Cow;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use axum::{
    Json, Router,
    extract::{FromRef, FromRequestParts, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    response::IntoResponse,
    routing::{get, patch, post},
};
use model_error_response::ErrorResponse;
use uuid::Uuid;
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::models::MemberParticipantRole,
    entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::CallAccessLevelExtractor,
    entity_access_inbound::axum_extractors::CallWithChannelIdAccessLevelExtractor,
    entity_access_inbound::axum_extractors::ChannelAccessLevelExtractor,
};
use {
    macro_authorization_core::models::CredentialAttribution,
    macro_authorization_core::models::CredentialOrigin,
    macro_authorization_core::models::MacroAuthorization,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AnyPrincipal, macro_authorization_inbound::CODE_EXECUTION_HEADER,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal, macro_authorization_inbound::is_program_run,
};
use {
    rate_limit_core::RateLimitConfig, rate_limit_core::RateLimitKey,
    rate_limit_core::RateLimitService,
};

use call_core::models::{
    ActiveCallsResponse, CallActiveResponse, CallError, CallRecord, CallTokenResponse,
    EditCallRecordRequest, EditCallTranscriptRequest, GetBatchCallRecordPreviewRequest,
    GetBatchCallRecordPreviewResponse, JoinCallRequest, LeaveCallResponse,
    LiveCallParticipantsResponse, LiveCallsResponse, MAX_BATCH_CALL_IDS, RingStatusResponse,
    TranscriptSegmentRequest,
};
use call_core::ports::{CallService, CallStartLimiter};

// ---------------------------------------------------------------------------
// Call router (authenticated)
// ---------------------------------------------------------------------------

/// Router state for authenticated call operations.
pub struct CallRouterState<S, Svc, Auth> {
    service: Arc<S>,
    access_service: Arc<Svc>,
    authorization_state: MacroAuthorizationState<Auth>,
}

/// Adapter around the shared rate limit service.
pub struct RateLimitedCallStarts<R>(pub R);

impl<R: RateLimitService> CallStartLimiter for RateLimitedCallStarts<R> {
    fn check<'a>(
        &'a self,
        user_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<(), CallError>> + Send + 'a>> {
        Box::pin(async move {
            let key = RateLimitKey::builder(&"call-start")
                .append(&user_id)
                .finish();
            match self
                .0
                .check_rate_limit(key, RateLimitConfig::new(20, Duration::from_secs(3600)))
                .await
            {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(_)) => Err(CallError::RateLimited),
                Err(error) => Err(CallError::Internal(anyhow::anyhow!(
                    "call start rate limit failed: {error:?}"
                ))),
            }
        })
    }
}

impl<S, Svc, Auth> Clone for CallRouterState<S, Svc, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            access_service: self.access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S: CallService, Svc: EntityAccessService, Auth> CallRouterState<S, Svc, Auth> {
    /// Create a new router state from shared service references.
    pub fn new(
        service: Arc<S>,
        access_service: Arc<Svc>,
        authorization_state: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            service,
            access_service,
            authorization_state,
        }
    }
}

impl<S, Svc, Auth> FromRef<CallRouterState<S, Svc, Auth>> for Arc<Svc> {
    fn from_ref(state: &CallRouterState<S, Svc, Auth>) -> Self {
        state.access_service.clone()
    }
}

impl<S, Svc, Auth> FromRef<CallRouterState<S, Svc, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &CallRouterState<S, Svc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Authenticated call router.
///
/// Routes:
/// - `GET /{channel_id}` — get or create a call (join existing or start new)
/// - `GET /{channel_id}/active` — check if an active call exists
/// - `GET /active` — list all active calls in channels the caller is a member of
/// - `DELETE /{channel_id}` — leave or end a call
/// - `POST /record/{call_id}/decline` — decline a ringing call on every device
/// - `GET /record/{call_id}` — get a full call record (transcript + participants)
/// - `PATCH /record/{call_id}` — edit a call record (share permissions, team sharing, name)
/// - `PATCH /record/{call_id}/transcript` — set per-diarized-speaker custom_speaker overrides
/// - `DELETE /record/{call_id}` — delete a call record
/// - `POST /record/{call_id}/share-with-team/toggle` — flip the live call's share-with-team toggle
/// - `POST /record/preview` — batch-fetch lightweight previews for many call ids
/// - `GET|PUT /settings` — the caller's recording settings for calls they own
/// - `POST /record/{call_id}/recording/stop` — the owner stops a live call's recording
/// - `POST /record/{call_id}/recording/resume` — the owner resumes a live call's stopped recording
pub fn call_router<S, Svc, Auth, T>(state: CallRouterState<S, Svc, Auth>) -> Router<T>
where
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync,
{
    Router::new()
        .route(
            "/settings",
            get(recording_settings::get_recording_settings_handler::<S, Svc, Auth>)
                .put(recording_settings::set_recording_settings_handler::<S, Svc, Auth>),
        )
        .route("/meetings/prepare", post(meetings::prepare::<S, Svc, Auth>))
        .route(
            "/meetings/prepare/{preparation_id}",
            axum::routing::delete(meetings::cancel_preparation::<S, Svc, Auth>),
        )
        .route(
            "/meetings",
            get(meetings::list::<S, Svc, Auth>).post(meetings::create::<S, Svc, Auth>),
        )
        .route(
            "/meetings/active",
            get(meetings::list_active::<S, Svc, Auth>),
        )
        .route(
            "/meetings/{meeting_id}",
            axum::routing::delete(meetings::cancel::<S, Svc, Auth>)
                .patch(meetings::update::<S, Svc, Auth>),
        )
        .route(
            "/meetings/join/{token}",
            post(meetings::join::<S, Svc, Auth>),
        )
        .route(
            "/meetings/join/{token}/participants",
            get(meetings::participants::<S, Svc, Auth>),
        )
        .route(
            "/meetings/invite/{token}",
            post(meetings::invite::<S, Svc, Auth>)
                .get(meetings::invite_permissions::<S, Svc, Auth>),
        )
        .route(
            "/meetings/invite/{token}/users",
            post(meetings::invite_users::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/link",
            post(meetings::share::<S, Svc, Auth>).layer(axum::middleware::from_fn_with_state(
                state.authorization_state.clone(),
                refuse_program_link::<Auth>,
            )),
        )
        .route(
            "/{channel_id}",
            get(get_or_create_call_handler::<S, Svc, Auth>)
                .post(start_call_handler::<S, Svc, Auth>)
                .delete(leave_or_end_call_handler::<S, Svc, Auth>),
        )
        .route(
            "/{channel_id}/active",
            get(check_active_call_handler::<S, Svc, Auth>),
        )
        .route("/active", get(get_active_calls_handler::<S, Svc, Auth>))
        .route("/active/all", get(get_live_calls_handler::<S, Svc, Auth>))
        .route(
            "/record/{call_id}/join",
            post(join_call_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/leave",
            post(leave_call_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/ring",
            get(get_call_ring_state_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/participants",
            get(get_call_participants_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/preview",
            post(get_batch_call_record_preview_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/decline",
            post(decline_call_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/recording",
            get(get_call_recording_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/recording/stop",
            post(stop_recording::stop_recording_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/recording/resume",
            post(resume_recording::resume_recording_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}",
            get(get_call_record_handler::<S, Svc, Auth>)
                .patch(edit_call_record_handler::<S, Svc, Auth>)
                .delete(delete_call_record_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/transcript",
            patch(edit_call_transcript_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/permissions",
            get(share_permissions::get_call_share_permissions_handler::<S, Svc, Auth>),
        )
        .route(
            "/record/{call_id}/share-with-team/toggle",
            post(toggle_share_with_team_handler::<S, Svc, Auth>),
        )
        .with_state(state)
}

// ---------------------------------------------------------------------------
// Webhook router (unauthenticated — LiveKit validates via its own JWT)
// ---------------------------------------------------------------------------

/// Router state for the webhook endpoint.
pub struct WebhookRouterState<S> {
    service: Arc<S>,
}

impl<S> Clone for WebhookRouterState<S> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
        }
    }
}

impl<S: CallService> WebhookRouterState<S> {
    /// Create a new webhook router state wrapping the call service.
    pub fn new(service: Arc<S>) -> Self {
        Self { service }
    }
}

/// Routes outside user authentication; each handler validates its credentials.
///
/// - `GET /join/{token}` — public capability lookup (per-IP rate limited)
/// - `POST /join/{token}` — public guest join (per-IP rate limited)
/// - `POST /join/{token}/leave` — RTC-token-authorized leave (per-IP rate limited)
/// - `POST /webhook` — signed LiveKit events
/// - `GET /ring-status/{call_id}` — status authorized by the VoIP-delivered RTC token
/// - `POST /ring-status/{call_id}/decline` — decline authorized by the same token
pub fn webhook_router<S, R, T>(state: WebhookRouterState<S>, rate_limiter: R) -> Router<T>
where
    S: CallService,
    R: rate_limit_core::RateLimitService + Clone + Send + Sync + 'static,
    T: Send + Sync,
{
    let preview = Router::new()
        .route(
            "/join/{token}/participants",
            get(meetings::guest_participants::<S>),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            rate_limiter.clone(),
            meetings::enforce_preview_rate_limit::<R>,
        ));
    Router::new()
        .route(
            "/join/{token}",
            get(meetings::lookup::<S>).post(meetings::guest_join::<S>),
        )
        .route("/join/{token}/leave", post(meetings::leave::<S>))
        // Apply the anonymous budget only to the routes above, not signed
        // LiveKit webhooks or authenticated ring-status requests.
        .route_layer(axum::middleware::from_fn_with_state(
            rate_limiter,
            meetings::enforce_public_rate_limit::<R>,
        ))
        .merge(preview)
        .route("/webhook", post(webhook_handler::<S>))
        .route("/ring-status/{call_id}", get(ring_status_handler::<S>))
        .route(
            "/ring-status/{call_id}/decline",
            post(decline_ring_handler::<S>),
        )
        .with_state(state)
}

// ---------------------------------------------------------------------------
// Internal call router (agent-authenticated via shared secret)
// ---------------------------------------------------------------------------

/// Router state for the internal transcript endpoint.
pub struct InternalCallRouterState<S> {
    service: Arc<S>,
}

impl<S> Clone for InternalCallRouterState<S> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
        }
    }
}

impl<S: CallService> InternalCallRouterState<S> {
    /// Create a new internal call router state wrapping the call service.
    pub fn new(service: Arc<S>) -> Self {
        Self { service }
    }
}

impl<S> FromRef<InternalCallRouterState<S>> for Arc<S> {
    fn from_ref(state: &InternalCallRouterState<S>) -> Self {
        state.service.clone()
    }
}

/// Internal call router for agent-submitted transcript segments.
///
/// Routes:
/// - `POST /{room_name}/transcript` — ingest a transcript segment (from the
///   transcription agent; the path segment is the RTC room name: the call id
///   for a call's first session, a fresh UUID for a resumed meeting's later ones)
pub fn internal_call_router<S, T>(state: InternalCallRouterState<S>) -> Router<T>
where
    S: CallService,
    T: Send + Sync,
{
    Router::new()
        .route("/{room_name}/transcript", post(transcript_handler::<S>))
        .with_state(state)
}

// ---------------------------------------------------------------------------
// Internal call access extractor
// ---------------------------------------------------------------------------

static INTERNAL_CALL_HEADER: &str = "x-macro-internal-call";

/// Axum extractor that validates the `x-macro-internal-call` header against
/// the shared secret stored in the [`CallService`].
pub struct InternalCallAccessExtractor(());

impl<S> FromRequestParts<InternalCallRouterState<S>> for InternalCallAccessExtractor
where
    S: CallService,
{
    type Rejection = (StatusCode, Cow<'static, str>);

    async fn from_request_parts(
        parts: &mut Parts,
        state: &InternalCallRouterState<S>,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(INTERNAL_CALL_HEADER)
            .and_then(|v| v.to_str().ok())
            .ok_or((
                StatusCode::BAD_REQUEST,
                Cow::Borrowed("missing x-macro-internal-call header"),
            ))?;

        if state.service.validate_internal_call(token) {
            Ok(InternalCallAccessExtractor(()))
        } else {
            Err((StatusCode::UNAUTHORIZED, Cow::Borrowed("unauthorized")))
        }
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// Handler for `GET /call/{channel_id}`.
///
/// Gets or creates a call for the channel. If a call already exists, joins it;
/// otherwise creates a new one. Always returns a join token.
#[utoipa::path(
    get,
    operation_id = "get_or_create_call",
    path = "/call/{channel_id}",
    params(
        ("channel_id" = Uuid, Path, description = "Channel ID"),
    ),
    responses(
        (status = 200, body = CallTokenResponse),
        (status = 401, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_or_create_call_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: ChannelAccessLevelExtractor<MemberParticipantRole, Svc, Auth>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    headers: HeaderMap,
) -> Result<Json<CallTokenResponse>, CallHttpError> {
    refuse_program_token(user.authorization.user.attribution(), &headers)?;
    let channel_id = Uuid::parse_str(&access.entity_access_receipt.entity().entity_id)
        .map_err(|_| CallError::Internal(anyhow::anyhow!("invalid channel_id")))?;

    let response = state
        .service
        .start_call(
            &channel_id,
            user.authorization.user.macro_user_id.clone(),
            JoinCallRequest {
                on_other_call: call_core::models::OnOtherCall::Switch,
                replace: true,
                ..Default::default()
            },
            credential_is_program(&user.authorization.user.origin),
        )
        .await?;

    Ok(Json(response))
}

/// Why a program may not get a call token: it would reach the model and the
/// transcript, and it outlives the run and cannot be revoked.
const PROGRAM_TOKEN_REFUSAL: &str = "An agent's program cannot get a call token: it would reach you and outlive the run. Tell the user to start or join the call in Macro.";

/// Refuse a call token to any program ([`is_program_run`]): its credential's
/// signed agent or routine claim, which a program cannot shed, or the
/// code-mode runtime's header. A person's session or API key, and an agent
/// account's own key, join as themselves.
pub(super) fn refuse_program_token(
    attribution: CredentialAttribution,
    headers: &HeaderMap,
) -> Result<(), CallError> {
    if is_program_run(attribution, headers) {
        tracing::warn!(?attribution, "refused a call token to a program");
        return Err(CallError::Forbidden(PROGRAM_TOKEN_REFUSAL.to_string()));
    }
    Ok(())
}

/// A guest join carries no credential, so only the code-mode runtime's header
/// marks a program there.
pub(super) fn refuse_code_execution_token(headers: &HeaderMap) -> Result<(), CallError> {
    if headers.contains_key(CODE_EXECUTION_HEADER) {
        return Err(CallError::Forbidden(PROGRAM_TOKEN_REFUSAL.to_string()));
    }
    Ok(())
}

fn credential_is_program(origin: &CredentialOrigin) -> bool {
    matches!(
        origin,
        CredentialOrigin::UserApiKey
            | CredentialOrigin::MacroApiJwt
            | CredentialOrigin::ScopedMacroApiJwt
    )
}

/// A new meeting link for a call lets anyone holding it join as a guest, so
/// an agent's program (a credential signed for an agent or a routine run, or
/// the code-mode header) or a bot never mints one; a person shares the call
/// from Macro. A credential that does not verify is rejected here.
async fn refuse_program_link<Auth: MacroAuthorizationService>(
    State(authorization): State<MacroAuthorizationState<Auth>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::extract::FromRequestParts as _;
    let (mut parts, body) = request.into_parts();
    let principal = match macro_authorization_inbound::OptionalMacroAuthorizationExtractor::<
        Auth,
        macro_authorization_inbound::AnyPrincipal,
    >::from_request_parts(&mut parts, &authorization)
    .await
    {
        Ok(extractor) => extractor.authorization,
        Err(rejection) => return rejection.into_response(),
    };
    let program = match &principal {
        Some(macro_authorization_core::models::MacroAuthorization::User(user)) => {
            macro_authorization_inbound::is_program_run(user.attribution(), &parts.headers)
        }
        Some(macro_authorization_core::models::MacroAuthorization::Bot(_)) => true,
        _ => parts.headers.contains_key(CODE_EXECUTION_HEADER),
    };
    if program {
        tracing::warn!("refused a meeting link to a program");
        return CallHttpError::from(CallError::Forbidden(
            "An agent's program cannot make a meeting link for a call: anyone holding it can join as a guest. Tell the user to share the call from Macro.".to_string(),
        ))
        .into_response();
    }
    next.run(axum::extract::Request::from_parts(parts, body))
        .await
}

/// Start or join a channel call explicitly.
#[utoipa::path(post, operation_id = "start_call", path = "/call/{channel_id}",
    params(("channel_id" = Uuid, Path)), request_body = JoinCallRequest,
    responses((status = 200, body = CallTokenResponse), (status = 403, body = ErrorResponse), (status = 409)))]
#[tracing::instrument(err, skip_all)]
pub async fn start_call_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: ChannelAccessLevelExtractor<MemberParticipantRole, Svc, Auth>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    headers: HeaderMap,
    request: Option<Json<JoinCallRequest>>,
) -> Result<Json<CallTokenResponse>, CallHttpError> {
    refuse_program_token(user.authorization.user.attribution(), &headers)?;
    if !state
        .service
        .programmatic_calls_enabled(user.authorization.user.macro_user_id.clone())
        .await
    {
        return Err(CallError::NotFound("call".to_string()).into());
    }
    let channel_id = Uuid::parse_str(&access.entity_access_receipt.entity().entity_id)
        .map_err(|_| CallError::Internal(anyhow::anyhow!("invalid channel_id")))?;
    Ok(Json(
        state
            .service
            .start_call(
                &channel_id,
                user.authorization.user.macro_user_id.clone(),
                request.map_or_else(JoinCallRequest::default, |body| body.0),
                credential_is_program(&user.authorization.user.origin),
            )
            .await?,
    ))
}

/// Join a live call by its session id.
#[utoipa::path(post, operation_id = "join_call", path = "/call/record/{call_id}/join",
    params(("call_id" = Uuid, Path)), request_body = JoinCallRequest,
    responses((status = 200, body = CallTokenResponse), (status = 403, body = ErrorResponse), (status = 409), (status = 410)))]
#[tracing::instrument(err, skip_all)]
pub async fn join_call_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    axum::extract::Path(call_id): axum::extract::Path<Uuid>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    headers: HeaderMap,
    request: Option<Json<JoinCallRequest>>,
) -> Result<Json<CallTokenResponse>, CallHttpError> {
    refuse_program_token(user.authorization.user.attribution(), &headers)?;
    if !user.authorization.user.is_human_session()
        && !state
            .service
            .programmatic_calls_enabled(user.authorization.user.macro_user_id.clone())
            .await
    {
        return Err(CallError::NotFound("call".to_string()).into());
    }
    Ok(Json(
        state
            .service
            .join_call(
                &call_id,
                user.authorization.user.macro_user_id.clone(),
                request.map_or_else(JoinCallRequest::default, |body| body.0),
                credential_is_program(&user.authorization.user.origin),
            )
            .await?,
    ))
}

/// Leave a specific live call.
#[utoipa::path(post, operation_id = "leave_call", path = "/call/record/{call_id}/leave",
    params(("call_id" = Uuid, Path)),
    responses((status = 200, body = LeaveCallResponse), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(err, skip_all)]
pub async fn leave_call_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    axum::extract::Path(call_id): axum::extract::Path<Uuid>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<LeaveCallResponse>, CallHttpError> {
    if !state
        .service
        .programmatic_calls_enabled(user.authorization.user.macro_user_id.clone())
        .await
    {
        return Err(CallError::NotFound("call".to_string()).into());
    }
    Ok(Json(
        state
            .service
            .leave_call(&call_id, user.authorization.user.macro_user_id.clone())
            .await?,
    ))
}

/// Read this account's ring state for a call.
#[utoipa::path(get, operation_id = "get_call_ring_state", path = "/call/record/{call_id}/ring",
    params(("call_id" = Uuid, Path)), responses((status = 200, body = RingStatusResponse)))]
#[tracing::instrument(err, skip_all)]
pub async fn get_call_ring_state_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    axum::extract::Path(call_id): axum::extract::Path<Uuid>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<RingStatusResponse>, CallHttpError> {
    Ok(Json(
        state
            .service
            .get_call_ring_state(&call_id, user.authorization.user.macro_user_id.clone())
            .await?,
    ))
}

/// List all channel and standalone calls this account can join.
#[utoipa::path(get, operation_id = "get_live_calls", path = "/call/active/all",
    responses((status = 200, body = LiveCallsResponse)))]
#[tracing::instrument(err, skip_all)]
pub async fn get_live_calls_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<LiveCallsResponse>, CallHttpError> {
    Ok(Json(
        state
            .service
            .get_live_calls(user.authorization.user.macro_user_id.clone())
            .await?,
    ))
}

/// Read live participants and track state for a joinable call.
#[utoipa::path(get, operation_id = "get_call_participants", path = "/call/record/{call_id}/participants",
    params(("call_id" = Uuid, Path)), responses((status = 200, body = LiveCallParticipantsResponse), (status = 403), (status = 404)))]
#[tracing::instrument(err, skip_all)]
pub async fn get_call_participants_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    axum::extract::Path(call_id): axum::extract::Path<Uuid>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<LiveCallParticipantsResponse>, CallHttpError> {
    Ok(Json(
        state
            .service
            .get_call_participants(&call_id, user.authorization.user.macro_user_id.clone())
            .await?,
    ))
}

/// Handler for `GET /call/{channel_id}/active`.
///
/// Returns 200 with call info if an active call exists, or 204 No Content if not.
#[utoipa::path(
    get,
    operation_id = "check_active_call",
    path = "/call/{channel_id}/active",
    params(
        ("channel_id" = Uuid, Path, description = "Channel ID"),
    ),
    responses(
        (status = 200, body = CallActiveResponse),
        (status = 204, description = "No active call"),
        (status = 401, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn check_active_call_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: ChannelAccessLevelExtractor<MemberParticipantRole, Svc, Auth>,
) -> Result<axum::response::Response, CallHttpError> {
    let channel_id = Uuid::parse_str(&access.entity_access_receipt.entity().entity_id)
        .map_err(|_| CallError::Internal(anyhow::anyhow!("invalid channel_id")))?;

    match state.service.check_active_call(&channel_id).await? {
        Some(response) => Ok(Json(response).into_response()),
        None => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}

/// Handler for `GET /call/active`.
///
/// Lists all active calls in channels the caller is an active member of,
/// newest first. Calls with no active participants (orphaned by dropped RTC
/// webhooks) are excluded.
#[utoipa::path(
    get,
    operation_id = "get_active_calls",
    path = "/call/active",
    responses(
        (status = 200, body = ActiveCallsResponse),
        (status = 401, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_active_calls_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<ActiveCallsResponse>, CallHttpError> {
    let response = state
        .service
        .get_active_calls(user.authorization.user.macro_user_id.clone())
        .await?;
    Ok(Json(response))
}

/// Handler for `GET /call/record/{call_id}`.
///
/// Returns the full [`CallRecord`] (metadata + participants + transcript)
/// for a call identified by its own id. Covers both active and archived calls.
/// Access is validated via channel membership (MemberParticipantRole).
#[utoipa::path(
    get,
    operation_id = "get_call_record",
    path = "/call/record/{call_id}",
    params(
        ("call_id" = Uuid, Path, description = "Call ID"),
    ),
    responses(
        (status = 200, body = CallRecord),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_call_record_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: CallAccessLevelExtractor<ViewAccessLevel, Svc, Auth>,
    authorization: OptionalMacroAuthorizationExtractor<Auth, AnyPrincipal>,
    headers: HeaderMap,
) -> Result<Json<CallRecord>, CallHttpError> {
    let record = state
        .service
        .get_call_record(access.entity_access_receipt)
        .await?;
    let attribution = match &authorization.authorization {
        Some(MacroAuthorization::User(user)) => user.attribution(),
        _ => CredentialAttribution::Person,
    };
    Ok(Json(without_presigned_urls_for_programs(
        record,
        attribution,
        &headers,
    )))
}

/// A presigned recording URL is a bearer secret for as long as it lasts, so
/// a program (`is_program_run`: a credential signed for an agent or a
/// routine run, or the code-mode header) reads the record without it and
/// fetches the bytes through `GET /record/{id}/recording` instead.
pub(super) fn without_presigned_urls_for_programs(
    mut record: CallRecord,
    attribution: CredentialAttribution,
    headers: &HeaderMap,
) -> CallRecord {
    if is_program_run(attribution, headers) {
        record.recording_url = None;
        record.recording_preview_url = None;
        for part in &mut record.recording_parts {
            part.recording_url = None;
        }
    }
    record
}

/// OpenAPI representation of streamed recording bytes.
#[derive(utoipa::ToSchema)]
#[schema(value_type = String, format = Binary)]
pub struct RecordingBytes(
    /// Raw video bytes.
    pub Vec<u8>,
);

/// Which file of a call's recording to read.
#[derive(Debug, Default, serde::Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RecordingPartQuery {
    /// The part of a recording its owner stopped and resumed, or of a
    /// scheduled meeting rejoined before its end (`recordingParts[].index`);
    /// the first part when left out, which is a call's only recording when
    /// it was never stopped or resumed.
    pub part: Option<i16>,
}

/// Stream the recording bytes for a call record the caller may view.
#[utoipa::path(
    get,
    operation_id = "get_call_recording",
    path = "/call/record/{call_id}/recording",
    params(("call_id" = Uuid, Path, description = "Call ID"), RecordingPartQuery),
    responses(
        (status = 200, content_type = "video/mp4", body = RecordingBytes),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_call_recording_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: CallAccessLevelExtractor<ViewAccessLevel, Svc, Auth>,
    axum::extract::Query(query): axum::extract::Query<RecordingPartQuery>,
) -> Result<axum::response::Response, CallHttpError> {
    let recording = state
        .service
        .get_call_recording(access.entity_access_receipt, query.part)
        .await?;
    let content_length = recording.content_length.to_string();

    Ok((
        [
            (header::CONTENT_TYPE, recording.content_type),
            (header::CONTENT_LENGTH, content_length),
        ],
        axum::body::Body::from_stream(recording.chunks),
    )
        .into_response())
}

/// Handler for `DELETE /call/record/{call_id}`.
///
/// Deletes a call record (and its participants/transcripts via cascade).
/// Access is validated via channel membership (MemberParticipantRole).
#[utoipa::path(
    delete,
    operation_id = "delete_call_record",
    path = "/call/record/{call_id}",
    params(
        ("call_id" = Uuid, Path, description = "Call ID"),
    ),
    responses(
        (status = 204, description = "Call record deleted"),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn delete_call_record_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: CallAccessLevelExtractor<EditAccessLevel, Svc, Auth>,
) -> Result<StatusCode, CallHttpError> {
    state
        .service
        .delete_call_record(access.entity_access_receipt)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Handler for `PATCH /call/record/{call_id}`.
///
/// Edits a call record: link/channel share permissions, display name, and
/// team sharing. Edit access (channel membership) is required for the request.
/// `sharePermission.teamShareAccessLevel` only accepts `view` or `null`; while
/// the call is live it sets the pending share-with-team toggle, and once the
/// call is archived it is additionally authorized against the call's creator.
#[utoipa::path(
    patch,
    operation_id = "edit_call_record",
    path = "/call/record/{call_id}",
    params(
        ("call_id" = Uuid, Path, description = "Call ID"),
    ),
    request_body = EditCallRecordRequest,
    responses(
        (status = 204, description = "Call record updated"),
        (status = 400, description = "Invalid team-share level, contradictory inputs, or the creator has no team", body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, description = "Team sharing of an archived call may only be changed by its creator", body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, description = "Team-sharing facts changed, or the call was archived mid-request; reload and retry", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn edit_call_record_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: CallAccessLevelExtractor<EditAccessLevel, Svc, Auth>,
    Json(request): Json<EditCallRecordRequest>,
) -> Result<StatusCode, CallHttpError> {
    // A scoped session shares nothing; this route's path can't say whether
    // its body does.
    agent_attribution::context::refuse_sharing(
        request.share_permission.is_some() || request.share_with_team.is_some(),
    )
    .map_err(|refused| CallError::Forbidden(refused.to_string()))?;
    state
        .service
        .edit_call_record(access.entity_access_receipt, request)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Handler for `PATCH /call/record/{call_id}/transcript`.
///
/// Applies per-diarized-speaker `custom_speaker` overrides to the call's
/// archived transcript rows. Auth uses the same `EditAccessLevel` extractor
/// as `edit_call_record_handler`.
#[utoipa::path(
    patch,
    operation_id = "edit_call_transcript",
    path = "/call/record/{call_id}/transcript",
    params(
        ("call_id" = Uuid, Path, description = "Call ID"),
    ),
    request_body = EditCallTranscriptRequest,
    responses(
        (status = 204, description = "Transcript updated"),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn edit_call_transcript_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: CallAccessLevelExtractor<EditAccessLevel, Svc, Auth>,
    Json(request): Json<EditCallTranscriptRequest>,
) -> Result<StatusCode, CallHttpError> {
    state
        .service
        .edit_call_transcript(access.entity_access_receipt, request)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Handler for `POST /call/record/{call_id}/share-with-team/toggle`.
///
/// Flips the live call's share-with-team toggle and returns the new value as
/// the JSON body. The toggle is applied as canonical team sharing (View for
/// the creator's team) when the call is archived; archived calls answer 409
/// and are edited through `PATCH /call/record/{call_id}` instead.
#[utoipa::path(
    post,
    operation_id = "toggle_share_with_team",
    path = "/call/record/{call_id}/share-with-team/toggle",
    params(
        ("call_id" = Uuid, Path, description = "Call ID"),
    ),
    responses(
        (status = 200, body = bool, content_type = "application/json", description = "New value of the share-with-team toggle"),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, description = "The call is no longer active", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn toggle_share_with_team_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: CallAccessLevelExtractor<EditAccessLevel, Svc, Auth>,
) -> Result<Json<bool>, CallHttpError> {
    let new_value = state
        .service
        .toggle_share_with_team(access.entity_access_receipt)
        .await?;
    Ok(Json(new_value))
}

/// Handler for `POST /call/record/preview`.
///
/// Batch-fetches lightweight previews for a list of call ids. Mirrors the
/// `POST /documents/preview` endpoint: no per-id access checks, duplicate
/// ids are deduplicated server-side, and missing ids come back as
/// `CallRecordPreview::DoesNotExist` rather than producing an error.
#[utoipa::path(
    post,
    operation_id = "get_batch_call_record_preview",
    path = "/call/record/preview",
    request_body = GetBatchCallRecordPreviewRequest,
    responses(
        (status = 200, body = GetBatchCallRecordPreviewResponse),
        (status = 400, body = ErrorResponse, description = "call_ids exceeds MAX_BATCH_CALL_IDS"),
        (status = 401, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn get_batch_call_record_preview_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
    Json(request): Json<GetBatchCallRecordPreviewRequest>,
) -> Result<Json<GetBatchCallRecordPreviewResponse>, CallHttpError> {
    if request.call_ids.len() > MAX_BATCH_CALL_IDS {
        return Err(CallError::InvalidRequest(format!(
            "call_ids exceeds maximum batch size of {MAX_BATCH_CALL_IDS}"
        ))
        .into());
    }

    let response = state
        .service
        .get_batch_call_record_previews(request, user.authorization.user.macro_user_id.clone())
        .await?;
    Ok(Json(response))
}

/// Handler for `DELETE /call/{channel_id}`.
#[utoipa::path(
    delete,
    operation_id = "leave_or_end_call",
    path = "/call/{channel_id}",
    params(
        ("channel_id" = Uuid, Path, description = "Channel ID"),
    ),
    responses(
        (status = 200, body = LeaveCallResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse, description = "No active call"),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn leave_or_end_call_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: CallWithChannelIdAccessLevelExtractor<MemberParticipantRole, Svc, Auth>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<Json<LeaveCallResponse>, CallHttpError> {
    let channel_id = access.channel_id;

    let response = state
        .service
        .leave_or_end_call(&channel_id, user.authorization.user.macro_user_id.clone())
        .await?;

    Ok(Json(response))
}

/// Permission `POST /call/record/{call_id}/decline` requires: whoever can see
/// the call may turn down its ring for themselves. Call access resolves to an
/// access level, never a channel role, so a participant-role marker here would
/// reject every user.
pub(crate) type DeclineCallPermission = ViewAccessLevel;

/// Handler for `POST /call/record/{call_id}/decline`.
///
/// Declines the identified active call for the caller without joining it.
/// Bound to `call_id` so a stale incoming-call UI cannot decline a newer call
/// that replaced it in the same channel. The caller's other devices are told
/// to stop ringing (`call_declined`); the call continues for everyone else.
#[utoipa::path(
    post,
    operation_id = "decline_call",
    path = "/call/record/{call_id}/decline",
    params(
        ("call_id" = Uuid, Path, description = "Call ID"),
    ),
    responses(
        (status = 204, description = "Decline recorded"),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse, description = "The call is no longer active"),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn decline_call_handler<
    S: CallService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CallRouterState<S, Svc, Auth>>,
    access: CallAccessLevelExtractor<DeclineCallPermission, Svc, Auth>,
    user: MacroAuthorizationExtractor<Auth, UserOrInternal>,
) -> Result<StatusCode, CallHttpError> {
    let call_id = Uuid::parse_str(&access.entity_access_receipt.entity().entity_id)
        .map_err(|_| CallError::Internal(anyhow::anyhow!("invalid call_id in receipt")))?;

    state
        .service
        .decline_call(&call_id, user.authorization.user.macro_user_id.clone())
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Handler for `POST /call/webhook`.
///
/// Receives webhook events from the RTC provider (e.g. LiveKit).
/// The `Authorization` header contains the webhook auth token
/// and the body contains the raw event payload.
#[utoipa::path(
    post,
    operation_id = "call_webhook",
    path = "/call/webhook",
    responses(
        (status = 200, description = "Event processed"),
        (status = 401, description = "Invalid webhook signature"),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn webhook_handler<S: CallService>(
    State(state): State<WebhookRouterState<S>>,
    headers: axum::http::HeaderMap,
    body: String,
) -> Result<StatusCode, CallHttpError> {
    let auth_token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or(CallError::Auth)?;

    state
        .service
        .process_webhook_event(&body, auth_token)
        .await?;

    Ok(StatusCode::OK)
}

/// Handler for `GET /call/ring-status/{call_id}`.
///
/// Reports whether the authenticated user should keep ringing for the call.
/// Polled by native clients while the CallKit incoming-call UI is showing, so
/// a ring can be cancelled when the user answers on another device
/// (`answered`) or the call ends before anyone answers (`ended`).
///
/// Outside the user-auth layer: the bearer credential is the recipient's
/// LiveKit JWT from the VoIP push payload, verified with the LiveKit secret.
#[utoipa::path(
    get,
    operation_id = "get_ring_status",
    path = "/call/ring-status/{call_id}",
    params(
        ("call_id" = Uuid, Path, description = "Call ID"),
    ),
    responses(
        (status = 200, body = RingStatusResponse),
        (status = 401, body = ErrorResponse, description = "Missing or invalid bearer token"),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn ring_status_handler<S: CallService>(
    State(state): State<WebhookRouterState<S>>,
    axum::extract::Path(call_id): axum::extract::Path<Uuid>,
    headers: axum::http::HeaderMap,
) -> Result<Json<RingStatusResponse>, CallHttpError> {
    let bearer = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(CallError::Auth)?;

    let response = state.service.get_ring_status(&call_id, bearer).await?;

    Ok(Json(response))
}

/// Handler for `POST /call/ring-status/{call_id}/decline`.
///
/// Declines a ringing call from a native client, e.g. the iPhone lock-screen
/// decline button, so the user's other devices stop ringing. Authorized like
/// [`ring_status_handler`]: the bearer credential is the recipient's LiveKit
/// JWT from the VoIP push payload, which identifies both the room and the
/// declining user.
#[utoipa::path(
    post,
    operation_id = "decline_ring",
    path = "/call/ring-status/{call_id}/decline",
    params(
        ("call_id" = Uuid, Path, description = "Call ID"),
    ),
    responses(
        (status = 204, description = "Decline recorded"),
        (status = 401, body = ErrorResponse, description = "Missing or invalid bearer token"),
        (status = 404, body = ErrorResponse, description = "The call is no longer ringing"),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn decline_ring_handler<S: CallService>(
    State(state): State<WebhookRouterState<S>>,
    axum::extract::Path(call_id): axum::extract::Path<Uuid>,
    headers: axum::http::HeaderMap,
) -> Result<StatusCode, CallHttpError> {
    let bearer = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(CallError::Auth)?;

    state.service.decline_ring(&call_id, bearer).await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Handler for `POST /call/{channel_id}/transcript`.
///
/// Receives transcript segments from the transcription agent.
/// Authenticated via the `x-macro-internal-call` shared secret.
/// Duplicate segments (same `segment_id`) are ignored.
#[utoipa::path(
    post,
    operation_id = "ingest_transcript",
    path = "/call/{room_name}/transcript",
    params(
        ("room_name" = Uuid, Path, description = "RTC room name; the transcription agent passes its LiveKit room verbatim"),
    ),
    request_body = TranscriptSegmentRequest,
    responses(
        (status = 200, description = "Segment ingested"),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse, description = "No active call"),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn transcript_handler<S: CallService>(
    State(state): State<InternalCallRouterState<S>>,
    _access: InternalCallAccessExtractor,
    axum::extract::Path(room_name): axum::extract::Path<Uuid>,
    Json(segment): Json<TranscriptSegmentRequest>,
) -> Result<StatusCode, CallHttpError> {
    state
        .service
        .ingest_transcript_segment(&room_name, segment)
        .await?;

    Ok(StatusCode::OK)
}

// ---------------------------------------------------------------------------
// Error mapping
// ---------------------------------------------------------------------------

/// HTTP representation of a call domain error.
#[derive(Debug)]
pub struct CallHttpError(CallError);

impl From<CallError> for CallHttpError {
    fn from(error: CallError) -> Self {
        Self(error)
    }
}
impl std::fmt::Display for CallHttpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, formatter)
    }
}
impl std::error::Error for CallHttpError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}
impl IntoResponse for CallHttpError {
    fn into_response(self) -> axum::response::Response {
        let error = self.0;
        let status_code = match &error {
            CallError::NotFound(_) => StatusCode::NOT_FOUND,
            CallError::Ended => StatusCode::GONE,
            CallError::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            CallError::InOtherCall | CallError::AlreadyConnected => StatusCode::CONFLICT,
            CallError::NotInCall => StatusCode::BAD_REQUEST,
            CallError::AlreadyInCall(_) => StatusCode::CONFLICT,
            CallError::Auth => StatusCode::UNAUTHORIZED,
            CallError::InvalidRequest(_) => StatusCode::BAD_REQUEST,
            CallError::Forbidden(_) => StatusCode::FORBIDDEN,
            CallError::Conflict(_) => StatusCode::CONFLICT,
            CallError::Contended(_) => {
                tracing::warn!(error=?error, "call message admission is contended");
                StatusCode::SERVICE_UNAVAILABLE
            }
            CallError::Internal(_) => {
                tracing::error!(error=?error, "internal server error");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };

        let message = match &error {
            CallError::Internal(_) => "internal server error".to_string(),
            other => other.to_string(),
        };
        let code = match &error {
            CallError::InOtherCall => Some("in_other_call"),
            CallError::AlreadyConnected => Some("already_connected"),
            _ => None,
        };
        let mut response = (
            status_code,
            Json(serde_json::json!({ "message": message, "code": code })),
        )
            .into_response();
        if matches!(error, CallError::Contended(_)) {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
        }
        response
    }
}
