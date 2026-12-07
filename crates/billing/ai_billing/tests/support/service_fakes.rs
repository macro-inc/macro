//! Existing pure service fixtures shared by core and adapter tests.
use ai_billing_core::{models::*, ports::*};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use macro_uuid::Uuid;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

pub(crate) fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).unwrap()
}

#[derive(Clone, Default)]
pub(crate) struct FakeEntitlements {
    pub(crate) by_user: Arc<Mutex<HashMap<String, Entitlement>>>,
    pub(crate) customers: Arc<Mutex<HashMap<String, String>>>,
    pub(crate) payers: Arc<Mutex<HashMap<Uuid, MacroUserIdStr<'static>>>>,
    pub(crate) fail_entitlement: Arc<Mutex<bool>>,
}

impl FakeEntitlements {
    pub(crate) fn with(self, ent: Entitlement) -> Self {
        self.set(ent);
        self
    }
    pub(crate) fn set(&self, ent: Entitlement) {
        let mut by_user = self.by_user.lock().unwrap();
        for (index, user) in ent.billed_users.iter().enumerate() {
            let mut resolved = ent.clone();
            resolved.tier = ent.seat_tiers.get(index).copied().unwrap_or(ent.tier);
            resolved.scope = match &ent.scope {
                PayerScope::TeamOwner { team_id } | PayerScope::TeamMember { team_id } => {
                    if user.as_ref() == ent.payer.as_ref() {
                        PayerScope::TeamOwner { team_id: *team_id }
                    } else {
                        PayerScope::TeamMember { team_id: *team_id }
                    }
                }
                PayerScope::Personal => PayerScope::Personal,
            };
            by_user.insert(user.to_string(), resolved);
        }
    }
    pub(crate) fn with_customer(self, u: &MacroUserIdStr<'_>, customer: &str) -> Self {
        self.customers
            .lock()
            .unwrap()
            .insert(u.to_string(), customer.to_string());
        self
    }
    pub(crate) fn payer_for_team(self, team_id: Uuid, payer: MacroUserIdStr<'static>) -> Self {
        self.payers.lock().unwrap().insert(team_id, payer);
        self
    }
}

impl EntitlementSource for FakeEntitlements {
    async fn entitlement(&self, user: &MacroUserIdStr<'_>) -> Result<Entitlement> {
        if *self.fail_entitlement.lock().unwrap() {
            return Err(BillingError::Entitlement(anyhow::anyhow!(
                "roles unavailable"
            )));
        }
        Ok(self
            .by_user
            .lock()
            .unwrap()
            .get(user.as_ref())
            .cloned()
            .unwrap_or_else(|| Entitlement::personal(user.clone().into_owned(), PlanTier::Free)))
    }
    async fn stripe_customer_id(&self, user: &MacroUserIdStr<'_>) -> Result<Option<String>> {
        Ok(self.customers.lock().unwrap().get(user.as_ref()).cloned())
    }
    async fn team_payer(&self, team_id: Uuid) -> Result<Option<MacroUserIdStr<'static>>> {
        Ok(self.payers.lock().unwrap().get(&team_id).cloned())
    }
}

/// How the fake provider answers the next payment attempts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PayOutcome {
    #[default]
    Paid,
    /// Card declined: the invoice stays open for Stripe's retries.
    Declined,
    /// The card needs 3-D Secure: the invoice stays open.
    AuthenticationRequired,
    /// The invoice was voided in Stripe.
    Uncollectible,
    /// The provider could not be reached.
    Error,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum PeriodReply {
    #[default]
    Missing,
    Found(BillingPeriod),
    Failed,
}

#[derive(Clone, Default)]
pub(crate) struct FakePayments {
    pub(crate) fail_open: Arc<Mutex<bool>>,
    pub(crate) pay_outcome: Arc<Mutex<PayOutcome>>,
    pub(crate) checkouts: Arc<Mutex<Vec<CreditCheckoutRequest>>>,
    pub(crate) opened: Arc<Mutex<Vec<OverageChargeRequest>>>,
    pub(crate) opened_reloads: Arc<Mutex<Vec<CreditReloadRequest>>>,
    pub(crate) payments: Arc<Mutex<Vec<(Uuid, String)>>>,
    pub(crate) period_reply: Arc<Mutex<PeriodReply>>,
    pub(crate) period_requests: Arc<Mutex<Vec<(String, SubscriptionScope)>>>,
    pub(crate) no_card: Arc<Mutex<bool>>,
    pub(crate) voided: Arc<Mutex<Vec<String>>>,
    /// Outcomes for the next payment attempts, before `pay_outcome` applies.
    pub(crate) pay_queue: Arc<Mutex<std::collections::VecDeque<PayOutcome>>>,
    pub(crate) void_outcome: Arc<Mutex<VoidOutcome>>,
}

