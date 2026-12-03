use crate::{
    outbound::subscription_checkout::StripeCheckoutError,
    service::subscription_checkout::CheckoutError,
};
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use {entity_access_core::models::TeamRole, entity_access_core::models::UserTeamInfo};
use roles_and_permissions_core::model::UserRolesAndPermissionsError;
use serde::Serialize;
use shared_types::response::ErrorResponse;
use stripe::{ParseIdError, StripeError};
use {teams_core::model::CustomerError, teams_core::model::SetTeamMemberPlanError};
use {teams_outbound::sdk::PlanPrices, teams_outbound::sdk::SeatPrices};
use thiserror::Error;
use utoipa::ToSchema;

/// The paid plans a customer can subscribe to. One seat's plan; a team may
/// mix them.
pub use teams_core::model::SeatPlan as PaidPlan;

/// Nobody on a team pays for a plan of their own: on a team, only its owner
/// buys or changes a plan, and that plan is the team's.
pub fn refuse_team_member_purchase(
    team: Option<&UserTeamInfo>,
) -> Result<(), StripeOperationError> {
    match team {
        Some(team) if team.role != TeamRole::Owner => Err(StripeOperationError::TeamOwnerBills),
        _ => Ok(()),
    }
}

/// The configured Stripe price ids behind each paid plan's per-seat
/// subscription item. Blank values count as unset.
#[derive(Debug, Clone, Default)]
pub struct StripePrices {
    /// Premium seat price, monthly (`STRIPE_PRICE_ID`).
    pub premium: String,
    /// The original $200/month Max price (`STRIPE_MAX_PRICE_ID`): sold until
    /// `max_monthly` is set, then kept only for its subscribers.
    pub max: Option<String>,
    /// Month-to-month Max price (`STRIPE_MAX_MONTHLY_PRICE_ID`).
    pub max_monthly: Option<String>,
    /// Annual Max price (`STRIPE_MAX_YEARLY_PRICE_ID`).
    pub max_yearly: Option<String>,
    /// Month-to-month Business price (`STRIPE_BUSINESS_MONTHLY_PRICE_ID`).
    pub business_monthly: Option<String>,
    /// Annual Business price (`STRIPE_BUSINESS_YEARLY_PRICE_ID`).
    pub business_yearly: Option<String>,
}

impl StripePrices {
    /// The same prices, for the teams crate's per-plan seat items.
    pub fn seat_prices(&self) -> anyhow::Result<SeatPrices> {
        let price = |id: &Option<String>| {
            id.as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(crate::config::configured_price_id)
                .transpose()
        };
        let business_yearly = price(&self.business_yearly)?;
        let max_yearly = price(&self.max_yearly)?;
        // An annual team has no Pro seats, so its joining members start on
        // Business: annual Max needs annual Business sold beside it.
        anyhow::ensure!(
            business_yearly.is_some() == max_yearly.is_some(),
            "STRIPE_BUSINESS_YEARLY_PRICE_ID and STRIPE_MAX_YEARLY_PRICE_ID must be set together"
        );
        let original_max = price(&self.max)?;
        let max_monthly = price(&self.max_monthly)?;
        // A new monthly Max price retires the original one from sale; its
        // subscribers keep being billed at it.
        let (max_monthly, max_legacy) = match max_monthly {
            Some(monthly) => (Some(monthly), original_max.into_iter().collect()),
            None => (original_max, Vec::new()),
        };
        Ok(SeatPrices {
            premium: PlanPrices {
                monthly: Some(crate::config::configured_price_id(&self.premium)?),
                ..Default::default()
            },
            business: PlanPrices {
                monthly: price(&self.business_monthly)?,
                yearly: business_yearly,
                legacy: Vec::new(),
            },
            max: PlanPrices {
                monthly: max_monthly,
                yearly: max_yearly,
                legacy: max_legacy,
            },
        })
    }
}

