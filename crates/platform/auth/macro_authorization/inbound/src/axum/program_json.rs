//! Rewrite what a program reads from a route, leaving people's responses alone.

use ::axum::{body::Body, extract::Request, http::header, middleware::Next, response::Response};

use super::MacroAuthorizationState;
use super::user_api_key::ResolvedUserApiKey;

#[cfg(test)]
mod test;
#[cfg(doc)]
use crate::is_program_run;
use macro_authorization_core::models::MacroAuthorizationError;
use macro_authorization_core::ports::MacroAuthorizationService;

/// Whether a request is a program's ([`is_program_run`]): the code-mode
/// runtime's header, a Macro API JWT signed for an agent, a routine run or
/// an artifact's page, or an account manager's credential: a legacy manager
/// key, or an agent's own key acting by delegation (the account manager
/// grant header beside it).
///
/// This reads the request's credential once, through the cached
/// [`macro_auth::credential::request_credential`] the route's own
/// authentication uses. A user token's signature says whether it signs a
/// program, with no database lookup. A user API key may be an account
/// manager's (both are `mak_` keys), which only its lookup tells, so the
/// key is resolved through the authorization service and the answer kept on
/// the request for the route's own authorization, which then doesn't look
/// it up again. Bot, harness and internal credentials carry no program
/// claims. A credential that does not verify counts as none; the route
/// rejects it. A key lookup that fails for any other reason counts as a
/// program, so an outage never shows a manager what a person would see.
pub async fn request_is_program<Svc: MacroAuthorizationService>(
    request: Request,
    authorization: &MacroAuthorizationState<Svc>,
) -> (Request, bool) {
    if request.headers().contains_key(super::CODE_EXECUTION_HEADER) {
        return (request, true);
    }
    let (mut parts, body) = request.into_parts();
    let credential = match macro_auth::credential::request_credential(&mut parts) {
        // An agent acting for a managed account by delegation is a program
        // whatever its grant, decided with no lookup: an invalid grant is
        // refused by the route, and the agent's own key never answers here.
        Ok(macro_auth::credential::RequestCredential {
            account_manager_grant: Some(_),
            ..
        }) => return (Request::from_parts(parts, body), true),
        Ok(credential) => Some(credential.kind),
        Err(_) => None,
    };
    let program = match credential {
        Some(macro_auth::credential::CredentialKind::UserToken { token, .. }) => authorization
            .service
            .authorize_identity(&token)
            .await
            .is_ok_and(|credential| {
                credential.identity.agent_id.is_some()
                    || credential.identity.routine_id.is_some()
                    || credential.identity.artifact_id.is_some()
            }),
        Some(macro_auth::credential::CredentialKind::UserApiKey) => {
            match ResolvedUserApiKey::resolve(&mut parts, authorization.service.as_ref()).await {
                Some(Ok(authorized)) => authorized.account_manager.is_some(),
                Some(Err(error)) => !matches!(
                    error.current_context(),
                    MacroAuthorizationError::InvalidCredentials
                        | MacroAuthorizationError::CredentialsExpired
                ),
                None => false,
            }
        }
        _ => false,
    };
    (Request::from_parts(parts, body), program)
}

/// `application/json` or a structured `application/*+json` type.
fn is_json(content_type: &str) -> bool {
    let media = content_type.split(';').next().unwrap_or_default().trim();
    let media = media.to_ascii_lowercase();
    media == "application/json" || (media.starts_with("application/") && media.ends_with("+json"))
}

/// Middleware body: for a program's request, run `rewrite` over a JSON
/// response before the program reads it. Other responses, and every
/// response to a person, pass through unchanged.
pub async fn rewrite_program_json<Svc: MacroAuthorizationService>(
    authorization: MacroAuthorizationState<Svc>,
    request: Request,
    next: Next,
    rewrite: fn(&mut serde_json::Value),
) -> Response {
    let (request, program) = request_is_program(request, &authorization).await;
    let response = next.run(request).await;
    let json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(is_json);
    if !program || !json {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    // The rewritten body has its own length and validator.
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.remove(header::ETAG);
    let Ok(bytes) = ::axum::body::to_bytes(body, usize::MAX).await else {
        tracing::warn!("could not read a response to rewrite for a program");
        parts.status = ::axum::http::StatusCode::INTERNAL_SERVER_ERROR;
        return Response::from_parts(parts, Body::empty());
    };
    let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    rewrite(&mut value);
    Response::from_parts(parts, Body::from(value.to_string()))
}
