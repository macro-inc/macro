use axum::{
    Json,
    extract::{self, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use shared_types::response::ErrorResponse;
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

use crate::api::context::{ApiContext, AuthorizationService};
use crate::rpc::account_links::{RelocateInboxGrantError, relocate_inbox_grant};

#[derive(serde::Deserialize, Debug)]
pub struct RelocateInboxGrantRequest {
    /// The shared mailbox address whose grant should move to a dedicated user.
    pub email: String,
    /// The connector whose FusionAuth user currently holds the mailbox's Google grant.
    pub owner_fusionauth_user_id: String,
    /// When set, the dedicated user is created with this id, keeping the FusionAuth id
    /// aligned with the mailbox's minted `macro_user.id`.
    #[serde(default)]
    pub desired_user_id: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, utoipa::ToSchema)]
pub struct RelocateInboxGrantResponse {
    /// The dedicated FusionAuth user that now holds the mailbox grant.
    pub shared_fusionauth_user_id: String,
}

/// Moves a shared mailbox's Google grant onto a dedicated, deactivated FusionAuth user;
/// see [`crate::rpc::account_links::relocate_inbox_grant`].
#[tracing::instrument(skip_all)]
pub async fn handler(
    State(ctx): State<ApiContext>,
    _internal_authorization: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    extract::Json(RelocateInboxGrantRequest {
        email,
        owner_fusionauth_user_id,
        desired_user_id,
    }): extract::Json<RelocateInboxGrantRequest>,
) -> Result<Response, Response> {
    let shared_user_id = relocate_inbox_grant(
        &ctx.auth_client,
        &email,
        &owner_fusionauth_user_id,
        desired_user_id.as_deref(),
    )
    .await
    .map_err(|error| {
        let status = match &error {
            RelocateInboxGrantError::NoOwnerGrant => StatusCode::NOT_FOUND,
            RelocateInboxGrantError::Failed(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (
            status,
            Json(ErrorResponse {
                message: error.to_string().into(),
            }),
        )
            .into_response()
    })?;
    Ok((
        StatusCode::OK,
        Json(RelocateInboxGrantResponse {
            shared_fusionauth_user_id: shared_user_id,
        }),
    )
        .into_response())
}
