#[cfg(test)]
mod test;

mod bot;
mod harness;
mod internal;
mod macro_authorization;
mod optional;
mod permission_gated;
mod policy;
mod program;
mod program_json;
mod route_guard;
mod socket_origin;
mod user;
mod user_api_key;

use std::{borrow::Cow, fmt, sync::Arc};

use ::axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use bot_id::BotId;
use harness_id::HarnessId;
use macro_user_id::{
    cowlike::CowLike,
    user_id::{AGENT_EMAIL_DOMAIN, MacroUserIdStr},
};
use model_error_response::ErrorResponse;
use model_user::UserContext;
use rootcause::Report;

use macro_authorization_core::models::CredentialOrigin;
use macro_authorization_core::models::MacroAuthorization;
use macro_authorization_core::models::MacroAuthorizationError;
use macro_authorization_core::models::MacroUserAuthentication;

pub use bot::{
    BOT_FOR_FUSIONAUTH_USER_ID_HEADER, BOT_FOR_MACRO_USER_ID_HEADER,
    BOT_FOR_ORGANIZATION_ID_HEADER, BOT_SCOPE_HEADER, BOT_TOKEN_HEADER,
};
pub use harness::{HARNESS_FOR_MACRO_USER_ID_HEADER, HARNESS_TOKEN_HEADER};
#[allow(deprecated)]
pub use internal::{
    INTERNAL_API_KEY_HEADER, INTERNAL_FUSIONAUTH_USER_ID_HEADER,
    INTERNAL_MACRO_ORGANIZATION_ID_HEADER, INTERNAL_MACRO_USER_ID_HEADER,
    LEGACY_DSS_INTERNAL_API_KEY_HEADER, LEGACY_DSS_INTERNAL_MACRO_USER_ID_HEADER,
};
pub use macro_authorization::MacroAuthorizationExtractor;
pub use optional::OptionalMacroAuthorizationExtractor;
pub use permission_gated::{SDK_RECEIVER_HEADER, SdkReceiver, request_is_permission_gated};
pub use policy::{
    ACCOUNT_MANAGER_REFUSAL, AccountHolderOrInternal, ActingUser, ActingUserAuthorization,
    AnyPrincipal, AuthorizationPolicy, BotOnly, HarnessOnly, InternalAuthorization, InternalEntity,
    InternalOnly, NotAccountManager, UserBotOrHarness, UserBotOrHarnessAuthorization,
    UserBotOrHarnessEntity, UserOnly, UserOrBot, UserOrBotAuthorization, UserOrBotEntity,
    UserOrInternal, UserOrInternalAuthorization, UserOrInternalCaller, UserOrInternalEntity,
    UserOrInternalService, UserOrInternalServiceAuthorization, refuse_account_manager,
    refuse_account_manager_principal,
};
pub use program::{CODE_EXECUTION_HEADER, PROGRAM_SIGN_IN_REFUSAL, is_agent_run, is_program_run};
pub use program_json::{request_is_program, rewrite_program_json};
pub use route_guard::{RequireInternalLayer, require_internal};
pub use user_api_key::{
    ACCOUNT_MANAGER_GRANT_HEADER, ACCOUNT_MANAGER_SCOPE_REFUSED_ATTRIBUTE, USER_API_KEY_HEADER,
};

/// What a manager's credential hears on a route no grant reaches: anything
/// `NotAccountManager` refuses outright is one, and the scope check refuses
/// it before the route's own policy runs.
pub use account_manager_scope::NOT_FOR_MANAGERS as ACCOUNT_MANAGER_NEVER_REFUSAL;

/// Response header naming the scopes an account manager's grant lacks for the
/// request it was refused, comma separated (`documents,tasks`): any one of
/// them would admit it. A refusal no scope can lift carries none.
pub const ACCOUNT_MANAGER_SCOPE_HEADER: &str = "x-macro-account-manager-scope";

/// The authenticated entity responsible for a request.
///
/// This intentionally identifies the authenticating principal rather than an
/// acting user. A bot acting for a user is attributed to the bot, and an
/// internal service acting for a user is attributed to the internal service.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActingEntity<'a> {
    /// A directly authenticated bot.
    Bot(BotId),
    /// A directly authenticated harness.
    Harness(HarnessId),
    /// A directly authenticated Macro user.
    User(&'a str),
    /// An authenticated internal service.
    Internal,
}

