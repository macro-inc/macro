//! Axum router for channel-scoped bot creation and webhook delivery.

#[cfg(test)]
mod tests;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{FromRef, FromRequestParts, Path, State},
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{CONTENT_TYPE, RETRY_AFTER},
        request::Parts,
    },
    response::IntoResponse,
    routing::post,
};
use bots_core::{
    models::{
        ChannelWebhookRequest, ChannelWebhookResponse, CreateChannelScopedBotRequest,
        CreateChannelScopedBotResponse,
    },
    ports::{BotError, BotService},
};
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use std::{marker::PhantomData, sync::Arc};
use uuid::Uuid;
use {
    entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::MemberParticipantRole,
    entity_access_core::ports::EntityAccessService,
    entity_access_inbound::axum_extractors::ChannelAccessLevelExtractor,
};
use {
    macro_authorization_core::models::BotAuthentication,
    macro_authorization_core::models::CredentialAttribution,
    macro_authorization_core::models::MacroAuthorization,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AnyPrincipal, macro_authorization_inbound::BOT_TOKEN_HEADER,
    macro_authorization_inbound::BotOnly, macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationRejection,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
};
use {
    messages_core::api::MessageCommands, messages_core::models::MessageAttribution,
    messages_core::models::PostMessage, messages_core::ports::MessageError,
    messages_core::service::MessageWrite,
};

/// Header used to authenticate channel bot webhook requests.
pub const CHANNEL_BOT_TOKEN_HEADER: &str = "x-macro-channel-bot-token";

