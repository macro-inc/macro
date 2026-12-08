//! Stripe adapter: one-off Checkout for credit packs, immediate invoices for
//! automatic credit reloads, and the current subscription
//! period.

#[cfg(test)]
mod test;

use ai_billing_core::{
    BillingError, BillingPeriod, CreditCheckoutRequest, CreditReloadRequest, InvoicePayment,
    InvoiceVoid, OverageChargeRequest, PaymentGateway, Result, SubscriptionScope,
};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use stripe::{
    ApiErrorsCode, CheckoutSession, CheckoutSessionMode, CollectionMethod, CreateCheckoutSession,
    CreateCheckoutSessionLineItems, CreateCheckoutSessionLineItemsPriceData,
    CreateCheckoutSessionLineItemsPriceDataProductData, CreateCheckoutSessionPaymentIntentData,
    CreateInvoice, CreateInvoiceItem, Currency, Customer, CustomerId, Expandable,
    FinalizeInvoiceParams, Invoice, InvoiceId, InvoiceItem, InvoicePendingInvoiceItemsBehavior,
    InvoiceStatus, ListSubscriptions, PaymentIntentStatus, PaymentMethodId, RequestStrategy,
    Subscription, SubscriptionStatus,
};

/// Metadata key stamped on every Stripe object this crate creates.
pub const PURPOSE_METADATA_KEY: &str = "macro_purpose";
/// [`PURPOSE_METADATA_KEY`] value for a credit-pack Checkout Session.
pub const PURPOSE_AI_CREDITS: &str = "ai_credits";
/// [`PURPOSE_METADATA_KEY`] value for an overage invoice.
pub const PURPOSE_AI_OVERAGE: &str = "ai_overage";
/// [`PURPOSE_METADATA_KEY`] value for an automatic credit-reload invoice.
pub const PURPOSE_AI_CREDIT_RELOAD: &str = "ai_credit_reload";
/// Metadata key carrying the payer's Macro user id.
pub const PAYER_METADATA_KEY: &str = "macro_user_id";
/// Metadata key carrying the `ai_overage_charge` id on overage invoices.
pub const CHARGE_METADATA_KEY: &str = "macro_charge_id";
/// Metadata key carrying the `ai_credit_reload` id on reload invoices.
pub const RELOAD_METADATA_KEY: &str = "macro_reload_id";
const CREDIT_RELOAD_INVOICE_DESCRIPTION: &str = "Macro AI credits (automatic reload)";
const BILLING_SCOPE_METADATA_KEY: &str = "macro_billing_scope";
const PERSONAL_SCOPE_STAMP: &str = "personal";
const TEAM_ID_METADATA_KEY: &str = "team_id";

/// [`PaymentGateway`] backed by Stripe.
#[derive(Clone)]
pub struct StripePaymentGateway {
    client: Arc<stripe::Client>,
}

impl StripePaymentGateway {
    /// Wrap a configured Stripe client.
    pub fn new(client: Arc<stripe::Client>) -> Self {
        Self { client }
    }

    /// A client that sends `key` as the idempotency key on its next request,
    /// so a retried settlement never creates a second invoice.
    fn idempotent(&self, key: String) -> stripe::Client {
        (*self.client)
            .clone()
            .with_strategy(RequestStrategy::Idempotent(key))
    }

