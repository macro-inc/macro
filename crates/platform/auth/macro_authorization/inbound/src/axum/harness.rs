use ::axum::{
    extract::FromRef,
    http::{HeaderMap, StatusCode, request::Parts},
};
use rootcause::Report;

use macro_authorization_core::models::HarnessAuthentication;
use macro_authorization_core::models::MacroAuthorizationError;
use macro_authorization_core::ports::MacroAuthorizationService;

use super::{
    MacroAuthorizationRejection, MacroAuthorizationState, log_authorization_failure, rejection,
    status_rejection,
};

/// Header carrying a harness authentication token.
pub use macro_auth::credential::HARNESS_TOKEN_HEADER;
/// Header carrying the Macro user ID a harness claims to act for.
pub const HARNESS_FOR_MACRO_USER_ID_HEADER: &str = "x-macro-harness-for-macro-user-id";

pub(super) async fn authorize_optional_harness_request<S, Svc>(
    parts: &Parts,
    state: &S,
) -> Result<Option<HarnessAuthentication>, MacroAuthorizationRejection>
where
    MacroAuthorizationState<Svc>: FromRef<S>,
    Svc: MacroAuthorizationService,
{
    let Some(token) = harness_token(&parts.headers)? else {
        return Ok(None);
    };
    let claim = harness_acting_user_claim(&parts.headers)?;
    let authorization = MacroAuthorizationState::<Svc>::from_ref(state);
    let harness = authorization
        .service
        .authorize_harness(&token, claim)
        .await
        .map_err(harness_authorization_rejection)?;

    super::record_verified_harness(&harness);
    Ok(Some(harness))
}

fn harness_token(headers: &HeaderMap) -> Result<Option<String>, MacroAuthorizationRejection> {
    let Some(header) = headers.get(HARNESS_TOKEN_HEADER) else {
        return Ok(None);
    };
    let token = header.to_str().map_err(|_| rejection("unauthorized"))?;
    if token.trim().is_empty() {
        return Err(rejection("unauthorized"));
    }

    Ok(Some(token.to_owned()))
}

fn harness_acting_user_claim(
    headers: &HeaderMap,
) -> Result<Option<String>, MacroAuthorizationRejection> {
    headers
        .get(HARNESS_FOR_MACRO_USER_ID_HEADER)
        .map(|header| {
            header
                .to_str()
                .map(str::to_owned)
                .map_err(|_| status_rejection(StatusCode::BAD_REQUEST, "invalid harness claims"))
        })
        .transpose()
}

fn harness_authorization_rejection(
    error: Report<MacroAuthorizationError>,
) -> MacroAuthorizationRejection {
    let rejection = match error.current_context() {
        MacroAuthorizationError::CredentialsExpired
        | MacroAuthorizationError::InvalidCredentials => rejection("unauthorized"),
        MacroAuthorizationError::ActingUserNotAuthorized
        | MacroAuthorizationError::BotScopeNotAuthorized => {
            status_rejection(StatusCode::FORBIDDEN, "forbidden")
        }
        MacroAuthorizationError::Unavailable => {
            status_rejection(StatusCode::INTERNAL_SERVER_ERROR, "internal server error")
        }
    };
    log_authorization_failure(&error, "harness authorization failed");
    rejection
}
