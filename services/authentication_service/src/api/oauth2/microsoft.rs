use crate::account_link_state::LinkProvider;
use crate::api::{
    context::ApiContext,
    oauth2::{
        LinkFailure, OAuthState, account_link::build_callback_redirect, link_failure_response,
    },
};
use crate::domain::microsoft::MicrosoftAuthError;
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use shared_types::response::ErrorResponse;
use uuid::Uuid;

#[cfg(test)]
mod test;

pub(in crate::api::oauth2) async fn handler(
    ctx: &ApiContext,
    code: &str,
    state: &OAuthState,
) -> Result<Response, Response> {
    let id = state
        .link_id
        .ok_or_else(|| error_response(MicrosoftAuthError::InvalidAttempt))?;
    let service = ctx.microsoft_auth.as_ref().ok_or_else(|| {
        failure_response(
            state.original_url.as_deref(),
            &id,
            MicrosoftAuthError::NotConfigured,
        )
    })?;
    let completed = service
        .complete_link(id, &state.identity_provider_id, code)
        .await
        .map_err(|error| failure_response(state.original_url.as_deref(), &id, error))?;
    match completed.return_uri {
        Some(uri) => build_callback_redirect(&uri, &id, &completed.completion)
            .map_err(IntoResponse::into_response),
        // Without a return URL the token has nowhere to go, so this attempt
        // cannot be finished; every app connect passes one.
        None => Ok(StatusCode::OK.into_response()),
    }
}

/// What the app tells the person about a link that failed after Microsoft's
/// consent.
fn link_failure(error: &MicrosoftAuthError) -> LinkFailure {
    match error {
        // The attempt could not be claimed or completed: it expired, was
        // already used, or a newer connect released it while this callback ran.
        MicrosoftAuthError::InvalidAttempt => LinkFailure::Lapsed,
        // Microsoft's consent has no per-permission choice: a grant without
        // the mailbox permissions comes from the organization's policy.
        MicrosoftAuthError::MissingPermissions => LinkFailure::AdminConsentRequired,
        MicrosoftAuthError::OwnershipConflict => LinkFailure::IdentityConflict,
        MicrosoftAuthError::PaymentRequired
        | MicrosoftAuthError::NotConfigured
        | MicrosoftAuthError::TooManyAttempts { .. }
        | MicrosoftAuthError::ReauthorizationRequired
        | MicrosoftAuthError::Busy
        | MicrosoftAuthError::Unavailable
        | MicrosoftAuthError::InvalidIdentity => LinkFailure::Failed,
    }
}

/// Sends a link that failed after Microsoft's consent back to the app that
/// started it, which explains it; the error body is for a link without a
/// return URL.
fn failure_response(original_url: Option<&str>, id: &Uuid, error: MicrosoftAuthError) -> Response {
    let failure = link_failure(&error);
    tracing::warn!(
        link_id = %id,
        error = %error,
        outcome = failure.as_str(),
        "Outlook link failed after consent"
    );
    link_failure_response(original_url, id, LinkProvider::Microsoft, failure)
        .unwrap_or_else(|| error_response(error))
}

fn error_response(error: MicrosoftAuthError) -> Response {
    let status = match error {
        MicrosoftAuthError::InvalidAttempt | MicrosoftAuthError::InvalidIdentity => {
            StatusCode::BAD_REQUEST
        }
        MicrosoftAuthError::OwnershipConflict => StatusCode::CONFLICT,
        MicrosoftAuthError::MissingPermissions => StatusCode::FORBIDDEN,
        MicrosoftAuthError::NotConfigured => StatusCode::NOT_FOUND,
        _ => StatusCode::SERVICE_UNAVAILABLE,
    };
    (
        status,
        Json(ErrorResponse {
            message: error.to_string().into(),
        }),
    )
        .into_response()
}
