//! `AiBilling`: settling AI usage with Stripe, and subscription periods.

use ai_billing_core::BillingError;
use authentication_service_rpc::api::{
    MacroUserIdStr, StripeCustomerId, SubscriptionPeriod, SubscriptionScope,
};
use authentication_service_rpc::{AiBilling, ErrorCode, ErrorResponse};
use upstream_error::{UpstreamError, UpstreamFailure};

use super::{AuthRpc, GithubAccounts, Settlement, SubscriptionPeriods};

#[cfg(test)]
mod test;

/// The answer to a failed billing request, by the same table as the REST
/// API's statuses (403 → `Forbidden`, 400 → `InvalidRequest`, 409 →
/// `Conflict`, 500 → `Internal`). A free plan (402 over REST) is refused as
/// `Forbidden`. Stripe outages answer `Unavailable`. Provider and storage
/// details stay out of responses.
fn billing_error(error: BillingError) -> ErrorResponse {
    if let BillingError::Payment(cause) = &error
        && let Some(upstream) = stripe_outage(cause)
    {
        tracing::warn!(%upstream, "ai billing provider unavailable");
        return ErrorResponse::new(ErrorCode::Unavailable, upstream.to_string());
    }
    let code = match &error {
        BillingError::NotPayer | BillingError::FreePlan => ErrorCode::Forbidden,
        BillingError::InvalidCreditAmount
        | BillingError::InvalidOverageLimit
        | BillingError::DirectUsageBillingDisabled
        | BillingError::InvalidAutoReload(_)
        | BillingError::NoStripeCustomer => ErrorCode::InvalidRequest,
        BillingError::CreditLimitExceeded { .. }
        | BillingError::PurchaseInProgress
        | BillingError::CreditGrantPayerMismatch => ErrorCode::Conflict,
        BillingError::Payment(_) | BillingError::Storage(_) | BillingError::Entitlement(_) => {
            tracing::error!(error = ?error, "ai billing request failed");
            return ErrorResponse::new(ErrorCode::Internal, "internal error");
        }
    };
    ErrorResponse::new(code, error.to_string())
}

/// The payment gateway preserves the SDK error in its payment failure.
fn stripe_outage(cause: &anyhow::Error) -> Option<UpstreamError> {
    let failure = match cause.downcast_ref::<stripe::StripeError>()? {
        stripe::StripeError::ClientError(_) | stripe::StripeError::Timeout => {
            UpstreamFailure::Unavailable
        }
        stripe::StripeError::Stripe(error) => UpstreamFailure::from_status(
            reqwest::StatusCode::from_u16(error.http_status).ok()?,
            &reqwest::header::HeaderMap::new(),
        )?,
        _ => return None,
    };
    Some(UpstreamError {
        service: "Stripe",
        failure,
    })
}

impl<Github, Billing, Payments> AiBilling for AuthRpc<Github, Billing, Payments>
where
    Github: GithubAccounts,
    Billing: Settlement,
    Payments: SubscriptionPeriods,
{
    type Error = ErrorResponse;

    #[tracing::instrument(skip_all)]
    async fn settle(&self, user: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        match self.billing.settle_payer(&user).await {
            // A declined card is reported through the payer's snapshot, not to
            // the internal caller.
            Ok(()) | Err(BillingError::Payment(_) | BillingError::NoStripeCustomer) => Ok(()),
            Err(error) => Err(billing_error(error)),
        }
    }

    #[tracing::instrument(skip_all)]
    async fn subscription_period(
        &self,
        customer: StripeCustomerId,
        scope: SubscriptionScope,
    ) -> Result<Option<SubscriptionPeriod>, ErrorResponse> {
        let scope = match scope {
            SubscriptionScope::Personal => ai_billing_core::SubscriptionScope::Personal,
            SubscriptionScope::Team { team_id } => {
                ai_billing_core::SubscriptionScope::Team { team_id }
            }
        };
        let period = self
            .payments
            .current_period(customer.as_str(), scope)
            .await
            .map_err(billing_error)?;
        Ok(period.map(|period| SubscriptionPeriod {
            start: period.start,
            end: period.end,
        }))
    }
}