/// State for the channel bot webhook router.
pub struct ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth> {
    bot_service: Arc<BotSvc>,
    channel_poster: Arc<dyn MessageCommands>,
    access_service: Arc<AccessSvc>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<BotSvc, AccessSvc, Auth> Clone for ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth> {
    fn clone(&self) -> Self {
        Self {
            bot_service: self.bot_service.clone(),
            channel_poster: self.channel_poster.clone(),
            access_service: self.access_service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<BotSvc, AccessSvc, Auth> ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>
where
    BotSvc: BotService,
    AccessSvc: EntityAccessService,
{
    /// Create a router state.
    pub fn new(
        bot_service: BotSvc,
        channel_poster: Arc<dyn MessageCommands>,
        access_service: AccessSvc,
        authorization_state: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            bot_service: Arc::new(bot_service),
            channel_poster,
            access_service: Arc::new(access_service),
            authorization_state,
        }
    }
}

impl<BotSvc, AccessSvc, Auth> FromRef<ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>>
    for Arc<AccessSvc>
{
    fn from_ref(state: &ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>) -> Self {
        state.access_service.clone()
    }
}

impl<BotSvc, AccessSvc, Auth> FromRef<ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

struct ChannelWebhookAuthorizationExtractor<Auth> {
    authentication: Option<BotAuthentication>,
    _service: PhantomData<fn() -> Auth>,
}

impl<S, Auth> FromRequestParts<S> for ChannelWebhookAuthorizationExtractor<Auth>
where
    MacroAuthorizationState<Auth>: FromRef<S>,
    Auth: MacroAuthorizationService,
    S: Send + Sync + 'static,
{
    type Rejection = MacroAuthorizationRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        if parts.headers.contains_key(BOT_TOKEN_HEADER)
            && parts.headers.contains_key(CHANNEL_BOT_TOKEN_HEADER)
        {
            return Err(MacroAuthorizationRejection {
                status: StatusCode::BAD_REQUEST,
                message: "ambiguous credentials".into(),
            });
        }

        let authorization =
            OptionalMacroAuthorizationExtractor::<Auth, BotOnly>::from_request_parts(parts, state)
                .await?
                .authorization;
        Ok(Self {
            authentication: authorization,
            _service: PhantomData,
        })
    }
}

/// Channel id path.
#[derive(Debug, serde::Deserialize)]
pub struct ChannelPath {
    /// Channel id.
    pub channel_id: Uuid,
}

/// Create the authenticated channel-scoped bot creation router.
pub fn channel_scoped_bot_router<BotSvc, AccessSvc, Auth, T>(
    state: ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>,
) -> Router<T>
where
    BotSvc: BotService,
    AccessSvc: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync,
{
    Router::new()
        .route(
            "/channels/{channel_id}/bots/scoped",
            post(create_channel_scoped_bot_handler::<BotSvc, AccessSvc, Auth>),
        )
        .with_state(state)
}

/// Create the unauthenticated channel bot webhook router.
pub fn channel_bot_webhook_router<BotSvc, AccessSvc, Auth, T>(
    state: ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>,
) -> Router<T>
where
    BotSvc: BotService,
    AccessSvc: EntityAccessService,
    Auth: MacroAuthorizationService,
    T: Send + Sync,
{
    Router::new()
        .route(
            "/channels/{channel_id}/webhook",
            post(post_channel_webhook_handler::<BotSvc, AccessSvc, Auth>),
        )
        .with_state(state)
}

fn caller_from_receipt(
    receipt: &EntityAccessReceipt<MemberParticipantRole>,
) -> Result<MacroUserIdStr<'static>, ChannelBotWebhookHandlerErr> {
    receipt
        .get_authenticated_user()
        .cloned()
        .map_err(|_| ChannelBotWebhookHandlerErr::BadRequest("authenticated user required"))
}

/// Handler for `POST /channels/{channel_id}/bots/scoped`.
#[utoipa::path(
    post,
    tag = "bots",
    operation_id = "create_channel_scoped_bot",
    path = "/channels/{channel_id}/bots/scoped",
    params(
        ("channel_id" = Uuid, Path, description = "Channel ID")
    ),
    request_body = CreateChannelScopedBotRequest,
    responses(
        (status = 201, body = CreateChannelScopedBotResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(err, skip_all)]
pub async fn create_channel_scoped_bot_handler<BotSvc, AccessSvc, Auth>(
    State(state): State<ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>>,
    access: ChannelAccessLevelExtractor<MemberParticipantRole, AccessSvc, Auth>,
    // The channel receipt drops the credential's attribution, which the mint
    // refusal needs.
    authorization: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    headers: HeaderMap,
    Path(path): Path<ChannelPath>,
    Json(req): Json<CreateChannelScopedBotRequest>,
) -> Result<(StatusCode, Json<CreateChannelScopedBotResponse>), ChannelBotWebhookHandlerErr>
where
    BotSvc: BotService,
    AccessSvc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let attribution = match &authorization.authorization {
        MacroAuthorization::User(user) => user.attribution(),
        _ => CredentialAttribution::Person,
    };
    if super::axum_router::refuses_program_mint(attribution, &headers) {
        return Err(ChannelBotWebhookHandlerErr::Forbidden(
            super::axum_router::PROGRAM_MINT_REFUSAL,
        ));
    }
    let caller = caller_from_receipt(&access.entity_access_receipt)?;
    let response = state
        .bot_service
        .create_channel_scoped_bot(caller, path.channel_id, req)
        .await?;
    Ok((StatusCode::CREATED, Json(response)))
}

/// Handler for `POST /channels/{channel_id}/webhook`.
#[utoipa::path(
    post,
    tag = "bots",
    operation_id = "post_channel_bot_webhook",
    path = "/channels/{channel_id}/webhook",
    params(
        ("channel_id" = Uuid, Path, description = "Channel ID"),
        ("x-macro-bot-token" = Option<String>, Header, description = "Preferred bot authentication token"),
        ("x-macro-channel-bot-token" = Option<String>, Header, deprecated, description = "Legacy channel-scoped bot authentication token")
    ),
    request_body = ChannelWebhookRequest,
    responses(
        (status = 200, body = ChannelWebhookResponse),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 403, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 503, description = "Channel is busy; retry after Retry-After seconds", body = ErrorResponse),
    )
)]
#[tracing::instrument(
    err,
    skip_all,
    fields(
        channel_id = tracing::field::Empty,
        bot_id = tracing::field::Empty,
        token_id = tracing::field::Empty,
        acting_user_id = tracing::field::Empty,
    )
)]
#[allow(
    private_interfaces,
    reason = "the public handler is referenced by DSS OpenAPI while its route-specific extractor stays private"
)]
pub async fn post_channel_webhook_handler<BotSvc, AccessSvc, Auth>(
    State(state): State<ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>>,
    Path(path): Path<ChannelPath>,
    ChannelWebhookAuthorizationExtractor {
        authentication: preferred_authentication,
        ..
    }: ChannelWebhookAuthorizationExtractor<Auth>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<ChannelWebhookResponse>), ChannelBotWebhookHandlerErr>
