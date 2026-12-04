//! Ports: what the billing service needs from the outside world, and what it
//! offers inbound adapters.

use super::financial::FundingPeriod;
use super::ledger::SettlementPolicy;
use super::models::{
    AllowanceDecision, AllowancePosition, AllowanceStore, AutoReloadThresholds, BillingPeriod,
    BillingSettings, CreditPurchase, CreditReloadKind, CreditReloadStatus, DailyUsageCost,
    Entitlement, OpenPeriodStart, OverageChargeStatus, PeriodAllowance, PeriodLedger, Result,
    SeatAllowance, SeatGeneration, SeatUsage, SubscriptionScope, UsageSnapshot, UserPlan,
};
use super::policy::UsageAllocation;
use super::usage_breakdown::{BreakdownPeriod, CategoryCost, UsageBreakdown};
use ai_usage::domain::financial::{
    BeginInvocation, FundingAuthorization, InvocationId, InvocationRecord, PendingInvocations,
    RateSnapshot,
};
use ai_usage::domain::ports::FinancialFuture;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;

/// Durable V1 funding transactions. All mutations serialize on the existing payer
/// account row, including legacy settlement, settings and credit purchases. Replays
/// compare immutable request/rate/authorization/evidence facts before returning success.
pub trait FundingRepo: Send + Sync + 'static {
    /// Resolve the recorded seat policy at occurrence time, never today's role/catalog.
    fn period(
        &self,
        seat: MacroUserIdStr<'static>,
        at: DateTime<Utc>,
    ) -> FinancialFuture<'_, Option<FundingPeriod>>;
    /// Insert immutable verified facts. Reject overlapping or contradictory bindings.
    fn record_period(&self, period: FundingPeriod) -> FinancialFuture<'_, ()>;
    /// Reserve the entire execution ceiling before acknowledging authorization.
    /// Funding denials are durable for this identity: later purchases/settings require
    /// a new attempt ID, never retroactive authorization of blocked history.
    fn authorize(
        &self,
        request: BeginInvocation,
        rate: RateSnapshot,
    ) -> FinancialFuture<'_, FundingAuthorization>;
    /// Persist handoff once, then allocate in payer sequence, not completion order.
    fn finalize(&self, record: InvocationRecord) -> FinancialFuture<'_, ()>;
    /// Read recorded source consumption, never recalculate from current settings.
    fn allocation(&self, id: InvocationId) -> FinancialFuture<'_, Option<UsageAllocation>>;
    /// Discover unresolved and ready-but-unallocated work, including old periods.
    fn pending(&self, query: PendingInvocations) -> FinancialFuture<'_, Vec<InvocationId>>;
    /// Process a bounded prefix at the allocation watermark; unresolved work retains holds.
    fn reconcile(&self, payer: MacroUserIdStr<'static>) -> FinancialFuture<'_, ()>;
}

