#[cfg(test)]
mod test;

use crate::api::context::{ApiContext, AuthorizationService};
use axum::{
    Json,
    extract::{self, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use macro_db_client::user::get::JwtUserInfo;
use shared_types::authentication::webhooks::populate_jwt::{
    PopulateJwtWebhook, PopulateJwtWebhookResponse,
};
use sqlx::PgPool;
use {
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
};

async fn populate_jwt_for_email(
    db: &PgPool,
    email: &str,
) -> anyhow::Result<PopulateJwtWebhookResponse> {
    let JwtUserInfo {
        id: user_id,
        organization_id,
        email: _,
        macro_user_id,
        signup_confirmed,
    } = macro_db_client::user::get::get_jwt_user_info_by_email(db, email).await?;

    // Belt-and-suspenders confirmation when `user.create.complete` was dropped
    // or not yet subscribed: minting a JWT proves FusionAuth holds this user,
    // so fail the JWT populate rather than minting claims while leaving
    // `signup_confirmed = false`. A zero-row update (Ok(false)) means another
    // request confirmed it first and succeeds cleanly.
    if !signup_confirmed {
        macro_db_client::macro_user::confirm_macro_user_signup(db, &macro_user_id.to_string())
            .await
            .inspect_err(|e| {
                tracing::error!(
                    macro_user_id = %macro_user_id,
                    error = ?e,
                    "unable to confirm macro user signup during JWT populate"
                );
            })?;
    }

    Ok(PopulateJwtWebhookResponse {
        user_id,
        organization_id,
        root_macro_id: Some(macro_user_id),
    })
}

/// Populate user jwt webhook
#[tracing::instrument(skip(ctx, req, _internal_authorization))]
pub async fn handler(
    State(ctx): State<ApiContext>,
    _internal_authorization: MacroAuthorizationExtractor<AuthorizationService, InternalOnly>,
    extract::Json(req): extract::Json<PopulateJwtWebhook>,
) -> Result<Response, Response> {
    let email = req.email.to_lowercase();

    tracing::trace!(email, "populating user");

    let response = populate_jwt_for_email(&ctx.db, &email).await.map_err(|e| {
        tracing::error!(email, "failed to get user info");
        (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
    })?;

    Ok((StatusCode::OK, Json(response)).into_response())
}