where
    BotSvc: BotService,
    AccessSvc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    tracing::Span::current().record("channel_id", tracing::field::display(path.channel_id));

    let ChannelWebhookRequest {
        content,
        notification_policy,
    } = parse_webhook_request(&headers, body)?;
    let access =
        webhook_access(&state, path.channel_id, preferred_authentication, &headers).await?;

    let message = state
        .channel_poster
        .post(
            access,
            PostMessage {
                id: None,
                // External webhook bot posting on its own; no triggering user.
                attribution: MessageAttribution::Unprompted,
                notification_policy,
                content,
                thread_id: None,
                anchor: None,
                mentions: Vec::new(),
                attachments: Vec::new(),
                nonce: None,
            },
        )
        .await?;

    Ok((
        StatusCode::OK,
        Json(ChannelWebhookResponse {
            message_id: message.id.to_string(),
        }),
    ))
}

fn record_preferred_bot(bot: &BotAuthentication) {
    let span = tracing::Span::current();
    span.record("bot_id", tracing::field::display(bot.bot_id));
    span.record("token_id", tracing::field::display(bot.token_id));
    if let Some(acting_user) = &bot.acting_user {
        span.record(
            "acting_user_id",
            tracing::field::display(&acting_user.macro_user_id),
        );
    }
}

fn channel_bot_token(headers: &HeaderMap) -> Result<&str, ChannelBotWebhookHandlerErr> {
    let token = headers
        .get(CHANNEL_BOT_TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .ok_or(ChannelBotWebhookHandlerErr::Bot(BotError::Unauthorized))?;

    if token.trim().is_empty() {
        return Err(ChannelBotWebhookHandlerErr::Bot(BotError::Unauthorized));
    }

    Ok(token)
}

/// Read a JSON request, or take a plain-text body as the content with the
/// default notification policy.
fn parse_webhook_request(
    headers: &HeaderMap,
    body: Bytes,
) -> Result<ChannelWebhookRequest, ChannelBotWebhookHandlerErr> {
    if body.is_empty() {
        return Err(ChannelBotWebhookHandlerErr::BadRequest(
            "content is required",
        ));
    }

    if is_json_body(headers) {
        if let Ok(request) = serde_json::from_slice::<ChannelWebhookRequest>(&body) {
            return Ok(ChannelWebhookRequest {
                content: require_non_empty_content(request.content)?,
                notification_policy: request.notification_policy,
            });
        }
        // A body that asks for a policy must get it, never fall back to
        // posting itself as text with the default, which notifies everyone.
        // Look at the raw text, since a malformed body can't be parsed.
        if std::str::from_utf8(&body).is_ok_and(|text| text.contains("\"notification_policy\"")) {
            return Err(ChannelBotWebhookHandlerErr::BadRequest(
                "notification_policy must be Default, MentionsOnly or Silent, with content",
            ));
        }
    }

    let content = std::str::from_utf8(&body)
        .map_err(|_| ChannelBotWebhookHandlerErr::BadRequest("content must be valid UTF-8"))?
        .to_string();
    Ok(ChannelWebhookRequest {
        content: require_non_empty_content(content)?,
        notification_policy: Default::default(),
    })
}

fn is_json_body(headers: &HeaderMap) -> bool {
    has_json_content_type(headers)
}

fn has_json_content_type(headers: &HeaderMap) -> bool {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().contains("json"))
}

