//! `AiBilling`: settling AI usage with Stripe, and subscription periods.

use ai_billing_core::BillingError;
use authentication_service_rpc::api::{
    MacroUserIdStr, StripeCustomerId, SubscriptionPeriod, SubscriptionScope,
};
use authentication_service_rpc::{AiBilling, ErrorCode, ErrorResponse};

use super::{AuthRpc, GithubAccounts, Settlement, SubscriptionPeriods};

#[cfg(test)]
mod test;

/// The answer to a failed billing request, by the same table as the REST
/// API's statuses (403 → `Forbidden`, 400 → `InvalidRequest`, 409 →
/// `Conflict`, 500 → `Internal`). A free plan (402 over REST) is refused as
/// `Forbidden`. Provider and storage failures are logged and answered without
/// their detail.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "served once the listener can build its TLS configuration"
    )
)]
fn billing_error(error: BillingError) -> ErrorResponse {
    let code = match &error {
        BillingError::NotPayer | BillingError::FreePlan => ErrorCode::Forbidden,
        BillingError::InvalidCreditAmount
        | BillingError::InvalidOverageLimit
        | BillingError::DirectUsageBillingDisabled
        | BillingError::InvalidAutoReload(_)
        | BillingError::NoStripeCustomer => ErrorCode::InvalidRequest,
        BillingError::CreditLimitExceeded { .. } | BillingError::PurchaseInProgress => {
            ErrorCode::Conflict
        }
        BillingError::Payment(_) | BillingError::Storage(_) | BillingError::Entitlement(_) => {
            tracing::error!(error = ?error, "ai billing request failed");
            return ErrorResponse::new(ErrorCode::Internal, "internal error");
        }
    };
    ErrorResponse::new(code, error.to_string())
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
