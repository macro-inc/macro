use std::time::Duration;

use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use macro_authorization_inbound::{InternalOnly, MacroAuthorizationExtractor};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use shared_types::authentication::artifact_credential::{
    ArtifactCredentialRequest, ArtifactCredentialResponse,
};

use crate::{
    api::context::{ApiContext, AuthorizationService},
    domain::artifact_credentials::{self, ArtifactCredentialError},
};

/// Issues an artifact page's credential for the artifact domain, which has
/// already checked the person's level on the artifact: 400 for a lifetime
/// outside one to fifteen minutes or a malformed user id, 404 for an unknown
/// user.
#[tracing::instrument(skip_all)]
pub async fn handler(
    State(ctx): State<ApiContext>,
    _internal_authorization: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    Json(request): Json<ArtifactCredentialRequest>,
) -> Response {
    let Ok(user) = MacroUserIdStr::parse_from_str(&request.macro_user_id.to_lowercase())
        .map(CowLike::into_owned)
    else {
        return (StatusCode::BAD_REQUEST, "invalid macro user id").into_response();
    };
    let issued = ctx
        .artifact_credentials
        .issue(artifact_credentials::ArtifactCredentialRequest {
            user,
            artifact_id: request.artifact_id,
            scope: request.scope,
            lifetime: Duration::from_secs(request.lifetime_seconds),
        })
        .await;
    match issued {
        Ok(issued) => Json(ArtifactCredentialResponse {
            macro_api_token: issued.token,
            expires_at: issued.expires_at,
        })
        .into_response(),
        Err(error @ ArtifactCredentialError::InvalidLifetime) => {
            (StatusCode::BAD_REQUEST, error.to_string()).into_response()
        }
        Err(error @ ArtifactCredentialError::UnknownUser) => {
            (StatusCode::NOT_FOUND, error.to_string()).into_response()
        }
        Err(error @ ArtifactCredentialError::Internal(_)) => {
            tracing::error!(?error, "failed to issue an artifact credential");
            (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response()
        }
    }
}