    /// Open and finalize an invoice for exactly one line item (and nothing
    /// else pending on the customer). Idempotent on
    /// [`OneOffInvoice::idempotency_prefix`]. Returns the invoice id.
    async fn open_one_off_invoice(
        &self,
        customer: CustomerId,
        scope: SubscriptionScope,
        one_off: OneOffInvoice<'_>,
    ) -> Result<String> {
        let live_method = self.resolve_charge_method(&customer, scope).await?;
        let key = one_off.idempotency_prefix;

        // 1. An empty draft invoice that takes nothing else pending on the
        //    customer, so it can never bill more than this one charge.
        //    It cannot auto-finalize until routing and its line item are present.
        let mut invoice = CreateInvoice::new();
        invoice.customer = Some(customer.clone());
        invoice.auto_advance = Some(false);
        invoice.collection_method = Some(CollectionMethod::ChargeAutomatically);
        invoice.pending_invoice_items_behavior = Some(InvoicePendingInvoiceItemsBehavior::Exclude);
        invoice.description = Some(one_off.invoice_description);
        invoice.metadata = Some(one_off.metadata.clone());
        let invoice = Invoice::create(&self.idempotent(format!("{key}:invoice")), invoice)
            .await
            .map_err(payment)?;
        // Stripe replays the original create response. Read the invoice again
        // to observe routing written by an earlier attempt.
        let invoice = Invoice::retrieve(&self.client, &invoice.id, &[])
            .await
            .map_err(payment)?;
        // Finalization can collect before the caller persists this id. A retry
        // must recover the paid invoice instead of attempting a forbidden update.
        if invoice.status == Some(InvoiceStatus::Paid) {
            return Ok(invoice.id.to_string());
        }
        let invoice_scope = stamped_scope(&invoice)?;
        let effective_scope = invoice_scope.unwrap_or(scope);
        let charge_method = if invoice_scope.is_some_and(|stamped| stamped != scope) {
            self.resolve_charge_method(&customer, effective_scope)
                .await?
        } else {
            live_method
        };
        let stored_method = payment_method_id(&invoice.default_payment_method);
        let method = charge_method.select_payment_method(stored_method.as_ref())?;
        self.client
            .post_form::<Invoice, _>(
                &format!("/invoices/{}", invoice.id),
                &UpdateInvoice::new(effective_scope, method.as_ref()),
            )
            .await
            .map_err(payment)?;

        // 2. The line item, attached to that invoice rather than left pending
        //    on the customer where another invoice could sweep it up.
        let mut item = CreateInvoiceItem::new(customer);
        item.invoice = Some(invoice.id.clone());
        item.amount = Some(one_off.amount_cents);
        item.currency = Some(Currency::USD);
        item.description = Some(one_off.line_description);
        item.metadata = Some(one_off.metadata);
        InvoiceItem::create(&self.idempotent(format!("{key}:item")), item)
            .await
            .map_err(payment)?;

        // 3. Finalize so it is collectable now rather than in an hour.
        Invoice::finalize(
            &self.idempotent(format!("{key}:finalize")),
            &invoice.id,
            FinalizeInvoiceParams {
                auto_advance: Some(true),
            },
        )
        .await
        .map_err(payment)?;

        Ok(invoice.id.to_string())
    }

    async fn resolve_charge_method(
        &self,
        customer_id: &CustomerId,
        scope: SubscriptionScope,
    ) -> Result<ChargeMethod> {
        let customer = Customer::retrieve(&self.client, customer_id, &[])
            .await
            .map_err(payment)?;
        let subscriptions = self.non_canceled_subscriptions(customer_id).await?;
        charge_method(customer_fallback(&customer), &subscriptions, scope)
    }

    /// Stripe omits `status` to mean every subscription that is not canceled.
    async fn non_canceled_subscriptions(
        &self,
        customer_id: &CustomerId,
    ) -> Result<Vec<Subscription>> {
        let mut params = ListSubscriptions::new();
        params.customer = Some(customer_id.clone());
        params.limit = Some(100);
        let mut subscriptions = Vec::new();
        let mut starting_after = None;
        loop {
            params.starting_after = starting_after.clone();
            let page = Subscription::list(&self.client, &params)
                .await
                .map_err(payment)?;
            let has_more = page.has_more;
            let next = page.data.last().map(|subscription| subscription.id.clone());
            subscriptions.extend(page.data);
            if !has_more {
                break;
            }
            let next = next.ok_or_else(|| {
                BillingError::Payment(anyhow::anyhow!(
                    "stripe returned an empty subscription page with more results"
                ))
            })?;
            if starting_after.as_ref() == Some(&next) {
                return Err(BillingError::Payment(anyhow::anyhow!(
                    "stripe repeated a subscription page"
                )));
            }
            starting_after = Some(next);
        }
        Ok(subscriptions)
    }
}