/// How the fake provider answers a request to void an invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum VoidOutcome {
    #[default]
    Voided,
    /// Stripe collected the invoice before it could be voided.
    AlreadyPaid,
    /// The provider could not be reached.
    Error,
}

impl FakePayments {
    pub(crate) fn queue_pay(&self, outcomes: &[PayOutcome]) {
        self.pay_queue.lock().unwrap().extend(outcomes);
    }
    pub(crate) fn set_void(&self, outcome: VoidOutcome) {
        *self.void_outcome.lock().unwrap() = outcome;
    }
    pub(crate) fn restore_card(&self) {
        *self.no_card.lock().unwrap() = false;
    }
    pub(crate) fn voided(&self) -> Vec<String> {
        self.voided.lock().unwrap().clone()
    }
    pub(crate) fn remove_card(&self) {
        *self.no_card.lock().unwrap() = true;
    }
    pub(crate) fn set_pay(&self, outcome: PayOutcome) {
        *self.pay_outcome.lock().unwrap() = outcome;
    }
    pub(crate) fn set_period(&self, reply: PeriodReply) {
        *self.period_reply.lock().unwrap() = reply;
    }
    pub(crate) fn period_requests(&self) -> Vec<(String, SubscriptionScope)> {
        self.period_requests.lock().unwrap().clone()
    }
    pub(crate) fn opened(&self) -> Vec<OverageChargeRequest> {
        self.opened.lock().unwrap().clone()
    }
    pub(crate) fn opened_reloads(&self) -> Vec<CreditReloadRequest> {
        self.opened_reloads.lock().unwrap().clone()
    }
    pub(crate) fn payments(&self) -> Vec<(Uuid, String)> {
        self.payments.lock().unwrap().clone()
    }
}

impl PaymentGateway for FakePayments {
    async fn create_credit_checkout(&self, request: CreditCheckoutRequest) -> Result<String> {
        self.checkouts.lock().unwrap().push(request);
        Ok("https://checkout.stripe.test/session".to_string())
    }
    async fn open_overage_invoice(&self, request: OverageChargeRequest) -> Result<String> {
        if *self.fail_open.lock().unwrap() {
            return Err(BillingError::Payment(anyhow::anyhow!("stripe unavailable")));
        }
        let invoice = format!("in_{}", request.charge_id);
        self.opened.lock().unwrap().push(request);
        Ok(invoice)
    }
    async fn open_credit_reload_invoice(&self, request: CreditReloadRequest) -> Result<String> {
        if *self.fail_open.lock().unwrap() {
            return Err(BillingError::Payment(anyhow::anyhow!("stripe unavailable")));
        }
        let invoice = format!("in_{}", request.reload_id);
        self.opened_reloads.lock().unwrap().push(request);
        Ok(invoice)
    }
    async fn pay_overage_invoice(
        &self,
        charge_id: Uuid,
        invoice_id: &str,
        _scope: SubscriptionScope,
    ) -> Result<InvoicePayment> {
        self.payments
            .lock()
            .unwrap()
            .push((charge_id, invoice_id.to_string()));
        let queued = self.pay_queue.lock().unwrap().pop_front();
        match queued.unwrap_or(*self.pay_outcome.lock().unwrap()) {
            PayOutcome::Paid => Ok(InvoicePayment::Paid),
            PayOutcome::Declined => Ok(InvoicePayment::Declined),
            PayOutcome::AuthenticationRequired => Ok(InvoicePayment::AuthenticationRequired),
            PayOutcome::Uncollectible => Ok(InvoicePayment::Uncollectible),
            PayOutcome::Error => Err(BillingError::Payment(anyhow::anyhow!("card declined"))),
        }
    }
    async fn void_credit_invoice(&self, invoice_id: &str) -> Result<InvoiceVoid> {
        match *self.void_outcome.lock().unwrap() {
            VoidOutcome::Voided => {
                self.voided.lock().unwrap().push(invoice_id.to_string());
                Ok(InvoiceVoid::Voided)
            }
            VoidOutcome::AlreadyPaid => Ok(InvoiceVoid::Paid),
            VoidOutcome::Error => Err(BillingError::Payment(anyhow::anyhow!("stripe unavailable"))),
        }
    }
    async fn has_payment_method(
        &self,
        _customer_id: &str,
        _scope: SubscriptionScope,
    ) -> Result<bool> {
        Ok(!*self.no_card.lock().unwrap())
    }
    async fn subscription_period(
        &self,
        customer_id: &str,
        scope: SubscriptionScope,
    ) -> Result<Option<BillingPeriod>> {
        self.period_requests
            .lock()
            .unwrap()
            .push((customer_id.to_string(), scope));
        match *self.period_reply.lock().unwrap() {
            PeriodReply::Missing => Ok(None),
            PeriodReply::Found(period) => Ok(Some(period)),
            PeriodReply::Failed => {
                Err(BillingError::Payment(anyhow::anyhow!("stripe unavailable")))
            }
        }
    }
}
