//! Reads the subscription period through the authentication service, which
//! owns Stripe.

#[cfg(test)]
mod test;

use super::NoOpPaymentGateway;
use ai_billing_core::{
    BillingError, BillingPeriod, CreditCheckoutRequest, CreditReloadRequest, InvoicePayment,
    InvoiceVoid, OverageChargeRequest, PaymentGateway, Result, SubscriptionScope,
};
use authentication_service_rpc::AiBilling;
use authentication_service_rpc::api::{self, StripeCustomerId};
use authentication_service_rpc::client::AuthRpcClient;
use macro_uuid::Uuid;
use std::time::Duration;

/// The read sits on the AI request path and a failed read degrades to the
/// stored anchor, so it gets a third of the client's 15 s default.
const SUBSCRIPTION_PERIOD_TIMEOUT: Duration = Duration::from_secs(5);

/// What a failed read was doing.
const PERIOD_READ: &str = "reading the subscription period from the authentication service";

/// [`PaymentGateway`] for the document cognition service, which gates AI
/// requests but does not own Stripe. Reads the subscription period through the
/// authentication service's [`AiBilling`] API and refuses to pay like
/// [`NoOpPaymentGateway`].
#[derive(Clone)]
pub struct RpcPaymentGateway<Billing = AuthRpcClient> {
    billing: Billing,
}

impl RpcPaymentGateway {
    /// Read through `client`, each read bounded by
    /// [`SUBSCRIPTION_PERIOD_TIMEOUT`].
    pub fn new(client: &AuthRpcClient) -> Self {
        Self::over(client.with_timeout(SUBSCRIPTION_PERIOD_TIMEOUT))
    }
}

impl<Billing: AiBilling> RpcPaymentGateway<Billing> {
    /// Read through `billing` as it is.
    pub fn over(billing: Billing) -> Self {
        Self { billing }
    }
}

impl<Billing: AiBilling> PaymentGateway for RpcPaymentGateway<Billing> {
    async fn create_credit_checkout(&self, request: CreditCheckoutRequest) -> Result<String> {
        NoOpPaymentGateway.create_credit_checkout(request).await
    }

    async fn open_overage_invoice(&self, request: OverageChargeRequest) -> Result<String> {
        NoOpPaymentGateway.open_overage_invoice(request).await
    }

    async fn open_credit_reload_invoice(&self, request: CreditReloadRequest) -> Result<String> {
        NoOpPaymentGateway.open_credit_reload_invoice(request).await
    }

    async fn pay_overage_invoice(
        &self,
        charge_id: Uuid,
        invoice_id: &str,
        scope: SubscriptionScope,
    ) -> Result<InvoicePayment> {
        NoOpPaymentGateway
            .pay_overage_invoice(charge_id, invoice_id, scope)
            .await
    }

    async fn void_credit_invoice(&self, invoice_id: &str) -> Result<InvoiceVoid> {
        NoOpPaymentGateway.void_credit_invoice(invoice_id).await
    }

    async fn has_payment_method(
        &self,
        customer_id: &str,
        scope: SubscriptionScope,
    ) -> Result<bool> {
        NoOpPaymentGateway
            .has_payment_method(customer_id, scope)
            .await
    }

    async fn subscription_period(
        &self,
        customer_id: &str,
        scope: SubscriptionScope,
    ) -> Result<Option<BillingPeriod>> {
        let customer = StripeCustomerId::try_new(customer_id)
            .map_err(|e| BillingError::Payment(anyhow::Error::new(e).context(PERIOD_READ)))?;
        let scope = match scope {
            SubscriptionScope::Personal => api::SubscriptionScope::Personal,
            SubscriptionScope::Team { team_id } => api::SubscriptionScope::Team { team_id },
        };
        let period = self
            .billing
            .subscription_period(customer, scope)
            .await
            .map_err(|e| BillingError::Payment(anyhow::Error::new(e).context(PERIOD_READ)))?;
        Ok(period.map(|period| BillingPeriod {
            start: period.start,
            end: period.end,
        }))
    }
}