fn payment(e: stripe::StripeError) -> BillingError {
    BillingError::Payment(e.into())
}

fn no_matching_subscription() -> BillingError {
    BillingError::Payment(anyhow::anyhow!(
        "no active or trialing subscription matches the billing scope"
    ))
}

fn parse_customer(id: &str) -> Result<CustomerId> {
    id.parse::<CustomerId>()
        .map_err(|e| BillingError::Payment(anyhow::anyhow!("invalid stripe customer id: {e}")))
}

fn dollars(cents: i64) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

/// What distinguishes one single-line invoice from another.
struct OneOffInvoice<'a> {
    /// Prefix of the idempotency keys for the create/item/finalize requests.
    idempotency_prefix: String,
    /// Stamped on both the invoice and its line item.
    metadata: HashMap<String, String>,
    /// The invoice-level description.
    invoice_description: &'static str,
    /// Amount, customer cents.
    amount_cents: i64,
    /// Line description shown on the invoice.
    line_description: &'a str,
}

fn credit_reload_metadata(reload_id: Uuid, payer: &MacroUserIdStr<'_>) -> HashMap<String, String> {
    HashMap::from([
        (
            PURPOSE_METADATA_KEY.to_string(),
            PURPOSE_AI_CREDIT_RELOAD.to_string(),
        ),
        (RELOAD_METADATA_KEY.to_string(), reload_id.to_string()),
        (PAYER_METADATA_KEY.to_string(), payer.to_string()),
    ])
}

#[derive(PartialEq, Eq)]
enum ChargeMethod {
    NoMatchingSubscription,
    StripeFallback,
    PaymentMethod(PaymentMethodId),
}

impl ChargeMethod {
    fn select_payment_method(
        &self,
        stored_method: Option<&PaymentMethodId>,
    ) -> Result<Option<PaymentMethodId>> {
        match self {
            Self::NoMatchingSubscription => match stored_method {
                Some(method) => Ok(Some(method.clone())),
                None => Err(no_matching_subscription()),
            },
            Self::StripeFallback => Ok(stored_method.cloned()),
            Self::PaymentMethod(method) => Ok(Some(method.clone())),
        }
    }

    fn has_matching_subscription(&self) -> bool {
        !matches!(self, Self::NoMatchingSubscription)
    }
}

/// Whether the invoice's last payment attempt stopped for card
/// authentication (3-D Secure), which an off-session charge can't complete.
fn needs_authentication(invoice: &Invoice) -> bool {
    let Some(Expandable::Object(intent)) = invoice.payment_intent.as_ref() else {
        return false;
    };
    intent.status == PaymentIntentStatus::RequiresAction
        || intent.last_payment_error.as_ref().is_some_and(|error| {
            error.code == Some(ApiErrorsCode::AuthenticationRequired)
                || error.decline_code.as_deref() == Some("authentication_required")
        })
}

fn customer_fallback(customer: &Customer) -> Option<PaymentMethodId> {
    customer
        .invoice_settings
        .as_ref()
        .and_then(|settings| payment_method_id(&settings.default_payment_method))
}

fn payment_method_id(
    method: &Option<Expandable<stripe::PaymentMethod>>,
) -> Option<PaymentMethodId> {
    method.as_ref().map(Expandable::id)
}

fn in_scope(subscription: &Subscription, scope: SubscriptionScope) -> bool {
    let team_id = subscription.metadata.get(TEAM_ID_METADATA_KEY);
    match scope {
        SubscriptionScope::Personal => team_id.is_none(),
        SubscriptionScope::Team { team_id: expected } => team_id
            .and_then(|raw| macro_uuid::string_to_uuid(raw).ok())
            .is_some_and(|parsed| parsed == expected),
    }
}

