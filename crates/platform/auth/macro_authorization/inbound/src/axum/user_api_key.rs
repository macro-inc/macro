use ::axum::{
    extract::FromRef,
    http::{HeaderMap, StatusCode, request::Parts},
};
use rootcause::Report;

use macro_authorization_core::models::AuthorizedUserApiKey;
use macro_authorization_core::models::CredentialOrigin;
use macro_authorization_core::models::MacroAuthorizationError;
use macro_authorization_core::models::MacroUserAuthentication;
use macro_authorization_core::ports::MacroAuthorizationService;

use super::{
    MacroAuthorizationRejection, MacroAuthorizationState, authenticated_user,
    log_authorization_failure, rejection, status_rejection,
};

/// Header carrying a user API key.
pub use macro_auth::credential::USER_API_KEY_HEADER;

pub(super) async fn authorize_user_api_key_request<S, Svc>(
    parts: &Parts,
    state: &S,
) -> Result<MacroUserAuthentication, MacroAuthorizationRejection>
where
    MacroAuthorizationState<Svc>: FromRef<S>,
    Svc: MacroAuthorizationService,
{
    let api_key = user_api_key(&parts.headers)?;
    let authorized = match ResolvedUserApiKey::cached(parts, &api_key) {
        Some(authorized) => authorized,
        None => MacroAuthorizationState::<Svc>::from_ref(state)
            .service
            .authorize_user_api_key(&api_key)
            .await
            .map_err(user_api_key_authorization_rejection)?,
    };

    let origin = match authorized.account_manager {
        Some(credential) => CredentialOrigin::AccountManager(credential),
        None => CredentialOrigin::UserApiKey,
    };

    authenticated_user(authorized.user_context, origin)
}

/// A user API key a middleware already resolved for this request
/// (`request_is_program`), so the route's own authorization reuses it rather
/// than looking the key up again. Only server code writes request
/// extensions, and the entry holds the key it resolved, so it never answers
/// for another key.
#[derive(Clone)]
pub(super) struct ResolvedUserApiKey {
    api_key: String,
    authorized: AuthorizedUserApiKey,
}

impl ResolvedUserApiKey {
    /// Resolve the request's user API key through the authorization service
    /// and keep the answer for the route. `None` when the request carries no
    /// key; the lookup's own error otherwise.
    pub(super) async fn resolve<Svc: MacroAuthorizationService>(
        parts: &mut Parts,
        service: &Svc,
    ) -> Option<Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>>> {
        let api_key = user_api_key(&parts.headers).ok()?;
        if let Some(authorized) = Self::cached(parts, &api_key) {
            return Some(Ok(authorized));
        }
        let resolved = service.authorize_user_api_key(&api_key).await;
        if let Ok(authorized) = &resolved {
            parts.extensions.insert(Self {
                api_key,
                authorized: authorized.clone(),
            });
        }
        Some(resolved)
    }

    fn cached(parts: &Parts, api_key: &str) -> Option<AuthorizedUserApiKey> {
        parts
            .extensions
            .get::<Self>()
            .filter(|resolved| resolved.api_key == api_key)
            .map(|resolved| resolved.authorized.clone())
    }
}

fn user_api_key(headers: &HeaderMap) -> Result<String, MacroAuthorizationRejection> {
    let header = headers
        .get(USER_API_KEY_HEADER)
        .ok_or_else(|| rejection("unauthorized"))?;
    let key = header.to_str().map_err(|_| rejection("unauthorized"))?;
    if key.trim().is_empty() {
        return Err(rejection("unauthorized"));
    }

    Ok(key.to_owned())
}

fn user_api_key_authorization_rejection(
    error: Report<MacroAuthorizationError>,
) -> MacroAuthorizationRejection {
    let rejection = match error.current_context() {
        MacroAuthorizationError::CredentialsExpired
        | MacroAuthorizationError::InvalidCredentials
        | MacroAuthorizationError::ActingUserNotAuthorized
        | MacroAuthorizationError::BotScopeNotAuthorized => rejection("unauthorized"),
        MacroAuthorizationError::Unavailable => {
            status_rejection(StatusCode::INTERNAL_SERVER_ERROR, "internal server error")
        }
    };
    log_authorization_failure(&error, "user api key authorization failed");
    rejection
}
