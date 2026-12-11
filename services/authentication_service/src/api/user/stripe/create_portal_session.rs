use axum::{Json, extract::State};
use serde::Deserialize;
use utoipa::ToSchema;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::NotAccountManager, macro_authorization_inbound::UserOrInternal,
};

use super::{StripeOperationError, StripeSessionResponse};
use crate::api::context::{ApiContext, AuthorizationService};
use shared_types::response::ErrorResponse;

/// Request body for creating a Stripe portal session
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatePortalSessionRequest {
    /// The URL to redirect to after leaving the portal
    pub return_url: String,
}

/// Creates a Stripe billing portal session.
#[utoipa::path(
    post,
    path = "/user/stripe/portal",
    operation_id = "create_portal_session",
    request_body = CreatePortalSessionRequest,
    responses(
        (status = 200, body = StripeSessionResponse),
        (status = 400, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip(ctx, authorization), err, fields(fusionauth_user_id = %authorization.authorization.user.user_context.fusion_user_id))]
pub async fn create_portal_session(
    State(ctx): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<
        AuthorizationService,
        NotAccountManager<UserOrInternal>,
    >,
    Json(req): Json<CreatePortalSessionRequest>,
) -> Result<Json<StripeSessionResponse>, StripeOperationError> {
    // Get the stripe customer ID from the database
    let stripe_customer_id = macro_db_client::user::get::get_stripe_customer_id_by_user_id(
        &ctx.db,
        &authorization.authorization.user.macro_user_id,
    )
    .await?
    .ok_or(StripeOperationError::MissingStripeId)?;

    let customer_id: stripe::CustomerId = stripe_customer_id.parse()?;

    // Create the billing portal session
    let mut params = stripe::CreateBillingPortalSession::new(customer_id);
    params.return_url = Some(req.return_url.as_str());

    let session = stripe::BillingPortalSession::create(&ctx.stripe_client, params).await?;

    // Validate but return the exact URL Stripe gave us — session URLs are signed/opaque
    // and `Url::parse(...).to_string()` can normalize in ways that break the signature.
    url::Url::parse(&session.url).map_err(|_| StripeOperationError::UnexpectedStripeResponse)?;

    Ok(Json(StripeSessionResponse { url: session.url }))
}