fn billable(subscription: &Subscription) -> bool {
    matches!(
        subscription.status,
        SubscriptionStatus::Active | SubscriptionStatus::Trialing
    )
}

/// Billable subscriptions decide the period. Without one, any subscription in
/// scope does, because a payer whose subscription fell past due can still be
/// metered and the webhook stores periods whatever the status.
fn scoped_period(
    subscriptions: &[Subscription],
    scope: SubscriptionScope,
) -> Result<Option<BillingPeriod>> {
    let scoped = || {
        subscriptions
            .iter()
            .filter(move |subscription| in_scope(subscription, scope))
    };
    if let Some(period) = agreed_period(scoped().filter(|subscription| billable(subscription)))? {
        return Ok(Some(period));
    }
    agreed_period(scoped())
}

fn agreed_period<'a>(
    subscriptions: impl Iterator<Item = &'a Subscription>,
) -> Result<Option<BillingPeriod>> {
    let mut periods = subscriptions.filter_map(|subscription| {
        let start = DateTime::from_timestamp(subscription.current_period_start, 0)?;
        let end = DateTime::from_timestamp(subscription.current_period_end, 0)?;
        (start < end).then_some(BillingPeriod { start, end })
    });
    let Some(period) = periods.next() else {
        return Ok(None);
    };
    if periods.any(|other| other != period) {
        return Err(BillingError::Payment(anyhow::anyhow!(
            "subscriptions in scope disagree on the billing period"
        )));
    }
    Ok(Some(period))
}

fn charge_method(
    fallback: Option<PaymentMethodId>,
    subscriptions: &[Subscription],
    scope: SubscriptionScope,
) -> Result<ChargeMethod> {
    let mut selected = ChargeMethod::NoMatchingSubscription;
    for subscription in subscriptions {
        if !billable(subscription) || !in_scope(subscription, scope) {
            continue;
        }
        let candidate = payment_method_id(&subscription.default_payment_method)
            .or_else(|| fallback.clone())
            .map_or(ChargeMethod::StripeFallback, ChargeMethod::PaymentMethod);
        if !selected.has_matching_subscription() {
            selected = candidate;
        } else if selected != candidate {
            return Err(BillingError::Payment(anyhow::anyhow!(
                "active subscriptions do not share a payment method"
            )));
        }
    }
    Ok(selected)
}

fn scope_stamp(scope: SubscriptionScope) -> String {
    match scope {
        SubscriptionScope::Personal => PERSONAL_SCOPE_STAMP.to_string(),
        SubscriptionScope::Team { team_id } => team_id.to_string(),
    }
}

fn stamped_scope(invoice: &Invoice) -> Result<Option<SubscriptionScope>> {
    let Some(raw) = invoice
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.get(BILLING_SCOPE_METADATA_KEY))
    else {
        return Ok(None);
    };
    if raw == PERSONAL_SCOPE_STAMP {
        return Ok(Some(SubscriptionScope::Personal));
    }
    match macro_uuid::string_to_uuid(raw) {
        Ok(team_id) => Ok(Some(SubscriptionScope::Team { team_id })),
        Err(_) => Err(BillingError::Payment(anyhow::anyhow!(
            "overage invoice has a malformed billing scope"
        ))),
    }
}

#[derive(Serialize)]
struct UpdateInvoice<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    default_payment_method: Option<&'a PaymentMethodId>,
    metadata: HashMap<String, String>,
}

impl<'a> UpdateInvoice<'a> {
    fn new(scope: SubscriptionScope, default_payment_method: Option<&'a PaymentMethodId>) -> Self {
        Self {
            default_payment_method,
            metadata: HashMap::from([(BILLING_SCOPE_METADATA_KEY.to_string(), scope_stamp(scope))]),
        }
    }
}

