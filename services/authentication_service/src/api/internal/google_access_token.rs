use axum::{
    Json,
    extract::{self, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use fusionauth::FusionAuthClient;
use shared_types::response::ErrorResponse;
use std::sync::Arc;
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use crate::api::context::AuthorizationService;
use crate::rpc::provider_tokens::{GoogleTokenError, google_access_token};

#[cfg(test)]
mod test;

#[derive(serde::Deserialize, Debug)]
pub struct GoogleAccessTokenParams {
    fusionauth_user_id: String,
    /// The linked Google account's email — what FusionAuth stores as
    /// `display_name` on the IdP link. Discriminates one Google account from
    /// another when the FA user has multiple Google IdP links.
    email: String,
}

/// Gets link between user and identity provider
#[tracing::instrument(skip_all)]
pub async fn handler(
    State(auth_client): State<Arc<FusionAuthClient>>,
    _internal_authorization: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    extract::Query(params): extract::Query<GoogleAccessTokenParams>,
) -> Result<Response, Response> {
    google_access_token(&auth_client, &params.fusionauth_user_id, &params.email)
        .await
        .map(|token| (StatusCode::OK, Json(token)).into_response())
        .map_err(error_response)
}

/// The REST answer to `error`: 404 when there is no grant, 403 when Google
/// refused it, 502/503 for an upstream outage, 500 otherwise.
fn error_response(error: GoogleTokenError) -> Response {
    let status = match &error {
        GoogleTokenError::Upstream(upstream) => return upstream.into_response(),
        GoogleTokenError::NoLink => StatusCode::NOT_FOUND,
        GoogleTokenError::Refused => StatusCode::FORBIDDEN,
        GoogleTokenError::ProviderLookup | GoogleTokenError::Links | GoogleTokenError::Refresh => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (
        status,
        Json(ErrorResponse {
            message: error.to_string().into(),
        }),
    )
        .into_response()
}