/// Shared error type for Stripe operations
#[derive(Debug, Error)]
pub enum StripeOperationError {
    #[error("Failed to parse user id")]
    ParseId(#[from] macro_user_id::error::ParseErr),
    #[error("Internal server error")]
    DbErr(#[from] sqlx::Error),
    #[error("User does not have a stripe id")]
    MissingStripeId,
    #[error("Invalid stripe id")]
    StripeIdParse(#[from] ParseIdError),
    #[error("Internal stripe error")]
    StripeErr(#[from] StripeError),
    #[error("Invalid promo code")]
    PromoCodeNotFound,
    #[error("Internal server error")]
    UnexpectedStripeResponse,
    #[error("The 30-day trial is only available for your first Premium subscription")]
    TrialUnavailable,
    #[error("Checkout changed in another tab. Please try again.")]
    CheckoutConflict,
    #[error("Could not create checkout")]
    CheckoutGateway(StripeCheckoutError),
    #[error("You already have a subscription. Open Manage in Settings → Billing to update it.")]
    AlreadySubscribed,
    #[error("Teams service error")]
    TeamsErr(#[from] teams_core::model::TeamError),
    #[error("Roles and permissions error")]
    RolesErr(#[from] UserRolesAndPermissionsError),
    #[error("This plan is not available yet")]
    PlanUnavailable,
    #[error("No active subscription")]
    NoSubscription,
    #[error("More than one active subscription; contact support to change plans")]
    AmbiguousSubscription,
    #[error("Plan change gateway failed")]
    PlanChangeGateway(anyhow::Error),
    #[error("Only team admins can change plans on a team")]
    NotTeamAdmin,
    #[error("Your team's owner manages billing for the whole team")]
    TeamOwnerBills,
    #[error("Team plan change failed")]
    TeamPlanErr(#[from] SetTeamMemberPlanError),
}

impl IntoResponse for StripeOperationError {
    fn into_response(self) -> Response {
        let status = match &self {
            // ParseId and StripeIdParse come from trusted server-side sources (JWT-populated
            // user id, DB-stored Stripe customer id) — a parse failure is a server/auth
            // misconfiguration, not bad client input. Map to 500 so metrics don't blame callers.
            StripeOperationError::ParseId(_) => StatusCode::INTERNAL_SERVER_ERROR,
            StripeOperationError::PlanChangeGateway(_) => StatusCode::INTERNAL_SERVER_ERROR,
            StripeOperationError::DbErr(_) => StatusCode::INTERNAL_SERVER_ERROR,
            StripeOperationError::MissingStripeId => StatusCode::BAD_REQUEST,
            StripeOperationError::StripeIdParse(_) => StatusCode::INTERNAL_SERVER_ERROR,
            StripeOperationError::StripeErr(_) => StatusCode::INTERNAL_SERVER_ERROR,
            StripeOperationError::PromoCodeNotFound => StatusCode::NOT_FOUND,
            StripeOperationError::UnexpectedStripeResponse => StatusCode::INTERNAL_SERVER_ERROR,
            StripeOperationError::CheckoutConflict => StatusCode::CONFLICT,
            StripeOperationError::AlreadySubscribed => StatusCode::CONFLICT,
            StripeOperationError::TrialUnavailable => StatusCode::CONFLICT,
            StripeOperationError::CheckoutGateway(_) => StatusCode::INTERNAL_SERVER_ERROR,
            StripeOperationError::TeamsErr(_) => StatusCode::INTERNAL_SERVER_ERROR,
            StripeOperationError::RolesErr(_) => StatusCode::INTERNAL_SERVER_ERROR,
            StripeOperationError::PlanUnavailable => StatusCode::BAD_REQUEST,
            StripeOperationError::NoSubscription => StatusCode::NOT_FOUND,
            StripeOperationError::AmbiguousSubscription => StatusCode::CONFLICT,
            StripeOperationError::NotTeamAdmin => StatusCode::FORBIDDEN,
            StripeOperationError::TeamOwnerBills => StatusCode::CONFLICT,
            StripeOperationError::TeamPlanErr(e) => match e {
                SetTeamMemberPlanError::TeamNotPaying => StatusCode::PAYMENT_REQUIRED,
                SetTeamMemberPlanError::SeatIncluded => StatusCode::CONFLICT,
                SetTeamMemberPlanError::CustomerError(CustomerError::PlanUnavailable(_)) => {
                    StatusCode::BAD_REQUEST
                }
                SetTeamMemberPlanError::TeamError(_)
                | SetTeamMemberPlanError::CustomerError(_)
                | SetTeamMemberPlanError::RolesError(_)
                | SetTeamMemberPlanError::UsageReset(_) => StatusCode::INTERNAL_SERVER_ERROR,
            },
        };
        (
            status,
            Json(ErrorResponse {
                message: self.to_string().into(),
            }),
        )
            .into_response()
    }
}

/// Response containing the Stripe session URL
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StripeSessionResponse {
    /// The URL to redirect the user to
    pub url: String,
}

#[cfg(test)]
mod test;

impl From<CheckoutError<StripeCheckoutError>> for StripeOperationError {
    fn from(error: CheckoutError<StripeCheckoutError>) -> Self {
        match error {
            CheckoutError::MissingCustomer => Self::MissingStripeId,
            CheckoutError::AlreadySubscribed => Self::AlreadySubscribed,
            CheckoutError::TrialUnavailable => Self::TrialUnavailable,
            CheckoutError::PlanUnavailable => Self::PlanUnavailable,
            CheckoutError::PromoCodeNotFound => Self::PromoCodeNotFound,
            CheckoutError::Gateway(StripeCheckoutError::TrialUnavailable) => Self::TrialUnavailable,
            CheckoutError::Gateway(StripeCheckoutError::ExistingSubscription) => {
                Self::AlreadySubscribed
            }
            CheckoutError::Gateway(StripeCheckoutError::CheckoutConflict) => Self::CheckoutConflict,
            CheckoutError::Gateway(error) => Self::CheckoutGateway(error),
        }
    }
}

impl From<crate::service::subscription_plan::PlanChangeError> for StripeOperationError {
    fn from(error: crate::service::subscription_plan::PlanChangeError) -> Self {
        use crate::service::subscription_plan::PlanChangeError as E;
        match error {
            E::MissingCustomer => Self::MissingStripeId,
            E::NoSubscription => Self::NoSubscription,
            E::AmbiguousSubscription => Self::AmbiguousSubscription,
            E::PlanUnavailable => Self::PlanUnavailable,
            E::Gateway(error) => Self::PlanChangeGateway(error),
        }
    }
}