impl<'a> From<&'a MacroAuthorization> for ActingEntity<'a> {
    fn from(authorization: &'a MacroAuthorization) -> Self {
        match authorization {
            MacroAuthorization::User(user) => Self::User(user.macro_user_id.as_ref()),
            MacroAuthorization::Bot(bot) => Self::Bot(bot.bot_id),
            MacroAuthorization::Harness(harness) => Self::Harness(harness.harness_id),
            MacroAuthorization::Internal(_) => Self::Internal,
        }
    }
}

impl fmt::Display for ActingEntity<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bot(bot_id) => bot_id.fmt(formatter),
            Self::Harness(harness_id) => harness_id.fmt(formatter),
            Self::User(user_id) => formatter.write_str(user_id.as_ref()),
            Self::Internal => formatter.write_str("internal"),
        }
    }
}

/// Rejection returned when request credentials cannot authorize a user.
#[derive(Clone, Debug)]
pub struct MacroAuthorizationRejection {
    /// HTTP status returned to the client.
    pub status: StatusCode,
    /// Client-safe error message returned in the response body.
    pub message: Cow<'static, str>,
    /// For an account manager refused outside its grant: the scopes, any one
    /// of which would admit the request, sent as
    /// [`ACCOUNT_MANAGER_SCOPE_HEADER`].
    pub account_manager_scope: Option<account_manager_scope::ScopeSet>,
}

impl fmt::Display for MacroAuthorizationRejection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for MacroAuthorizationRejection {}

impl IntoResponse for MacroAuthorizationRejection {
    fn into_response(self) -> Response {
        let Self {
            status,
            message,
            account_manager_scope,
        } = self;
        let mut response = (status, Json(ErrorResponse { message })).into_response();
        if let Some(scopes) = account_manager_scope.filter(|scopes| !scopes.is_empty())
            && let Ok(value) = ::axum::http::HeaderValue::from_str(&scopes.to_string())
        {
            response
                .headers_mut()
                .insert(ACCOUNT_MANAGER_SCOPE_HEADER, value);
        }
        response
    }
}

/// Axum state containing the service used by authorization extractors.
pub struct MacroAuthorizationState<Svc> {
    pub(super) service: Arc<Svc>,
}

impl<Svc> MacroAuthorizationState<Svc> {
    /// Create authorization state backed by the supplied service.
    pub fn new(service: Arc<Svc>) -> Self {
        Self { service }
    }
}

impl<Svc> Clone for MacroAuthorizationState<Svc> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
        }
    }
}

pub(super) fn authenticated_user(
    user_context: UserContext,
    origin: CredentialOrigin,
) -> Result<MacroUserAuthentication, MacroAuthorizationRejection> {
    let macro_user_id = MacroUserIdStr::parse_from_str(&user_context.user_id)
        .map(CowLike::into_owned)
        .map_err(|error| {
            tracing::error!(error=?error, "authorized context contained invalid macro user id");
            rejection("invalid user id")
        })?;

    record_verified_user(credential_kind(&origin), &user_context);
    Ok(MacroUserAuthentication {
        origin,
        agent_id: None,
        agent_via: None,
        routine_id: None,
        artifact_id: None,
        macro_user_id,
        user_context,
    })
}

/// Span attribute naming the kind of credential this service verified.
pub const CREDENTIAL_ATTRIBUTE: &str = "auth.credential";
/// Span attribute holding the verified account's FusionAuth id, an opaque
/// UUID. Unset when the credential carries none (an internal caller without
/// the FusionAuth header). Never the Macro user id, which carries an email.
pub const PRINCIPAL_ATTRIBUTE: &str = "auth.principal_id";
/// Span attribute set only when the verified account is an agent teammate:
/// the first 16 hex digits of `agent_credentials::telemetry_id`, the same
/// value as the agent runtime's `macro.agent.id` resource attribute. An
/// agent's address is synthetic, so its hash reveals no person.
pub const AGENT_ATTRIBUTE: &str = "macro.agent.id";
/// Span attribute set on every request made with an account manager
/// credential: the grant that issued it, an opaque id.
pub const ACCOUNT_MANAGER_GRANT_ATTRIBUTE: &str = "auth.account_manager.grant_id";
/// Span attribute set on a request made with an account manager credential:
/// the manager's agent id, the same value as its runtime's `macro.agent.id`.
/// Unset when the manager's address isn't a synthetic agent address.
pub const ACCOUNT_MANAGER_AGENT_ATTRIBUTE: &str = "auth.account_manager.agent_id";
/// Span attribute holding the verified bot's id.
pub const BOT_ATTRIBUTE: &str = "auth.bot_id";
/// Span attribute holding the verified harness's id.
pub const HARNESS_ATTRIBUTE: &str = "auth.harness_id";