/// Resolves who a user is billed as.
pub trait EntitlementSource: Send + Sync + 'static {
    /// The user's plan, payer, and billed seats.
    fn entitlement(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Entitlement>> + Send;

    /// The user's plan tier without loading their team's full billing roster.
    /// Implementors backed by a team roster should override this to avoid
    /// reading every teammate's row when only the caller's tier is needed.
    fn user_plan(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<UserPlan>> + Send {
        async move {
            let entitlement = self.entitlement(user).await?;
            Ok(UserPlan {
                tier: entitlement.tier,
                unlimited: entitlement.unlimited,
            })
        }
    }

    /// The Stripe customer id on file for a user, if any.
    fn stripe_customer_id(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<String>>> + Send;

    /// The payer for `team_id`, if the team exists.
    ///
    /// Missing teams are `Ok(None)`. The payer is the team owner.
    fn team_payer(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>>> + Send;
}

/// Reads recorded, metered AI usage at provider cost.
pub trait UsageReader: Send + Sync + 'static {
    /// Usage since the latest new-highest-plan baseline in cost cents for each seat.
    /// Historical plan changes supply an explicit cumulative liability for settlement.
    ///
    /// Only rows with the persisted `count_usage = TRUE` decision consume a user's
    /// allowance, credits, or overage. Historical and uncounted rows remain available
    /// for cost tracking. The period is inclusive at the start and exclusive at the end;
    /// users with no counted rows or prior overage are omitted, and an empty list
    /// returns no rows. Upgrade history does not delete or reclassify recorded costs.
    fn usage_cost_cents_by_user(
        &self,
        users: &[MacroUserIdStr<'static>],
        period: BillingPeriod,
    ) -> impl Future<Output = Result<Vec<SeatUsage>>> + Send;

    /// What `user`'s counted usage in `period` went to: each category with
    /// usage, priced like [`Self::usage_cost_cents_by_user`] but without its
    /// plan-change resets, with up to `top` of its largest sources.
    fn usage_cost_by_category(
        &self,
        user: &MacroUserIdStr<'_>,
        period: BillingPeriod,
        top: u8,
    ) -> impl Future<Output = Result<Vec<CategoryCost>>> + Send;
}

/// An agent teammate's AI usage cost per day, for showing what it spends
/// rather than for charging it.
pub trait DailyUsageCostReader: Send + Sync + 'static {
    /// Each UTC day in `period` with usage, oldest first, priced with
    /// [`UsageReader`]'s cost expression: every call the agent made (billed
    /// to its creator with `agent_user_id`, or, from before that column,
    /// recorded as its own), and separately the `count_usage = TRUE` rows
    /// [`UsageReader`] charges.
    fn daily_usage_cost_cents(
        &self,
        agent: &MacroUserIdStr<'_>,
        period: BillingPeriod,
    ) -> impl Future<Output = Result<Vec<DailyUsageCost>>> + Send;
}

/// A charge reserved in the ledger that still has to be collected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCharge {
    /// The `ai_overage_charge` row.
    pub id: Uuid,
    /// Amount to collect, customer cents.
    pub amount_cents: i64,
    /// The Stripe invoice an earlier attempt opened for this charge, if any.
    /// A retry pays that invoice instead of opening a second one.
    pub stripe_invoice_id: Option<String>,
}

/// An automatic credit reload reserved in the ledger that still has to be
/// collected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReload {
    /// The `ai_credit_reload` row.
    pub id: Uuid,
    /// Amount to collect and then book as credits, customer cents.
    pub amount_cents: i64,
    /// The Stripe invoice an earlier attempt opened for this reload, if any.
    /// A retry pays that invoice instead of opening a second one.
    pub stripe_invoice_id: Option<String>,
}

/// How an attempt to collect an invoice ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoicePayment {
    /// Collected.
    Paid,
    /// The card was declined; the invoice stays open for the provider's
    /// retries.
    Declined,
    /// The card needs the cardholder to authenticate (3-D Secure), which an
    /// off-session charge can't do; the invoice stays open.
    AuthenticationRequired,
    /// The invoice is void or uncollectible and can never be paid.
    Uncollectible,
}

/// The state of an invoice after asking the provider to void it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceVoid {
    /// Void (or otherwise uncollectible): it can no longer charge the card.
    Voided,
    /// The provider collected it before it could be voided.
    Paid,
}

/// A credit reload whose Stripe invoice outcome just changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedReload {
    /// Who the credits belong to.
    pub payer: MacroUserIdStr<'static>,
    /// Amount collected (or not), customer cents.
    pub amount_cents: i64,
    /// Whether Auto-Reload or a one-time purchase charged it.
    pub kind: CreditReloadKind,
}