#[derive(Serialize)]
struct PayInvoice<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    payment_method: Option<&'a PaymentMethodId>,
}

impl PaymentGateway for StripePaymentGateway {
    #[tracing::instrument(skip(self, request), fields(payer = %request.payer, cents = request.amount_cents), err)]
    async fn create_credit_checkout(&self, request: CreditCheckoutRequest) -> Result<String> {
        let customer = parse_customer(&request.customer_id)?;
        let metadata: HashMap<String, String> = HashMap::from([
            (
                PURPOSE_METADATA_KEY.to_string(),
                PURPOSE_AI_CREDITS.to_string(),
            ),
            (PAYER_METADATA_KEY.to_string(), request.payer.to_string()),
            ("amount_cents".to_string(), request.amount_cents.to_string()),
        ]);

        let params = CreateCheckoutSession {
            customer: Some(customer),
            mode: Some(CheckoutSessionMode::Payment),
            success_url: Some(request.success_url.as_str()),
            cancel_url: Some(request.cancel_url.as_str()),
            line_items: Some(vec![CreateCheckoutSessionLineItems {
                quantity: Some(1),
                price_data: Some(CreateCheckoutSessionLineItemsPriceData {
                    currency: Currency::USD,
                    unit_amount: Some(request.amount_cents),
                    product_data: Some(CreateCheckoutSessionLineItemsPriceDataProductData {
                        name: format!("Macro AI credits ({})", dollars(request.amount_cents)),
                        description: Some(
                            "Prepaid AI usage, applied after your plan's included AI is used."
                                .to_string(),
                        ),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }]),
            metadata: Some(metadata.clone()),
            payment_intent_data: Some(CreateCheckoutSessionPaymentIntentData {
                description: Some("Macro AI credits".to_string()),
                metadata: Some(metadata),
                ..Default::default()
            }),
            ..Default::default()
        };

        let session = CheckoutSession::create(&self.client, params)
            .await
            .map_err(payment)?;
        session
            .url
            .ok_or_else(|| BillingError::Payment(anyhow::anyhow!("checkout session has no url")))
    }

    #[tracing::instrument(skip(self, request), fields(charge = %request.charge_id, cents = request.amount_cents), err)]
    async fn open_overage_invoice(&self, request: OverageChargeRequest) -> Result<String> {
        Err(BillingError::DirectUsageBillingDisabled)
    }

    #[tracing::instrument(skip(self, request), fields(reload = %request.reload_id, payer = %request.payer, cents = request.amount_cents), err)]
    async fn open_credit_reload_invoice(&self, request: CreditReloadRequest) -> Result<String> {
        let customer = parse_customer(&request.customer_id)?;
        self.open_one_off_invoice(
            customer,
            request.scope,
            OneOffInvoice {
                idempotency_prefix: format!("ai_credit_reload:{}", request.reload_id),
                metadata: credit_reload_metadata(request.reload_id, &request.payer),
                invoice_description: CREDIT_RELOAD_INVOICE_DESCRIPTION,
                amount_cents: request.amount_cents,
                line_description: &request.description,
            },
        )
        .await
    }

    #[tracing::instrument(skip(self), fields(charge = %charge_id, invoice = %invoice_id), err)]
    async fn pay_overage_invoice(
        &self,
        charge_id: Uuid,
        invoice_id: &str,
        scope: SubscriptionScope,
    ) -> Result<InvoicePayment> {
        let invoice_id: InvoiceId = invoice_id.parse().map_err(|e| {
            BillingError::Payment(anyhow::anyhow!("invalid stripe invoice id: {e}"))
        })?;
        let invoice = Invoice::retrieve(&self.client, &invoice_id, &[])
            .await
            .map_err(payment)?;
        if invoice
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.get(PURPOSE_METADATA_KEY))
            .map(String::as_str)
            == Some(PURPOSE_AI_OVERAGE)
        {
            return Err(BillingError::DirectUsageBillingDisabled);
        }
        match invoice.status {
            Some(InvoiceStatus::Paid) => return Ok(InvoicePayment::Paid),
            Some(InvoiceStatus::Void | InvoiceStatus::Uncollectible) => {
                return Ok(InvoicePayment::Uncollectible);
            }
            _ => {}
        }
        let invoice_scope = stamped_scope(&invoice)?;
        let scope = invoice_scope.unwrap_or(scope);
        let customer_id = invoice
            .customer
            .as_ref()
            .map(Expandable::id)
            .ok_or_else(|| {
                BillingError::Payment(anyhow::anyhow!("overage invoice has no customer"))
            })?;
        let charge_method = self.resolve_charge_method(&customer_id, scope).await?;
        let stored_method = payment_method_id(&invoice.default_payment_method);
        let method = charge_method.select_payment_method(stored_method.as_ref())?;
        if invoice.status == Some(InvoiceStatus::Open)
            && charge_method.has_matching_subscription()
            && (invoice_scope.is_none() || method.as_ref() != stored_method.as_ref())
        {
            // A repeated set converges. An idempotency key would replay the
            // previous card after the payer switches away and back.
            self.client
                .post_form::<Invoice, _>(
                    &format!("/invoices/{invoice_id}"),
                    &UpdateInvoice::new(scope, method.as_ref()),
                )
                .await
                .map_err(payment)?;
        }
        // Every attempt is its own request: replaying the first attempt's key
        // would replay its decline instead of trying the payer's (new) card.
        let key = format!(
            "ai_overage:{charge_id}:pay:{}",
            Utc::now().timestamp_millis()
        );
        let pay = PayInvoice {
            payment_method: method.as_ref(),
        };
        match self
            .idempotent(key)
            .post_form::<Invoice, _>(&format!("/invoices/{invoice_id}/pay"), &pay)
            .await
        {
            Ok(invoice) if invoice.status == Some(InvoiceStatus::Paid) => Ok(InvoicePayment::Paid),
            Ok(_) => Ok(InvoicePayment::Declined),
            Err(e) => {
                // A decline is a failed collection, not a failed request: the
                // invoice stays open and Stripe retries it. The invoice's own
                // status also tells a retry that Stripe already collected it.
                let invoice = Invoice::retrieve(&self.client, &invoice_id, &["payment_intent"])
                    .await
                    .map_err(|retrieve_err| {
                        tracing::warn!(
                            error = ?e,
                            "overage invoice payment failed and the invoice could not be read"
                        );
                        payment(retrieve_err)
                    })?;
                match invoice.status {
                    Some(InvoiceStatus::Paid) => Ok(InvoicePayment::Paid),
                    Some(InvoiceStatus::Open) if needs_authentication(&invoice) => {
                        tracing::warn!(
                            error = ?e,
                            "invoice payment needs card authentication; left open"
                        );
                        Ok(InvoicePayment::AuthenticationRequired)
                    }
                    Some(InvoiceStatus::Open) => {
                        tracing::warn!(
                            error = ?e,
                            "overage invoice payment did not succeed; left open for stripe retries"
                        );
                        Ok(InvoicePayment::Declined)
                    }
                    Some(InvoiceStatus::Void | InvoiceStatus::Uncollectible) => {
                        Ok(InvoicePayment::Uncollectible)
                    }
                    other => Err(BillingError::Payment(anyhow::anyhow!(
                        "overage invoice is {other:?} after a failed payment attempt: {e}"
                    ))),
                }
            }
        }
    }

    #[tracing::instrument(skip(self), err)]
    async fn void_credit_invoice(&self, invoice_id: &str) -> Result<InvoiceVoid> {
        let invoice_id: InvoiceId = invoice_id.parse().map_err(|e| {
            BillingError::Payment(anyhow::anyhow!("invalid stripe invoice id: {e}"))
        })?;
        let invoice = Invoice::retrieve(&self.client, &invoice_id, &[])
            .await
            .map_err(payment)?;
        match invoice.status {
            Some(InvoiceStatus::Paid) => Ok(InvoiceVoid::Paid),
            Some(InvoiceStatus::Open) => {
                match Invoice::void(&self.client, &invoice_id).await {
                    Ok(_) => Ok(InvoiceVoid::Voided),
                    // Stripe may have collected it between the read and the
                    // void; the invoice's own status says which.
                    Err(e) => {
                        let invoice = Invoice::retrieve(&self.client, &invoice_id, &[])
                            .await
                            .map_err(payment)?;
                        match invoice.status {
                            Some(InvoiceStatus::Paid) => Ok(InvoiceVoid::Paid),
                            Some(InvoiceStatus::Void | InvoiceStatus::Uncollectible) => {
                                Ok(InvoiceVoid::Voided)
                            }
                            _ => Err(payment(e)),
                        }
                    }
                }
            }
            _ => Ok(InvoiceVoid::Voided),
        }
    }

    #[tracing::instrument(skip(self), err)]
    async fn has_payment_method(
        &self,
        customer_id: &str,
        scope: SubscriptionScope,
    ) -> Result<bool> {
        let customer_id = parse_customer(customer_id)?;
        let customer = Customer::retrieve(&self.client, &customer_id, &[])
            .await
            .map_err(payment)?;
        let subscriptions = self.non_canceled_subscriptions(&customer_id).await?;
        Ok(
            match charge_method(customer_fallback(&customer), &subscriptions, scope)? {
                ChargeMethod::PaymentMethod(_) => true,
                ChargeMethod::StripeFallback => customer.default_source.is_some(),
                ChargeMethod::NoMatchingSubscription => false,
            },
        )
    }

    #[tracing::instrument(skip(self), err)]
    async fn subscription_period(
        &self,
        customer_id: &str,
        scope: SubscriptionScope,
    ) -> Result<Option<BillingPeriod>> {
        let customer = parse_customer(customer_id)?;
        let subscriptions = self.non_canceled_subscriptions(&customer).await?;
        scoped_period(&subscriptions, scope)
    }
}

/// A [`PaymentGateway`] for services that never settle (they only read
/// billing state and gate requests). Any attempt to pay is a bug.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpPaymentGateway;

impl PaymentGateway for NoOpPaymentGateway {
    async fn create_credit_checkout(&self, _request: CreditCheckoutRequest) -> Result<String> {
        Err(BillingError::Payment(anyhow::anyhow!(
            "payments are not configured in this service"
        )))
    }

    async fn open_overage_invoice(&self, _request: OverageChargeRequest) -> Result<String> {
        Err(BillingError::Payment(anyhow::anyhow!(
            "payments are not configured in this service"
        )))
    }

    async fn open_credit_reload_invoice(&self, _request: CreditReloadRequest) -> Result<String> {
        Err(BillingError::Payment(anyhow::anyhow!(
            "payments are not configured in this service"
        )))
    }

    async fn pay_overage_invoice(
        &self,
        _charge_id: Uuid,
        _invoice_id: &str,
        _scope: SubscriptionScope,
    ) -> Result<InvoicePayment> {
        Err(BillingError::Payment(anyhow::anyhow!(
            "payments are not configured in this service"
        )))
    }

    async fn void_credit_invoice(&self, _invoice_id: &str) -> Result<InvoiceVoid> {
        Err(BillingError::Payment(anyhow::anyhow!(
            "payments are not configured in this service"
        )))
    }

    async fn has_payment_method(
        &self,
        _customer_id: &str,
        _scope: SubscriptionScope,
    ) -> Result<bool> {
        Err(BillingError::Payment(anyhow::anyhow!(
            "payments are not configured in this service"
        )))
    }

    async fn subscription_period(
        &self,
        _customer_id: &str,
        _scope: SubscriptionScope,
    ) -> Result<Option<BillingPeriod>> {
        Ok(None)
    }
}