/// The kind of a verified credential, as [`CREDENTIAL_ATTRIBUTE`] names it.
pub fn credential_kind(origin: &CredentialOrigin) -> &'static str {
    match origin {
        CredentialOrigin::Session => "session",
        CredentialOrigin::MacroApiJwt => "macro_api_jwt",
        CredentialOrigin::ScopedMacroApiJwt => "scoped_macro_api_jwt",
        CredentialOrigin::UserApiKey => "user_api_key",
        CredentialOrigin::AccountManager(_) => "account_manager",
        CredentialOrigin::Bot => "bot",
        CredentialOrigin::Harness => "harness",
        CredentialOrigin::Internal => "internal",
    }
}

/// The agent id [`AGENT_ATTRIBUTE`] records, when `user_id` is an agent
/// teammate's account.
pub(super) fn agent_telemetry_id(user_id: &str) -> Option<String> {
    use sha2::{Digest, Sha256};

    let domain = user_id.rsplit_once('@')?.1;
    if !domain.eq_ignore_ascii_case(AGENT_EMAIL_DOMAIN) {
        return None;
    }
    let digest = format!("{:x}", Sha256::digest(user_id.as_bytes()));
    Some(digest[..16].to_owned())
}

/// Records who this service verified the request as on the request's span:
/// the credential's kind, the account's opaque FusionAuth id, and for an
/// agent teammate its agent id. This is the server's own finding, unlike any
/// trace context the caller sent, which only says where the caller claims the
/// request belongs.
pub(super) fn record_verified_user(kind: &'static str, user_context: &UserContext) {
    use tracing_opentelemetry::OpenTelemetrySpanExt;

    let span = tracing::Span::current();
    span.set_attribute(CREDENTIAL_ATTRIBUTE, kind);
    if !user_context.fusion_user_id.is_empty() {
        span.set_attribute(PRINCIPAL_ATTRIBUTE, user_context.fusion_user_id.clone());
    }
    if let Some(agent) = agent_telemetry_id(&user_context.user_id) {
        span.set_attribute(AGENT_ATTRIBUTE, agent);
    }
}

/// Records a verified bot credential: its kind, the bot's id, and the
/// verified acting user, if the request acts for one.
pub(super) fn record_verified_bot(bot: &macro_authorization_core::models::BotAuthentication) {
    use tracing_opentelemetry::OpenTelemetrySpanExt;

    match &bot.acting_user {
        Some(acting) => record_verified_user(credential_kind(&acting.origin), &acting.user_context),
        None => tracing::Span::current().set_attribute(
            CREDENTIAL_ATTRIBUTE,
            credential_kind(&CredentialOrigin::Bot),
        ),
    }
    tracing::Span::current().set_attribute(BOT_ATTRIBUTE, bot.bot_id.to_string());
}

/// Records a verified harness credential: its kind, the harness's id, and
/// the verified user it acts for.
pub(super) fn record_verified_harness(
    harness: &macro_authorization_core::models::HarnessAuthentication,
) {
    use tracing_opentelemetry::OpenTelemetrySpanExt;

    record_verified_user(
        credential_kind(&harness.acting_user.origin),
        &harness.acting_user.user_context,
    );
    tracing::Span::current().set_attribute(HARNESS_ATTRIBUTE, harness.harness_id.to_string());
}

/// Logs a failed authorization at a level matching its cause: rejected
/// credentials are routine client traffic, while an unavailable dependency is
/// a server fault.
pub(super) fn log_authorization_failure(
    error: &Report<MacroAuthorizationError>,
    message: &'static str,
) {
    match error.current_context() {
        MacroAuthorizationError::CredentialsExpired => tracing::info!(error=?error, "{message}"),
        MacroAuthorizationError::InvalidCredentials
        | MacroAuthorizationError::ActingUserNotAuthorized
        | MacroAuthorizationError::BotScopeNotAuthorized => {
            tracing::warn!(error=?error, "{message}")
        }
        MacroAuthorizationError::Unavailable => tracing::error!(error=?error, "{message}"),
    }
}

pub(super) fn rejection(message: &'static str) -> MacroAuthorizationRejection {
    status_rejection(StatusCode::UNAUTHORIZED, message)
}

pub(super) fn status_rejection(
    status: StatusCode,
    message: &'static str,
) -> MacroAuthorizationRejection {
    MacroAuthorizationRejection {
        status,
        message: message.into(),
        account_manager_scope: None,
    }
}