/// What reserving a one-time card-on-file purchase found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PurchaseReservation {
    /// A new purchase to collect.
    New(PendingReload),
    /// An earlier declined purchase whose invoice is still open, handed back
    /// (as pending) so buying again pays that invoice instead of charging twice.
    Retry(PendingReload),
    /// The purchase would take this month's card charges past the limit.
    OverLimit {
        /// What can still be charged this month, customer cents.
        remaining_cents: i64,
    },
    /// An earlier purchase is still with the payment provider.
    InProgress,
}

/// What a settlement booked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettlementOutcome {
    /// Credits consumed against the period.
    pub consumed_credits_cents: i64,
    /// An overage charge reserved for collection, if any.
    pub pending_charge: Option<PendingCharge>,
}

/// The billing tables.
pub trait BillingRepo: Send + Sync + 'static {
    /// Exclude recorded V1 seats from legacy analytics/settlement for this period.
    /// A mixed-policy payer must retain only its legacy seats on this path.
    fn legacy_seats(
        &self,
        payer: &MacroUserIdStr<'_>,
        period: BillingPeriod,
        seats: Vec<SeatAllowance>,
    ) -> impl Future<Output = Result<Vec<SeatAllowance>>> + Send;

    /// Record an immutable transition, including downgrades, for chronological
    /// metering. Replays preserve the original facts and subsequent usage.
    fn record_plan_change(
        &self,
        user: &MacroUserIdStr<'_>,
        record: super::plan_change::RecordedPlanChange,
    ) -> impl Future<Output = Result<()>> + Send;

    /// The payer's settings (defaults when no row exists).
    fn settings(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<BillingSettings>> + Send;

    /// Card charges counted against the UTC calendar-month credit limit:
    /// automatic reloads and one-time purchases, including pending ones and
    /// failed invoices that may still collect. Checkout purchases are excluded.
    fn credit_reload_committed_cents(
        &self,
        payer: &MacroUserIdStr<'_>,
        month: BillingPeriod,
    ) -> impl Future<Output = Result<i64>> + Send;

    /// Set overage on/off and the cap. Clears any suspension.
    fn update_overage(
        &self,
        payer: &MacroUserIdStr<'_>,
        enabled: bool,
        limit_cents: i64,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Record the legacy subscription anchor synced from Stripe. A correction
    /// to the current start's end is allowed; older/overlapping starts cannot
    /// replace it. This does not rewrite allowance or financial period history.
    fn set_period(
        &self,
        payer: &MacroUserIdStr<'_>,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Pause overage after a failed collection.
    fn suspend_overage(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Lift a suspension (a later charge collected).
    fn clear_overage_suspension(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Extra free allowance the user has earned, in cost cents, before the cap.
    fn free_allowance_bonus_cents(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<i64>> + Send;

    /// Current prepaid balance, customer cents.
    fn credit_balance_cents(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<i64>> + Send;

    /// What has been booked against a period.
    fn period_ledger(
        &self,
        payer: &MacroUserIdStr<'_>,
        period_start: DateTime<Utc>,
    ) -> impl Future<Output = Result<PeriodLedger>> + Send;

    /// The allowance last observed for this payer while `period_start` was
    /// the open period, if any.
    fn period_allowance(
        &self,
        payer: &MacroUserIdStr<'_>,
        period_start: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<PeriodAllowance>>> + Send;

    /// Starts of the periods frozen for this payer that began at or after
    /// `since` and before `before`, oldest first.
    ///
    /// A frozen period is one that was observed while open, so it is keyed
    /// exactly as the ledger entries and charges booked against it. These are
    /// the closed periods settlement can still reconcile without inventing a
    /// period start.
    fn frozen_period_starts(
        &self,
        payer: &MacroUserIdStr<'_>,
        since: DateTime<Utc>,
        before: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<DateTime<Utc>>>> + Send;

    /// Record each seat's allowance for the open period when `observed` is still
    /// the payer's seat generation.
    ///
    /// Returns [`AllowanceStore::Conflict`] when the generation moved, without
    /// writing the arrays. An unchanged roster does not touch `updated_at`.
    fn store_open_allowance(
        &self,
        payer: &MacroUserIdStr<'_>,
        period: OpenPeriodStart,
        seats: &[SeatAllowance],
        observed: SeatGeneration,
    ) -> impl Future<Output = Result<AllowanceStore>> + Send;

    /// Remove `member` and the paired included cents from the payer's open period.
    ///
    /// A missing allowance row, or a row that does not contain `member`, is
    /// success and does not change that row. The payer's seat generation still
    /// moves forward, including when no allowance row exists.
    fn release_open_seat(
        &self,
        payer: &MacroUserIdStr<'_>,
        period: OpenPeriodStart,
        member: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Book a credit purchase. Returns `false` when `stripe_reference` was
    /// already booked (webhook retry).
    fn record_credit_purchase(
        &self,
        payer: &MacroUserIdStr<'_>,
        amount_cents: i64,
        stripe_reference: &str,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Atomically settle a period: under the payer's row lock, re-read the
    /// ledger, run [`plan_settlement`](super::ledger::plan_settlement) with the
    /// stored overage settings, book credit consumption, and reserve a
    /// pending overage charge. `chargeable_customer_cents` is the period's
    /// cumulative usage beyond each seat's own allowance, already converted to
    /// customer cents at the overage markup
    /// ([`extra_customer_cents`](super::pricing::extra_customer_cents)). The
    /// overage policy is read inside the lock, with `charge_threshold_cents` and
    /// `period_ended` taken from `policy`.
    ///
    /// When `policy.overage_active` is false, neither new nor historical charges
    /// are returned. The service always selects this credit-only policy.
    /// A legacy charge that was reserved earlier but never collected is handed back
    /// before anything new is reserved, so retries reuse its id (and so its
    /// Stripe idempotency keys and invoice) rather than billing the same
    /// usage twice:
    ///
    /// - a `pending` charge with no invoice whose collection never finished
    ///   (the process died between reserving and opening the invoice);
    /// - a `failed` charge with a Stripe invoice, once overage is active
    ///   again. It remains ledger coverage because Stripe may still collect
    ///   it, so later credits do not replace it with a smaller charge;
    /// - a `failed` charge without a Stripe invoice, once overage is active
    ///   and the plan would charge at least its amount anyway. A charge whose
    ///   usage has since been covered another way stays failed.
    fn apply_settlement(
        &self,
        payer: &MacroUserIdStr<'_>,
        period_start: DateTime<Utc>,
        chargeable_customer_cents: i64,
        policy: SettlementPolicy,
    ) -> impl Future<Output = Result<SettlementOutcome>> + Send;

    /// Record the result of collecting a reserved charge.
    fn finish_overage_charge(
        &self,
        charge_id: Uuid,
        stripe_invoice_id: Option<&str>,
        status: OverageChargeStatus,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Update a charge by its Stripe invoice (webhook). Returns the payer when
    /// the invoice was one of ours *and* the status changed. `Paid` is
    /// terminal: a late or duplicate failure event never un-pays a charge, and
    /// re-reporting the current status is a no-op.
    fn resolve_overage_invoice(
        &self,
        stripe_invoice_id: &str,
        status: OverageChargeStatus,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>>> + Send;

    /// The status of the payer's most recently reserved charge, if any. The
    /// newest outcome is what decides whether overage stays suspended; older
    /// invoices' webhooks may arrive out of order.
    fn latest_charge_status(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<OverageChargeStatus>>> + Send;

    /// Set the stored reload opt-in and optionally its thresholds. The service
    /// supplies zero for the retired direct-charge cap.
    /// `None` thresholds keep the stored ones. Clears both the overage and the
    /// reload suspension.
    fn update_auto_reload(
        &self,
        payer: &MacroUserIdStr<'_>,
        enabled: bool,
        overage_limit_cents: i64,
        thresholds: Option<&AutoReloadThresholds>,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Atomically decide whether to reload credits: under the payer's row
    /// lock, read the balance and the period ledger, run
    /// [`plan_reload`](super::ledger::plan_reload) with the stored thresholds
    /// against the usage `chargeable_customer_cents` that credits or charges
    /// have not yet covered, and reserve a pending reload. Reloads in the UTC
    /// calendar month containing `now` that Stripe may still collect (pending,
    /// paid, or failed with an invoice) count against the monthly limit.
    ///
    /// `None` unless [`BillingSettings::auto_reload_active`] holds. A reload
    /// reserved earlier whose collection never finished is handed back so the
    /// retry reuses its id, Stripe idempotency keys, and invoice: a pending
    /// reload with no invoice that went stale, or a failed reload whose
    /// invoice is still open (returned as pending again). Any other pending
    /// reload blocks a new one until Stripe resolves it.
    fn reserve_credit_reload(
        &self,
        payer: &MacroUserIdStr<'_>,
        period_start: DateTime<Utc>,
        chargeable_customer_cents: i64,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<PendingReload>>> + Send;

    /// Under the payer's row lock, reserve a one-time purchase of
    /// `amount_cents` asked for by `purchased_by`. Purchases and automatic
    /// reloads in the UTC calendar month containing `now` that Stripe may
    /// still collect count against `monthly_limit_cents` (`None` is no limit).
    /// An earlier purchase that never reached Stripe is marked failed; one
    /// declined with its invoice still open is retried instead of reserving a
    /// new one; one still pending with Stripe blocks the purchase.
    fn reserve_credit_purchase(
        &self,
        payer: &MacroUserIdStr<'_>,
        purchased_by: &MacroUserIdStr<'_>,
        amount_cents: i64,
        monthly_limit_cents: Option<i64>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<PurchaseReservation>> + Send;

    /// One-time purchases by `payer` that were declined with their invoice
    /// still open (status `failed`), oldest first.
    fn declined_credit_purchases(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<PendingReload>>> + Send;

    /// Mark a purchase whose invoice was voided: `failed` with no invoice, so
    /// it is neither retried nor counted against the monthly limit.
    fn void_credit_purchase(&self, reload_id: Uuid) -> impl Future<Output = Result<()>> + Send;

    /// Record the result of collecting a reserved reload.
    fn finish_credit_reload(
        &self,
        reload_id: Uuid,
        stripe_invoice_id: Option<&str>,
        status: CreditReloadStatus,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Book a collected reload as purchased credits. Returns `false` when
    /// `stripe_invoice_id` was already booked (collector and webhook both
    /// reported it).
    fn record_credit_reload(
        &self,
        payer: &MacroUserIdStr<'_>,
        amount_cents: i64,
        stripe_invoice_id: &str,
        kind: CreditReloadKind,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// Update a reload by its Stripe invoice (webhook). Returns the payer and
    /// amount when the invoice was one of ours *and* the status changed.
    /// `Paid` is terminal: a late or duplicate failure event never un-pays a
    /// reload, and re-reporting the current status is a no-op.
    /// A transition to `Paid` atomically books the purchased credits, deduplicated
    /// by invoice, so a failed credit write leaves the status retryable.
    /// A `Paid` invoice no row records yet is matched by `reload_id` (the id
    /// stamped on the invoice) when that row has no invoice, so a charge whose
    /// collector died before recording it is still booked.
    fn resolve_credit_reload_invoice(
        &self,
        stripe_invoice_id: &str,
        reload_id: Option<Uuid>,
        status: CreditReloadStatus,
    ) -> impl Future<Output = Result<Option<ResolvedReload>>> + Send;

    /// Pause automatic reloads after a failed collection. Overage itself
    /// stays as it was.
    fn suspend_auto_reload(
        &self,
        payer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<()>> + Send;
}

/// A one-off credit purchase to start.
#[derive(Debug, Clone)]
pub struct CreditCheckoutRequest {
    /// The payer's Stripe customer.
    pub customer_id: String,
    /// The payer, stamped on the session so the webhook can book it.
    pub payer: MacroUserIdStr<'static>,
    /// Pack size, customer cents.
    pub amount_cents: i64,
    /// Where Stripe returns the user after paying.
    pub success_url: String,
    /// Where Stripe returns the user on cancel.
    pub cancel_url: String,
}

/// An overage chunk to invoice.
#[derive(Debug, Clone)]
pub struct OverageChargeRequest {
    /// The payer's Stripe customer.
    pub customer_id: String,
    /// The reserved charge; doubles as the idempotency key, so opening the
    /// same charge twice yields the same invoice.
    pub charge_id: Uuid,
    /// Amount, customer cents.
    pub amount_cents: i64,
    /// Line description shown on the invoice.
    pub description: String,
    /// Which subscription pays this charge.
    pub scope: SubscriptionScope,
}

/// An automatic credit reload to invoice.
#[derive(Debug, Clone)]
pub struct CreditReloadRequest {
    /// The payer's Stripe customer.
    pub customer_id: String,
    /// The payer, stamped on the invoice so the webhook can book the credits.
    pub payer: MacroUserIdStr<'static>,
    /// The reserved reload; doubles as the idempotency key, so opening the
    /// same reload twice yields the same invoice.
    pub reload_id: Uuid,
    /// Amount, customer cents.
    pub amount_cents: i64,
    /// Line description shown on the invoice.
    pub description: String,
    /// Which subscription pays this reload.
    pub scope: SubscriptionScope,
}

/// The payment provider.
pub trait PaymentGateway: Send + Sync + 'static {
    /// Start a Checkout Session for a credit pack; returns the hosted URL.
    fn create_credit_checkout(
        &self,
        request: CreditCheckoutRequest,
    ) -> impl Future<Output = Result<String>> + Send;

    /// Retired direct usage billing capability. Adapters must reject opening
    /// these invoices without creating payment-provider objects.
    fn open_overage_invoice(
        &self,
        request: OverageChargeRequest,
    ) -> impl Future<Output = Result<String>> + Send;

    /// Open a finalized invoice for exactly this credit reload, excluding other
    /// pending items. [`CreditReloadRequest::scope`] selects the active or trialing
    /// subscription. Ambiguous routing fails. Missing subscription routing fails
    /// unless a retry finds an invoice with a stored payment method. Returns the invoice id;
    /// idempotent on `reload_id`.
    fn open_credit_reload_invoice(
        &self,
        request: CreditReloadRequest,
    ) -> impl Future<Output = Result<String>> + Send;

    /// Collect an automatic credit reload invoice. Historical direct usage
    /// invoices must be rejected. `charge_id` is the reload id and only keeps
    /// the idempotency key unique. `scope` is the
    /// payer's current subscription scope. A scope stamped on the invoice
    /// overrides it. Invoices without that stamp use `scope`. Distinct
    /// effective methods in the chosen scope fail with
    /// [`BillingError::Payment`](super::BillingError::Payment).
    /// If no active or trialing subscription matches, an invoice-stored
    /// payment method may still collect the existing debt.
    ///
    /// [`InvoicePayment::Paid`] when it is paid; `Declined` or
    /// `AuthenticationRequired` when it was not and the invoice stays open
    /// for the provider's own retries (the webhook reports the outcome);
    /// `Err` when the provider could not be reached or rejected the request.
    fn pay_overage_invoice(
        &self,
        charge_id: Uuid,
        invoice_id: &str,
        scope: SubscriptionScope,
    ) -> impl Future<Output = Result<InvoicePayment>> + Send;

    /// Void an open credit reload invoice so it can never charge the card,
    /// for example before the payer pays the same pack through checkout.
    /// Reports [`InvoiceVoid::Paid`] when it was collected first.
    fn void_credit_invoice(
        &self,
        invoice_id: &str,
    ) -> impl Future<Output = Result<InvoiceVoid>> + Send;

    /// Whether a charge in `scope` has a card to collect from: the
    /// subscription's or the customer's default payment method, or a legacy
    /// default source. `Ok(false)` when there is none (for example after the
    /// payer removed their card in the billing portal) or no active or
    /// trialing subscription matches `scope`.
    fn has_payment_method(
        &self,
        customer_id: &str,
        scope: SubscriptionScope,
    ) -> impl Future<Output = Result<bool>> + Send;

    /// The current period of the customer's subscription in `scope`. Active or
    /// trialing subscriptions win over past-due or unpaid ones. `Ok(None)` when
    /// no non-canceled subscription exists or the gateway cannot read
    /// subscriptions. Chosen subscriptions that disagree on the period are a
    /// [`BillingError::Payment`](super::BillingError::Payment).
    fn subscription_period(
        &self,
        customer_id: &str,
        scope: SubscriptionScope,
    ) -> impl Future<Output = Result<Option<BillingPeriod>>> + Send;
}

/// Finds whose settlement may be outstanding, for the periodic sweep in the
/// service that owns Stripe ([`SettlementSweep`](super::sweep::SettlementSweep)).
pub trait SettlementCandidates: Send + Sync + 'static {
    /// Users and payers worth settling: anyone who recorded counted usage at
    /// or after `since`, payers holding a credit reload that was reserved but
    /// never collected, and payers whose anchored subscription period began
    /// or ended at or after `since` (so a period that just closed is booked
    /// even when nobody uses AI afterwards). Deduplicated; the order is
    /// unspecified.
    fn candidates(
        &self,
        since: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>>> + Send;
}

/// Asks whoever owns Stripe to settle a payer. Fire-and-forget: services that
/// only read billing state (the gate in DCS) use this instead of settling.
pub trait SettlementTrigger: Send + Sync + 'static {
    /// Request settlement for `payer`.
    fn request_settlement(&self, payer: MacroUserIdStr<'static>);
}

/// A [`SettlementTrigger`] that does nothing, for services that settle
/// in-process or never need to.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpSettlementTrigger;

impl SettlementTrigger for NoOpSettlementTrigger {
    fn request_settlement(&self, _payer: MacroUserIdStr<'static>) {}
}

/// Existing billing use cases offered to inbound adapters and other services.
///
/// Admission and aggregate settlement here retain legacy semantics. Activated
/// public-allowance traffic must instead use the awaited financial funding port
/// (`ai_usage::domain::ports::InvocationFunding`) backed by the reservation and
/// allocation rules in [`super::policy`]. It must never also enter legacy settlement.
pub trait BillingService: Send + Sync + 'static {
    /// Apply a verified transition. Only a new highest plan in the billing
    /// period resets usage;
    /// recorded costs, prepaid credits and existing charges remain intact.
    fn change_plan(
        &self,
        user: &MacroUserIdStr<'_>,
        change: super::plan_change::PlanChange,
    ) -> impl Future<Output = Result<()>> + Send;

    /// May `user` start another AI request?
    ///
    /// Admission is a read of the position at this instant; usage is
    /// metered after the completion, so requests that are in flight together
    /// can each be admitted against the same headroom. The overshoot is
    /// bounded by one completion per concurrent request, is priced at the
    /// same markup as everything else, and can only exceed the payer's overage
    /// cap by that much. Reserving capacity per request would need a second
    /// ledger write on every completion; the gate deliberately does not.
    fn check_allowance(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<AllowanceDecision>> + Send;

    /// What [`Self::check_allowance`] decides on, read the same way: for a
    /// host that must notice when a refused user can spend again.
    fn allowance_position(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<AllowancePosition>> + Send;

    /// The user's current-period position.
    fn snapshot(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<UsageSnapshot>> + Send;

    /// What the user's counted AI usage in the current or previous period
    /// went to, by category, as shares of the usage and of the limit.
    fn usage_breakdown(
        &self,
        user: &MacroUserIdStr<'_>,
        period: BreakdownPeriod,
    ) -> impl Future<Output = Result<UsageBreakdown>> + Send;

    /// Book each seat's usage beyond its own allowance for the payer of `user`
    /// from shared prepaid credits. Settles the current period and, before
    /// it, every closed period still inside the reconciliation window
    /// ([`RECONCILED_CLOSED_PERIODS`](super::service::RECONCILED_CLOSED_PERIODS)),
    /// so usage that ran past a period boundary is booked without a customer
    /// action. Only the current period may trigger an automatic credit
    /// reload. A closed period is settled against the per-seat allowances
    /// frozen while it was open, not the live plan or seat list.
    fn settle(&self, user: &MacroUserIdStr<'_>) -> impl Future<Output = Result<()>> + Send;

    /// Retired direct usage opt-in. Enabling is rejected; disabling remains
    /// supported for older clients. Payer only.
    fn update_overage(
        &self,
        user: &MacroUserIdStr<'_>,
        enabled: bool,
        limit_cents: i64,
    ) -> impl Future<Output = Result<UsageSnapshot>> + Send;

    /// Turn automatic credit reloads on with
    /// `thresholds` or off. Payer only. Enabling validates the thresholds,
    /// clears the retired direct-charge cap and both
    /// suspensions, and settles right away, so a balance already under the
    /// minimum reloads immediately. Disabling keeps the stored thresholds.
    fn update_auto_reload(
        &self,
        user: &MacroUserIdStr<'_>,
        enabled: bool,
        thresholds: AutoReloadThresholds,
    ) -> impl Future<Output = Result<UsageSnapshot>> + Send;

    /// Start a credit-pack purchase. Payer only. Returns the Checkout URL.
    fn create_credit_checkout(
        &self,
        user: &MacroUserIdStr<'_>,
        amount_cents: i64,
        success_url: String,
        cancel_url: String,
    ) -> impl Future<Output = Result<String>> + Send;

    /// Buy a credit pack now, charged to the payer's card on file. Any paid,
    /// metered member of the payer's team may buy, within the monthly credit
    /// limit: the payer's configured limit, or for a member when none is set,
    /// the plan's default. Credits are booked and usage settled once paid.
    fn purchase_credits(
        &self,
        user: &MacroUserIdStr<'_>,
        amount_cents: i64,
    ) -> impl Future<Output = Result<CreditPurchase>> + Send;

    /// Book a completed credit purchase (webhook). Idempotent on
    /// `stripe_reference`.
    fn apply_credit_purchase(
        &self,
        payer: &MacroUserIdStr<'_>,
        amount_cents: i64,
        stripe_reference: &str,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Record the payer's explicit subscription interval. Optional verified item
    /// facts feed the gated renewal use case; bare anchors remain legacy-only.
    fn sync_period(
        &self,
        payer: &MacroUserIdStr<'_>,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        verified: Option<super::period::SubscriptionPeriod>,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Record the outcome of an overage invoice (webhook). Unknown invoices
    /// are ignored.
    fn mark_overage_invoice(
        &self,
        stripe_invoice_id: &str,
        paid: bool,
    ) -> impl Future<Output = Result<()>> + Send;

    /// Record the outcome of a credit reload invoice (webhook). Unknown
    /// invoices are ignored. A paid invoice books its credits once, even when
    /// the collector already did, and settles; a failed automatic reload
    /// pauses automatic reloads, while a failed purchase changes nothing else.
    /// `reload_id` is the reload id stamped on the invoice, used to find a
    /// paid invoice that never reached its row.
    fn mark_credit_reload_invoice(
        &self,
        stripe_invoice_id: &str,
        reload_id: Option<Uuid>,
        paid: bool,
    ) -> impl Future<Output = Result<()>> + Send;
}
