use crate::service::subscription_checkout::CheckoutRequest;
use crate::service::subscription_status::billing::BillingInterval;
use axum::{Json, extract::State};
use entity_access_core::models::OwnerTeamRole;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::OptionalMacroUserTeamExtractorV2;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;
use teams_core::model::BillingCadence;
use teams_core::team_repo::TeamService;
use utoipa::ToSchema;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::NotAccountManager, macro_authorization_inbound::UserOrInternal,
};

use super::{PaidPlan, StripeOperationError, refuse_team_member_purchase};
use crate::api::context::{ApiContext, AuthorizationService};
use shared_types::response::ErrorResponse;

/// Tracking metadata for conversion attribution
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutSessionMetadata {
    /// Google Analytics client ID for conversion tracking
    pub ga_client_id: Option<String>,
    /// Meta (Facebook) browser ID from _fbp cookie
    pub fbp: Option<String>,
    /// Meta (Facebook) click ID from _fbc cookie
    pub fbc: Option<String>,
}

/// Request body for creating a Stripe checkout session
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateCheckoutSessionV2Request {
    /// The URL to redirect to on successful checkout
    pub success_url: String,
    /// The URL to redirect to if checkout is cancelled
    pub cancel_url: String,
    /// Optional discount/promo code to apply
    pub discount: Option<String>,
    /// Tracking metadata for conversion attribution
    #[serde(default)]
    pub metadata: CheckoutSessionMetadata,
    /// The plan to subscribe to. Defaults to Premium.
    #[serde(default)]
    pub plan: Option<PaidPlan>,
    /// How often the subscription bills. Defaults to monthly. Premium is
    /// sold monthly only; Business and Max are sold monthly or annually.
    #[serde(default)]
    pub interval: Option<BillingInterval>,
    /// Request the automatic, first-subscription 30-day Premium trial.
    #[serde(default)]
    pub onboarding_trial: bool,
}

/// Hosted checkout with the billing terms the server actually granted.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutSessionV2Response {
    /// The opaque URL returned by Stripe.
    pub url: String,
    /// Trial duration, absent for an immediately paid checkout.
    pub trial_days: Option<u8>,
}

/// Creates a Stripe checkout session for the user to subscribe.
#[utoipa::path(
    post,
    path = "/user/stripe/checkoutv2",
    operation_id = "create_checkout_session_v2",
    request_body = CreateCheckoutSessionV2Request,
    responses(
        (status = 200, body = CheckoutSessionV2Response),
        (status = 400, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 409, description = "An open checkout changed, a subscription already exists, or the caller is on a team they do not own", body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    )
)]
#[tracing::instrument(skip(ctx, user, optional_team), err, fields(seats = tracing::field::Empty))]
pub async fn create_checkout_session<Eas: EntityAccessService>(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, NotAccountManager<UserOrInternal>>,
    optional_team: OptionalMacroUserTeamExtractorV2<OwnerTeamRole, Eas, AuthorizationService>,
    Json(req): Json<CreateCheckoutSessionV2Request>,
) -> Result<Json<CheckoutSessionV2Response>, StripeOperationError> {
    // Build subscription metadata from optional tracking fields
    let mut metadata = std::collections::HashMap::new();
    let mut seats = NonZeroU64::MIN;

    // A team owner buys the plan for the whole team: one seat per member, so
    // no member stays free on a paid team. The subscription carries the team.
    if let Some(team) = optional_team.entity_access_receipt {
        let team_id = team.entity().entity_id.clone();
        let team_uuid = uuid::Uuid::parse_str(&team_id)
            .map_err(|error| StripeOperationError::TeamsErr(anyhow::Error::from(error).into()))?;
        seats = NonZeroU64::new(ctx.teams_service.billable_seat_count(&team_uuid).await?)
            .unwrap_or(NonZeroU64::MIN);
        tracing::Span::current().record("seats", seats.get());
        metadata.insert("team_id".to_string(), team_id);

        metadata.insert(
            "owner_id".to_string(),
            user.authorization.user.macro_user_id.to_string(),
        );
    } else {
        refuse_team_member_purchase(
            ctx.entity_access_service
                .get_user_team(&user.authorization.user.macro_user_id)
                .await
                .map_err(|e| StripeOperationError::TeamsErr(e.into()))?
                .as_ref(),
        )?;
    }

    if let Some(ga_client_id) = req.metadata.ga_client_id {
        metadata.insert("ga_client_id".to_string(), ga_client_id);
    }
    if let Some(fbp) = req.metadata.fbp {
        metadata.insert("fbp".to_string(), fbp);
    }
    if let Some(fbc) = req.metadata.fbc {
        metadata.insert("fbc".to_string(), fbc);
    }

    let checkout = ctx
        .subscription_checkout
        .create(CheckoutRequest {
            user_id: user.authorization.user.macro_user_id.clone(),
            plan: req.plan.unwrap_or(PaidPlan::Premium),
            interval: match req.interval.unwrap_or(BillingInterval::Month) {
                BillingInterval::Month => BillingCadence::Month,
                BillingInterval::Year => BillingCadence::Year,
            },
            seats,
            onboarding_trial: req.onboarding_trial,
            success_url: req.success_url,
            cancel_url: req.cancel_url,
            discount: req.discount,
            metadata,
        })
        .await?;
    Ok(Json(CheckoutSessionV2Response {
        url: checkout.url,
        trial_days: checkout.trial_days,
    }))
}