fn require_non_empty_content(content: String) -> Result<String, ChannelBotWebhookHandlerErr> {
    if content.trim().is_empty() {
        return Err(ChannelBotWebhookHandlerErr::BadRequest(
            "content is required",
        ));
    }
    Ok(content)
}

/// Channel bot webhook handler error.
#[derive(Debug, thiserror::Error)]
pub enum ChannelBotWebhookHandlerErr {
    /// Bad request.
    #[error("{0}")]
    BadRequest(&'static str),
    /// The caller may not do this.
    #[error("{0}")]
    Forbidden(&'static str),
    /// Bot service error.
    #[error(transparent)]
    Bot(#[from] BotError),
    /// Shared message error.
    #[error(transparent)]
    Message(#[from] MessageError),
}

impl IntoResponse for ChannelBotWebhookHandlerErr {
    fn into_response(self) -> axum::response::Response {
        let status = match &self {
            Self::BadRequest(_)
            | Self::Bot(BotError::BadRequest(_))
            | Self::Message(MessageError::Invalid(_)) => StatusCode::BAD_REQUEST,
            Self::Message(MessageError::Conflict) | Self::Bot(BotError::AgentTeammateComputer) => {
                StatusCode::CONFLICT
            }
            Self::Message(MessageError::Contended(_)) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Bot(BotError::Unauthorized) => StatusCode::UNAUTHORIZED,
            Self::Message(MessageError::Forbidden) | Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::Bot(BotError::NotFound(_)) | Self::Message(MessageError::NotFound) => {
                StatusCode::NOT_FOUND
            }
            Self::Bot(BotError::Unavailable(_)) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Bot(BotError::Repo(_)) | Self::Message(MessageError::Repository(_)) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };

        let contended = matches!(&self, Self::Message(MessageError::Contended(_)));
        if contended {
            tracing::warn!(error=?self, "channel sequence is contended");
        } else if matches!(
            status,
            StatusCode::INTERNAL_SERVER_ERROR | StatusCode::SERVICE_UNAVAILABLE
        ) {
            tracing::error!(error=?self, "channel bot webhook handler error");
        }

        let message = match &self {
            Self::Message(MessageError::Repository(_)) => "message operation failed".to_owned(),
            _ => self.to_string(),
        };
        let mut response = (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response();
        if contended {
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from_static("1"));
        }
        response
    }
}

/// Capability for a bot that authenticated with a preferred bot token or a legacy
/// channel token. Both paths authorize the post by the bot's own channel
/// membership; a verified acting user never becomes the message's attribution.
async fn webhook_access<BotSvc: BotService, AccessSvc, Auth>(
    state: &ChannelBotWebhookRouterState<BotSvc, AccessSvc, Auth>,
    channel_id: Uuid,
    preferred: Option<BotAuthentication>,
    headers: &HeaderMap,
) -> Result<EntityAccessReceipt<MessageWrite>, ChannelBotWebhookHandlerErr> {
    let bot_id = match preferred {
        Some(authentication) => {
            record_preferred_bot(&authentication);
            authentication.bot_id
        }
        None => {
            let authenticated = state
                .bot_service
                .authenticate_channel_token(channel_id, channel_bot_token(headers)?)
                .await?;
            tracing::Span::current()
                .record("bot_id", tracing::field::display(authenticated.bot_id));
            authenticated.bot_id
        }
    };
    Ok(state
        .bot_service
        .channel_message_access(bot_id, channel_id)
        .await?)
}
