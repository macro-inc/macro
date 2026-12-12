//! The billing service: the gate, the summary, settings, credit purchases, and
//! settlement.

#[cfg(test)]
mod test;

use super::invite_reward::capped_free_bonus_cents;
use super::ledger::{SettlementPolicy, build_snapshot, decide};
use super::models::{
    AiUsageBilling, AllowanceDecision, AllowancePosition, AllowanceStore, AutoReloadMonthlyBudget,
    AutoReloadThresholds, BillingError, BillingPeriod, BillingSettings, CREDIT_PACKS_CENTS,
    CreditPurchase, CreditPurchaseSnapshot, CreditPurchaseStatus, CreditReloadKind,
    CreditReloadStatus, Entitlement, MIN_STRIPE_CHARGE_CENTS, OVERAGE_CHARGE_THRESHOLD_CENTS,
    OverageChargeStatus, PayerScope, PeriodAllowance, PeriodLedger, Result, SeatAllowance,
    SeatUsage, SubscriptionScope, UsageSnapshot,
};
use super::period::{PeriodSync, SubscriptionPeriod};
use super::ports::{
    BillingRepo, BillingService, CreditCheckoutRequest, CreditReloadRequest, EntitlementSource,
    InvoicePayment, InvoiceVoid, PaymentGateway, PendingReload, PurchaseReservation, UsageReader,
};
use super::pricing::AiPricing;
use super::realtime::{NoOpUsageChangePublisher, UsageChange, UsageChangePublisher};
use ai_usage_core::AiUsageEnforcement;
use chrono::{DateTime, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use macro_uuid::Uuid;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// How long a payer whose subscription period read came back empty, failed,
/// or did not contain `now` meters the fallback period before the next read.
/// A miss stores nothing, so without this every AI request from that payer
/// would read the provider again. One minute bounds that to one read per
/// payer per process while Stripe rolls a period or a provider recovers.
const PERIOD_MISS_BACKOFF: chrono::Duration = chrono::Duration::minutes(1);
/// Reservations one purchase may make while retiring stale invoices (a void
/// one, or a declined pack the buyer did not pick) before giving up.
const MAX_PURCHASE_ATTEMPTS: usize = 3;

/// How many closed periods behind the open one a settlement reconciles.
///
/// Every period frozen inside this window is settled against its own freeze
/// before the open period is, so usage left unsettled when a period closed
/// (a tail that ran past the boundary, a settlement request that was lost)
/// is booked from credits by whichever settlement comes next rather than
/// waiting on a customer action. Three periods is a bound on the work a
/// settlement does, not on how long usage stays owed: the periodic sweep
/// settles every recently observed payer, so a closed period normally
/// reconciles within a day of ending.
pub const RECONCILED_CLOSED_PERIODS: u32 = 3;

/// The billing service over its four ports.
#[derive(Clone)]
pub struct BillingServiceImpl<E, U, R, P> {
    entitlements: E,
    usage: U,
    repo: R,
    payments: P,
    pricing: AiPricing,
    enforcement: AiUsageEnforcement,
    billing: AiUsageBilling,
    period_sync: Option<Arc<dyn PeriodSync>>,
    /// Payers whose last subscription period read missed, and until when the
    /// read is not repeated. Shared by clones so every holder of this service
    /// in a process backs off together.
    period_misses: Arc<Mutex<HashMap<String, DateTime<Utc>>>>,
    /// Announces committed changes to live usage readers.
    changes: Arc<dyn UsageChangePublisher>,
}

impl<E, U, R, P> BillingServiceImpl<E, U, R, P> {
    /// Construct over the four ports with the configured pricing, and with quota
    /// enforcement and settlement both disabled. Production composition must
    /// explicitly install each configured policy.
    pub fn new(entitlements: E, usage: U, repo: R, payments: P, pricing: AiPricing) -> Self {
        Self {
            entitlements,
            usage,
            repo,
            payments,
            pricing,
            enforcement: AiUsageEnforcement::Disabled,
            billing: AiUsageBilling::Disabled,
            period_sync: None,
            period_misses: Arc::default(),
            changes: Arc::new(NoOpUsageChangePublisher),
        }
    }

    /// The pricing this service was composed with.
    pub const fn pricing(&self) -> AiPricing {
        self.pricing
    }

    /// Configure quota enforcement independently of settlement.
    pub fn with_enforcement(mut self, enforcement: AiUsageEnforcement) -> Self {
        self.enforcement = enforcement;
        self
    }

    /// Configure settlement (credit consumption and automatic reloads) from
    /// the host's `ENABLE_AI_USAGE_BILLING` policy, independently of admission.
    pub fn with_billing(mut self, billing: AiUsageBilling) -> Self {
        self.billing = billing;
        self
    }

    /// Announce every committed change to a payer's or seat's position to
    /// live usage readers through `changes`. Without it nothing is announced.
    pub fn with_change_publisher(mut self, changes: Arc<dyn UsageChangePublisher>) -> Self {
        self.changes = changes;
        self
    }

    /// Install verified renewal activation at the composition root only after the
    /// producer and rollout gates pass. Absence never authorizes the new policy.
    pub fn with_period_sync(mut self, period_sync: Arc<dyn PeriodSync>) -> Self {
        self.period_sync = Some(period_sync);
        self
    }
}

/// Whether settling a period may first top up credits automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReloadCheck {
    /// A closed period is settled from what is on hand.
    Skip,
    /// The open period reloads credits before consuming them.
    Current,
}

/// `cents` as a dollar amount for an invoice line, e.g. `$95.00`.
fn dollars(cents: i64) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

/// Everything resolved for one user at one instant.
struct Position {
    entitlement: Entitlement,
    settings: BillingSettings,
    period: BillingPeriod,
}

fn usage_for(user: &MacroUserIdStr<'_>, usage: &[SeatUsage]) -> i64 {
    usage
        .iter()
        .find(|entry| entry.user.as_ref() == user.as_ref())
        .map(|entry| entry.used_cents)
        .unwrap_or(0)
}

/// Cost cents of usage beyond each seat's own allowance, summed for the payer.
fn chargeable_cost_cents(seats: &[SeatAllowance], usage: &[SeatUsage]) -> i64 {
    seats
        .iter()
        .map(|seat| {
            usage
                .iter()
                .find(|usage| usage.user == seat.user)
                .and_then(|usage| usage.chargeable_cost_cents)
                .unwrap_or_else(|| (usage_for(&seat.user, usage) - seat.included_cents).max(0))
        })
        .sum()
}

fn same_seat_pairs(left: &[SeatAllowance], right: &[SeatAllowance]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut left_pairs: Vec<(&str, i64)> = left
        .iter()
        .map(|seat| (seat.user.as_ref(), seat.included_cents))
        .collect();
    let mut right_pairs: Vec<(&str, i64)> = right
        .iter()
        .map(|seat| (seat.user.as_ref(), seat.included_cents))
        .collect();
    left_pairs.sort_unstable();
    right_pairs.sort_unstable();
    left_pairs == right_pairs
}

impl<E, U, R, P> BillingServiceImpl<E, U, R, P>
where
    E: EntitlementSource,
    U: UsageReader,
    R: BillingRepo,
    P: PaymentGateway,
{
    async fn position(&self, user: &MacroUserIdStr<'_>, now: DateTime<Utc>) -> Result<Position> {
        let first = self.entitlements.entitlement(user).await?;
        let settings = self.repo.settings(&first.payer).await?;
        let period = self.usage_period(&first, settings.period_anchor, now).await;
        if !first.is_metered() {
            return Ok(Position {
                entitlement: first,
                settings,
                period,
            });
        }
        let Some(open) = period.open_start(now) else {
            return Ok(Position {
                entitlement: first,
                settings,
                period,
            });
        };
        let stored = self
            .repo
            .period_allowance(&first.payer, open.start())
            .await?;
        if stored.as_ref().is_some_and(|allowance| {
            same_seat_pairs(&allowance.seats, &first.seat_allowances(self.pricing))
        }) {
            return Ok(Position {
                entitlement: first,
                settings,
                period,
            });
        }

        let entitlement = match &first.scope {
            PayerScope::Personal => first.clone(),
            PayerScope::TeamOwner { .. } | PayerScope::TeamMember { .. } => {
                self.entitlements.entitlement(user).await?
            }
        };
        if entitlement.payer.as_ref() != first.payer.as_ref() {
            // `settings.seat_generation` was read for `first.payer`.
            let settings = self.repo.settings(&entitlement.payer).await?;
            let period = self
                .usage_period(&entitlement, settings.period_anchor, now)
                .await;
            return Ok(Position {
                entitlement,
                settings,
                period,
            });
        }
        if !entitlement.is_metered() {
            return Ok(Position {
                entitlement,
                settings,
                period,
            });
        }

        // A conflict means a release already wrote the row. The next observation refreshes.
        match self
            .repo
            .store_open_allowance(
                &entitlement.payer,
                open,
                &entitlement.seat_allowances(self.pricing),
                settings.seat_generation,
            )
            .await?
        {
            AllowanceStore::Stored | AllowanceStore::Conflict => Ok(Position {
                entitlement,
                settings,
                period,
            }),
        }
    }

    async fn usage_period(
        &self,
        entitlement: &Entitlement,
        anchor: Option<(DateTime<Utc>, DateTime<Utc>)>,
        now: DateTime<Utc>,
    ) -> BillingPeriod {
        if !entitlement.tier.is_paid() {
            // The free cap is monthly. A Stripe anchor left behind by a lapsed
            // subscription says nothing about a free user's period.
            return BillingPeriod::calendar_month(now);
        }
        if let Some(period) = BillingPeriod::covering(anchor, now) {
            return period;
        }
        if !entitlement.is_metered() {
            return BillingPeriod::current(anchor, now);
        }
        let payer = &entitlement.payer;
        if self.period_read_missed_recently(payer, now) {
            tracing::debug!(
                "subscription period read missed recently; metering the fallback period"
            );
            return BillingPeriod::current(anchor, now);
        }
        let read = match self.entitlements.stripe_customer_id(payer).await {
            Ok(Some(customer_id)) => {
                self.payments
                    .subscription_period(&customer_id, SubscriptionScope::from(&entitlement.scope))
                    .await
            }
            Ok(None) => Ok(None),
            Err(e) => Err(e),
        };
        match read {
            Ok(Some(period)) => {
                let period = period.month_containing(now);
                let Some(adopted) = period.adopted(anchor, now) else {
                    tracing::warn!(
                        period_start = %period.start,
                        period_end = %period.end,
                        "subscription period past the stored anchor does not contain now; metering the fallback period"
                    );
                    self.note_period_miss(payer, now);
                    return BillingPeriod::current(anchor, now);
                };
                let _ = self
                    .repo
                    .set_period(payer, adopted.start, adopted.end)
                    .await
                    .inspect_err(
                        |e| tracing::warn!(error = ?e, "storing the subscription period failed"),
                    );
                adopted
            }
            Ok(None) => {
                tracing::debug!("no subscription period to read; metering the fallback period");
                self.note_period_miss(payer, now);
                BillingPeriod::current(anchor, now)
            }
            Err(e) => {
                tracing::warn!(
                    error = ?e,
                    "reading the subscription period failed; metering the fallback period"
                );
                self.note_period_miss(payer, now);
                BillingPeriod::current(anchor, now)
            }
        }
    }

    fn period_read_missed_recently(&self, payer: &MacroUserIdStr<'_>, now: DateTime<Utc>) -> bool {
        self.period_misses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(payer.as_ref())
            .is_some_and(|until| now < *until)
    }

    fn note_period_miss(&self, payer: &MacroUserIdStr<'_>, now: DateTime<Utc>) {
        let mut misses = self
            .period_misses
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        misses.retain(|_, until| now < *until);
        misses.insert(payer.as_ref().to_string(), now + PERIOD_MISS_BACKOFF);
    }

    async fn release_at(
        &self,
        team_id: Uuid,
        member: &MacroUserIdStr<'_>,
        now: DateTime<Utc>,
    ) -> Result<()> {
        let Some(payer) = self.entitlements.team_payer(team_id).await? else {
            return Ok(());
        };
        if payer.as_ref() == member.as_ref() {
            return Ok(());
        }
        let settings = self.repo.settings(&payer).await?;
        let anchor = settings.period_anchor;
        let period = match BillingPeriod::covering(anchor, now) {
            Some(period) => period,
            None => match self.entitlements.entitlement(&payer).await {
                Ok(entitlement) => self.usage_period(&entitlement, anchor, now).await,
                Err(e) => {
                    tracing::warn!(
                        error = ?e,
                        "reading the payer entitlement failed; releasing in the fallback period"
                    );
                    BillingPeriod::current(anchor, now)
                }
            },
        };
        let Some(open) = period.open_start(now) else {
            return Ok(());
        };
        self.repo.release_open_seat(&payer, open, member).await?;
        self.announce_payer(&payer).await;
        self.changes
            .publish(UsageChange::Seat(member.clone().into_owned()))
            .await;
        Ok(())
    }

    async fn snapshot_at(
        &self,
        user: &MacroUserIdStr<'_>,
        position: &Position,
    ) -> Result<UsageSnapshot> {
        let Position {
            entitlement,
            settings,
            period,
        } = position;
        let (used_cents, chargeable_customer_cents, ledger, credit_balance_cents) =
            if entitlement.tier.is_paid() {
                let seats = entitlement.seat_allowances(self.pricing);
                let users: Vec<_> = seats.iter().map(|seat| seat.user.clone()).collect();
                let usage = self.usage.usage_cost_cents_by_user(&users, *period).await?;
                let seats = self
                    .repo
                    .legacy_seats(&entitlement.payer, *period, seats)
                    .await?;
                let used = if seats.iter().any(|seat| seat.user.as_ref() == user.as_ref()) {
                    usage_for(user, &usage)
                } else {
                    0
                };
                let chargeable = self
                    .pricing
                    .extra_customer_cents(chargeable_cost_cents(&seats, &usage));
                let ledger = self
                    .repo
                    .period_ledger(&entitlement.payer, period.start)
                    .await?;
                let balance = self.repo.credit_balance_cents(&entitlement.payer).await?;
                (used, chargeable, ledger, balance)
            } else if entitlement.unlimited {
                Default::default()
            } else {
                // Free users are hard-capped at their own allowance: only their
                // usage matters, and there is no ledger, credit, or overage to read.
                let users = [user.clone().into_owned()];
                let usage = self.usage.usage_cost_cents_by_user(&users, *period).await?;
                (usage_for(user, &usage), 0, PeriodLedger::default(), 0)
            };
        // Invites and referrals raise a free user's monthly allowance.
        let free_bonus_cost_cents = if entitlement.tier.is_paid() || entitlement.unlimited {
            0
        } else {
            capped_free_bonus_cents(self.repo.free_allowance_bonus_cents(user).await?)
        };
        Ok(build_snapshot(
            user,
            entitlement,
            settings,
            *period,
            used_cents,
            chargeable_customer_cents,
            ledger,
            credit_balance_cents,
            free_bonus_cost_cents,
            self.pricing,
        ))
    }

    /// The closed periods to settle before `current`, oldest first.
    ///
    /// Every period frozen within the last [`RECONCILED_CLOSED_PERIODS`]
    /// periods is one of them, keyed exactly as its ledger, and ending where
    /// the next period begins: periods are contiguous, and counted usage only
    /// lands in a period that was observed, so the usage between two freezes
    /// belongs to the earlier one. When nothing was frozen since the derived
    /// previous period began, that derived period is settled instead, as it
    /// always was, so a closed period that was never observed is still
    /// flushed from the live entitlement; the last frozen period then ends
    /// where the derived one begins, so no usage is settled under two keys.
    async fn closed_periods(
        &self,
        payer: &MacroUserIdStr<'_>,
        current: BillingPeriod,
    ) -> Result<Vec<BillingPeriod>> {
        let mut since = current;
        for _ in 0..RECONCILED_CLOSED_PERIODS {
            since = since.previous();
        }
        let starts = self
            .repo
            .frozen_period_starts(payer, since.start, current.start)
            .await?;
        let previous = current.previous();
        let previous_was_frozen = starts.iter().any(|start| *start >= previous.start);
        let last_end = if previous_was_frozen {
            current.start
        } else {
            previous.start
        };
        let mut periods: Vec<BillingPeriod> = starts
            .iter()
            .enumerate()
            .map(|(index, &start)| BillingPeriod {
                start,
                end: starts.get(index + 1).copied().unwrap_or(last_end),
            })
            .collect();
        if !previous_was_frozen {
            periods.push(previous);
        }
        Ok(periods)
    }

    /// Per-seat allowances to settle `period` with.
    ///
    /// A closed period uses the freeze recorded while it was open. An open
    /// period (or a closed one that was never observed) uses the live
    /// entitlement.
    async fn allowance_for_period(
        &self,
        entitlement: &Entitlement,
        period: BillingPeriod,
        now: DateTime<Utc>,
    ) -> Result<Vec<SeatAllowance>> {
        if period.has_ended(now) {
            match self
                .repo
                .period_allowance(&entitlement.payer, period.start)
                .await?
            {
                Some(PeriodAllowance { seats }) => return Ok(seats),
                None => {
                    tracing::warn!(
                        period_start = %period.start,
                        "settling a closed period with no frozen allowance; using current entitlement"
                    );
                }
            }
        }
        Ok(entitlement.seat_allowances(self.pricing))
    }

    /// Settle one period for a payer: top up credits when automatic reload
    /// asks for it, book uncovered usage from credits, then reserve and
    /// consume prepaid credits. Direct usage charges are never collected.
    #[tracing::instrument(skip(self, entitlement), err)]
    async fn settle_period(
        &self,
        entitlement: &Entitlement,
        period: BillingPeriod,
        now: DateTime<Utc>,
        reload: ReloadCheck,
    ) -> Result<bool> {
        let seats = self.allowance_for_period(entitlement, period, now).await?;
        let users: Vec<_> = seats.iter().map(|seat| seat.user.clone()).collect();
        let usage = self.usage.usage_cost_cents_by_user(&users, period).await?;
        // Read policy AFTER analytics. V1 execution requires a committed binding,
        // so any V1 analytics just observed must now be excluded. Filtering before
        // the usage read would race renewal activation and could double bill.
        let seats = self
            .repo
            .legacy_seats(&entitlement.payer, period, seats)
            .await?;
        let chargeable_cost = chargeable_cost_cents(&seats, &usage);
        // Mark up the cumulative total, never an increment: the repository
        // books the difference from what earlier settlements already covered.
        let chargeable_customer_cents = self.pricing.extra_customer_cents(chargeable_cost);
        let reloaded = if reload == ReloadCheck::Current {
            // Before credits are consumed, so the top-up covers this usage
            // from prepaid credits.
            self.reload_credits(entitlement, period.start, chargeable_customer_cents, now)
                .await?
        } else {
            false
        };
        if chargeable_cost == 0 {
            return Ok(reloaded);
        }

        let outcome = self
            .repo
            .apply_settlement(
                &entitlement.payer,
                period.start,
                chargeable_customer_cents,
                SettlementPolicy {
                    // Disable both new charges and retries of historical charges.
                    overage_active: false,
                    overage_limit_cents: 0,
                    charge_threshold_cents: OVERAGE_CHARGE_THRESHOLD_CENTS,
                    period_ended: period.has_ended(now),
                },
            )
            .await?;

        if outcome.consumed_credits_cents > 0 {
            tracing::info!(
                cents = outcome.consumed_credits_cents,
                "applied prepaid credits to ai usage"
            );
        }

        Ok(reloaded || outcome.consumed_credits_cents > 0 || outcome.pending_charge.is_some())
    }

    /// Reserve and collect an automatic credit reload when the payer's
    /// balance, net of the usage this settlement is about to consume, is
    /// under their minimum. A card or customer problem is logged and left to
    /// the webhook or the next attempt: it leaves unfunded usage uncovered
    /// and never blocks the summary read that triggered settlement.
    async fn reload_credits(
        &self,
        entitlement: &Entitlement,
        period_start: DateTime<Utc>,
        chargeable_customer_cents: i64,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let Some(reload) = self
            .repo
            .reserve_credit_reload(
                &entitlement.payer,
                period_start,
                chargeable_customer_cents,
                now,
            )
            .await?
        else {
            return Ok(false);
        };
        // A reserved reload changes the position whatever its payment does:
        // it counts against the monthly limit, or a failure pauses reloads.
        match self
            .collect_credit_charge(entitlement, reload, CreditReloadKind::Automatic)
            .await
        {
            Ok(_) => Ok(true),
            Err(e @ (BillingError::Payment(_) | BillingError::NoStripeCustomer)) => {
                tracing::warn!(
                    error = ?e,
                    "automatic credit reload failed; unfunded usage remains uncovered"
                );
                Ok(true)
            }
            Err(e) => Err(e),
        }
    }

    /// Collect a reserved card charge for credits: open its invoice (or pick
    /// up the one an earlier attempt opened), try to pay it, and book the
    /// credits once paid. Reports how the payment ended. A purchase whose card
    /// needs authentication has its invoice voided, since the payer pays
    /// through checkout instead; an automatic reload keeps it open like a
    /// decline. A failure marks the charge failed; for an automatic reload it also pauses
    /// automatic reloads until the payer saves their settings again. A
    /// recorded invoice stays on the row because Stripe may still collect it,
    /// in which case the webhook books the credits.
    async fn collect_credit_charge(
        &self,
        entitlement: &Entitlement,
        reload: PendingReload,
        kind: CreditReloadKind,
    ) -> Result<InvoicePayment> {
        let payer = &entitlement.payer;
        let scope = SubscriptionScope::from(&entitlement.scope);
        let customer_id = match self.entitlements.stripe_customer_id(payer).await {
            Ok(Some(customer_id)) => customer_id,
            Ok(None) => {
                tracing::warn!("credit reload reserved but payer has no stripe customer");
                self.fail_credit_charge(payer, reload.id, kind).await?;
                return Err(BillingError::NoStripeCustomer);
            }
            Err(e) => {
                self.fail_credit_charge(payer, reload.id, kind).await?;
                return Err(e);
            }
        };

        let invoice_id = match reload.stripe_invoice_id.clone() {
            Some(invoice_id) => invoice_id,
            None => {
                let description = match kind {
                    CreditReloadKind::Automatic => format!(
                        "Macro AI credits, automatic reload of {}",
                        dollars(reload.amount_cents)
                    ),
                    CreditReloadKind::Purchase => {
                        format!("Macro AI credits, {}", dollars(reload.amount_cents))
                    }
                };
                match self
                    .payments
                    .open_credit_reload_invoice(CreditReloadRequest {
                        customer_id,
                        payer: payer.clone(),
                        reload_id: reload.id,
                        amount_cents: reload.amount_cents,
                        description,
                        scope,
                    })
                    .await
                {
                    Ok(invoice_id) => invoice_id,
                    Err(e) => {
                        tracing::error!(
                            error = ?e,
                            cents = reload.amount_cents,
                            "ai credit reload invoice could not be opened"
                        );
                        self.fail_credit_charge(payer, reload.id, kind).await?;
                        return Err(e);
                    }
                }
            }
        };
        // Record the invoice before collecting: if this process dies here the
        // next settlement pays this invoice instead of opening another.
        self.repo
            .finish_credit_reload(reload.id, Some(&invoice_id), CreditReloadStatus::Pending)
            .await?;

        match self
            .payments
            .pay_overage_invoice(reload.id, &invoice_id, scope)
            .await
        {
            Ok(InvoicePayment::Paid) => {
                self.repo
                    .record_credit_reload(payer, reload.amount_cents, &invoice_id, kind)
                    .await?;
                self.repo
                    .finish_credit_reload(reload.id, Some(&invoice_id), CreditReloadStatus::Paid)
                    .await?;
                tracing::info!(
                    cents = reload.amount_cents,
                    invoice = %invoice_id,
                    %kind,
                    "collected ai credit charge"
                );
                Ok(InvoicePayment::Paid)
            }
            Ok(InvoicePayment::AuthenticationRequired) if kind == CreditReloadKind::Purchase => {
                tracing::info!(
                    cents = reload.amount_cents,
                    invoice = %invoice_id,
                    "ai credit purchase needs card authentication; voiding for checkout"
                );
                // Failed with its invoice first: if voiding fails, buying
                // again retries this invoice instead of waiting on it.
                self.repo
                    .finish_credit_reload(reload.id, Some(&invoice_id), CreditReloadStatus::Failed)
                    .await?;
                if self
                    .abandon_credit_purchase(payer, reload.id, reload.amount_cents, &invoice_id)
                    .await?
                {
                    return Ok(InvoicePayment::Paid);
                }
                Ok(InvoicePayment::AuthenticationRequired)
            }
            Ok(InvoicePayment::Declined | InvoicePayment::AuthenticationRequired) => {
                // Declined: the invoice stays open for Stripe's retries and
                // the webhook books the credits if one succeeds. A declined
                // purchase is marked failed so buying again retries this
                // invoice rather than waiting on it.
                if kind == CreditReloadKind::Purchase {
                    self.repo
                        .finish_credit_reload(
                            reload.id,
                            Some(&invoice_id),
                            CreditReloadStatus::Failed,
                        )
                        .await?;
                }
                tracing::info!(
                    cents = reload.amount_cents,
                    invoice = %invoice_id,
                    %kind,
                    "ai credit charge declined; invoice awaiting payment"
                );
                Ok(InvoicePayment::Declined)
            }
            Ok(InvoicePayment::Uncollectible) => {
                tracing::warn!(
                    cents = reload.amount_cents,
                    invoice = %invoice_id,
                    %kind,
                    "ai credit charge invoice is void or uncollectible"
                );
                match kind {
                    // Nothing can be charged; buying again starts over.
                    CreditReloadKind::Purchase => {
                        self.repo.void_credit_purchase(reload.id).await?;
                        Ok(InvoicePayment::Uncollectible)
                    }
                    CreditReloadKind::Automatic => {
                        self.fail_credit_charge(payer, reload.id, kind).await?;
                        Err(BillingError::Payment(anyhow::anyhow!(
                            "credit reload invoice {invoice_id} is void or uncollectible"
                        )))
                    }
                }
            }
            Err(e) => {
                tracing::error!(
                    error = ?e,
                    cents = reload.amount_cents,
                    invoice = %invoice_id,
                    "ai credit reload failed"
                );
                self.fail_credit_charge(payer, reload.id, kind).await?;
                Err(e)
            }
        }
    }

    /// Void a purchase's open invoice so it can never charge the card, before
    /// the payer pays through checkout instead. If Stripe collected it first,
    /// book the credits and return `true`.
    async fn abandon_credit_purchase(
        &self,
        payer: &MacroUserIdStr<'_>,
        reload_id: Uuid,
        amount_cents: i64,
        invoice_id: &str,
    ) -> Result<bool> {
        match self.payments.void_credit_invoice(invoice_id).await? {
            InvoiceVoid::Voided => {
                self.repo.void_credit_purchase(reload_id).await?;
                Ok(false)
            }
            InvoiceVoid::Paid => {
                self.repo
                    .record_credit_reload(
                        payer,
                        amount_cents,
                        invoice_id,
                        CreditReloadKind::Purchase,
                    )
                    .await?;
                self.repo
                    .finish_credit_reload(reload_id, Some(invoice_id), CreditReloadStatus::Paid)
                    .await?;
                Ok(true)
            }
        }
    }

    /// Apply freshly booked purchase credits to usage waiting on them.
    async fn settle_after_purchase(&self, user: &MacroUserIdStr<'_>) {
        if let Err(e) = self.settle(user).await {
            // The credits are booked; the next settlement applies them.
            tracing::warn!(error = ?e, "settlement after credit purchase failed");
        }
    }

    /// A charge that could not be collected. A failed automatic reload pauses
    /// automatic reloads until the payer saves their settings again; a failed
    /// purchase does not.
    async fn fail_credit_charge(
        &self,
        payer: &MacroUserIdStr<'_>,
        reload_id: Uuid,
        kind: CreditReloadKind,
    ) -> Result<()> {
        self.repo
            .finish_credit_reload(reload_id, None, CreditReloadStatus::Failed)
            .await?;
        match kind {
            CreditReloadKind::Automatic => self.repo.suspend_auto_reload(payer).await,
            CreditReloadKind::Purchase => Ok(()),
        }
    }

    /// The monthly credit limit on `user`'s one-time purchases: the payer's
    /// configured limit, or for a team member when none is set, their plan's
    /// default, so a member can never charge the team card without a limit.
    fn purchase_limit_cents(
        entitlement: &Entitlement,
        settings: &BillingSettings,
        user: &MacroUserIdStr<'_>,
    ) -> Option<i64> {
        settings.auto_reload.monthly_limit_cents.or_else(|| {
            if entitlement.is_payer(user) {
                None
            } else {
                entitlement.tier.default_auto_reload_monthly_limit_cents()
            }
        })
    }

    /// Buy a credit pack now; see [`BillingService::purchase_credits`].
    async fn buy_credits(
        &self,
        user: &MacroUserIdStr<'_>,
        amount_cents: i64,
    ) -> Result<CreditPurchase> {
        if !CREDIT_PACKS_CENTS.contains(&amount_cents) {
            return Err(BillingError::InvalidCreditAmount);
        }
        let now = Utc::now();
        let Position {
            entitlement,
            settings,
            ..
        } = self.position(user, now).await?;
        // Every billed seat may buy for the team; Free has nothing to fund and
        // Enterprise is never metered.
        if !entitlement.is_metered() {
            return Err(BillingError::FreePlan);
        }
        // A payer who removed their card can't be charged off-session; send
        // them to checkout instead of opening an invoice nobody can pay.
        let customer_id = self
            .entitlements
            .stripe_customer_id(&entitlement.payer)
            .await?
            .ok_or(BillingError::NoStripeCustomer)?;
        let scope = SubscriptionScope::from(&entitlement.scope);
        if !self
            .payments
            .has_payment_method(&customer_id, scope)
            .await?
        {
            // A purchase declined before the card was removed keeps an open
            // invoice; void it so a card added later can't collect it on top
            // of the checkout payment. One Stripe collected first is booked.
            let mut booked_cents = 0;
            for declined in self
                .repo
                .declined_credit_purchases(&entitlement.payer)
                .await?
            {
                if let Some(invoice_id) = declined.stripe_invoice_id.as_deref()
                    && self
                        .abandon_credit_purchase(
                            &entitlement.payer,
                            declined.id,
                            declined.amount_cents,
                            invoice_id,
                        )
                        .await?
                {
                    booked_cents += declined.amount_cents;
                }
            }
            if booked_cents > 0 {
                self.settle_after_purchase(user).await;
                return Ok(CreditPurchase {
                    amount_cents: booked_cents,
                    status: CreditPurchaseStatus::Paid,
                });
            }
            return Ok(CreditPurchase {
                amount_cents,
                status: CreditPurchaseStatus::PaymentMethodRequired,
            });
        }
        let limit = Self::purchase_limit_cents(&entitlement, &settings, user);
        // Each pass that does not end the purchase retires one stale invoice
        // (a void one, or a declined pack the buyer did not pick), so this is
        // bounded by the purchases that can be open at once.
        for _ in 0..MAX_PURCHASE_ATTEMPTS {
            let reload = match self
                .repo
                .reserve_credit_purchase(&entitlement.payer, user, amount_cents, limit, now)
                .await?
            {
                PurchaseReservation::New(reload) => reload,
                PurchaseReservation::Retry(reload) if reload.amount_cents == amount_cents => reload,
                PurchaseReservation::Retry(declined) => {
                    // The buyer picked a different pack than the declined one:
                    // void it rather than charge an amount they did not choose.
                    let collected = match declined.stripe_invoice_id.as_deref() {
                        Some(invoice_id) => {
                            self.abandon_credit_purchase(
                                &entitlement.payer,
                                declined.id,
                                declined.amount_cents,
                                invoice_id,
                            )
                            .await?
                        }
                        None => {
                            self.repo.void_credit_purchase(declined.id).await?;
                            false
                        }
                    };
                    if collected {
                        self.settle_after_purchase(user).await;
                        return Ok(CreditPurchase {
                            amount_cents: declined.amount_cents,
                            status: CreditPurchaseStatus::Paid,
                        });
                    }
                    continue;
                }
                PurchaseReservation::OverLimit { remaining_cents } => {
                    return Err(BillingError::CreditLimitExceeded { remaining_cents });
                }
                PurchaseReservation::InProgress => return Err(BillingError::PurchaseInProgress),
            };
            let charged_cents = reload.amount_cents;
            // Provider and storage errors surface as errors, never as a
            // decline that would send the buyer to update a working card.
            let status = match self
                .collect_credit_charge(&entitlement, reload, CreditReloadKind::Purchase)
                .await?
            {
                InvoicePayment::Paid => CreditPurchaseStatus::Paid,
                InvoicePayment::Declined => CreditPurchaseStatus::Declined,
                InvoicePayment::AuthenticationRequired => {
                    CreditPurchaseStatus::AuthenticationRequired
                }
                // A retried invoice that was voided in Stripe: reserve afresh.
                InvoicePayment::Uncollectible => continue,
            };
            if status == CreditPurchaseStatus::Paid {
                self.settle_after_purchase(user).await;
            }
            return Ok(CreditPurchase {
                amount_cents: charged_cents,
                status,
            });
        }
        Err(BillingError::Payment(anyhow::anyhow!(
            "credit purchase found no collectable invoice after {MAX_PURCHASE_ATTEMPTS} attempts"
        )))
    }

    /// Tell live usage readers that `payer`'s shared position changed.
    async fn announce_payer(&self, payer: &MacroUserIdStr<'_>) {
        self.changes
            .publish(UsageChange::Payer(payer.clone().into_owned()))
            .await;
    }

    fn require_payer(entitlement: &Entitlement, user: &MacroUserIdStr<'_>) -> Result<()> {
        if !entitlement.is_payer(user) {
            return Err(BillingError::NotPayer);
        }
        if !entitlement.tier.is_paid() {
            return Err(BillingError::FreePlan);
        }
        Ok(())
    }
}

/// A team seat moving between plans, as the teams domain reports it.
#[derive(Debug, Clone, Copy)]
pub struct SeatPlanTransition {
    /// Previous plan; Free when the seat had none.
    pub from: super::models::PlanTier,
    /// Destination plan.
    pub to: super::models::PlanTier,
    /// When the plan changed.
    pub at: DateTime<Utc>,
    /// Explicit provider interval for initial activation; otherwise billing
    /// resolves the member's current period.
    pub period: Option<(DateTime<Utc>, DateTime<Utc>)>,
}

impl<E, U, R, P> BillingServiceImpl<E, U, R, P>
where
    E: EntitlementSource,
    U: UsageReader,
    R: BillingRepo,
    P: PaymentGateway,
{
    /// Record a team seat's plan change once the provider accepted it.
    pub async fn change_seat_plan(
        &self,
        member: &MacroUserIdStr<'_>,
        change: SeatPlanTransition,
    ) -> Result<()> {
        let SeatPlanTransition { from, to, .. } = change;
        if from == to {
            return Ok(());
        }
        let period = if let Some((start, end)) = change.period {
            BillingPeriod { start, end }
        } else {
            let entitlement = self.entitlements.entitlement(member).await?;
            let settings = self.repo.settings(&entitlement.payer).await?;
            self.usage_period(&entitlement, settings.period_anchor, change.at)
                .await
        };
        BillingService::change_plan(
            self,
            member,
            super::plan_change::PlanChange {
                from,
                to,
                at: change.at,
                period,
            },
        )
        .await
    }

    /// Release the open seat `member` held on `team_id`.
    #[tracing::instrument(name = "release", skip(self, member), err)]
    pub async fn release_seat(&self, team_id: Uuid, member: &MacroUserIdStr<'_>) -> Result<()> {
        self.release_at(team_id, member, Utc::now()).await
    }
}

impl<E, U, R, P> BillingService for BillingServiceImpl<E, U, R, P>
where
    E: EntitlementSource,
    U: UsageReader,
    R: BillingRepo,
    P: PaymentGateway,
{
    #[tracing::instrument(skip(self, user), err)]
    async fn change_plan(
        &self,
        user: &MacroUserIdStr<'_>,
        change: super::plan_change::PlanChange,
    ) -> Result<()> {
        // History is keyed by the metered period, a month even on an annual
        // subscription.
        let change = super::plan_change::PlanChange {
            period: change.period.month_containing(change.at),
            ..change
        };
        if change.is_valid() {
            self.repo
                .record_plan_change(
                    user,
                    super::plan_change::RecordedPlanChange {
                        change,
                        previous_included_cents: change
                            .from
                            .is_paid()
                            .then(|| change.from.included_ai_cents_per_seat(self.pricing)),
                        new_included_cents: change
                            .to
                            .is_paid()
                            .then(|| change.to.included_ai_cents_per_seat(self.pricing)),
                    },
                )
                .await?;
            self.changes
                .publish(UsageChange::Seat(user.clone().into_owned()))
                .await;
        }
        Ok(())
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn check_allowance(&self, user: &MacroUserIdStr<'_>) -> Result<AllowanceDecision> {
        if !self.enforcement.is_enabled() {
            return Ok(AllowanceDecision::Allow);
        }
        let position = self.position(user, Utc::now()).await?;
        if position.entitlement.unlimited {
            return Ok(AllowanceDecision::Allow);
        }
        let snapshot = self.snapshot_at(user, &position).await?;
        Ok(decide(&snapshot))
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn allowance_position(&self, user: &MacroUserIdStr<'_>) -> Result<AllowancePosition> {
        let position = self.position(user, Utc::now()).await?;
        let snapshot = self.snapshot_at(user, &position).await?;
        Ok(AllowancePosition {
            decision: decide(&snapshot),
            tier: snapshot.tier,
            unlimited: snapshot.unlimited,
            remaining_cents: snapshot.remaining_cents,
            period_start: snapshot.period_start,
        })
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn snapshot(&self, user: &MacroUserIdStr<'_>) -> Result<UsageSnapshot> {
        let now = Utc::now();
        let position = self.position(user, now).await?;
        let mut snapshot = self.snapshot_at(user, &position).await?;
        // Summary-only read; allowance enforcement does not need monthly
        // credit-limit facts.
        if position.entitlement.is_metered() {
            let month = BillingPeriod::calendar_month(now);
            let committed_cents = self
                .repo
                .credit_reload_committed_cents(&position.entitlement.payer, month)
                .await?;
            if let Some(limit) = position.settings.auto_reload.monthly_limit_cents {
                snapshot.auto_reload.monthly_budget = Some(AutoReloadMonthlyBudget {
                    committed_cents,
                    resets_at: month.end,
                    limit_reached: limit.saturating_sub(committed_cents) < MIN_STRIPE_CHARGE_CENTS,
                });
            }
            snapshot.credit_purchase = Some(CreditPurchaseSnapshot {
                monthly_limit_cents: Self::purchase_limit_cents(
                    &position.entitlement,
                    &position.settings,
                    user,
                ),
                committed_cents,
                resets_at: month.end,
            });
        }
        // Keep the summary consistent with the configured allowance gate.
        if !self.enforcement.is_enabled() {
            snapshot.blocked_reason = None;
        }
        Ok(snapshot)
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn settle(&self, user: &MacroUserIdStr<'_>) -> Result<()> {
        // Guard every caller: summary reads, settings, purchases, and internal settlement.
        if !self.billing.is_enabled() {
            return Ok(());
        }
        let now = Utc::now();
        let position = self.position(user, now).await?;
        if !position.entitlement.is_metered() {
            return Ok(());
        }
        // Closed periods first, oldest to newest, so a tail that ran past a
        // boundary is flushed before the current period accrues. Closed-period
        // settlement uses the freeze recorded while that period was open, not
        // the live plan or seat list.
        let mut changed = false;
        for period in self
            .closed_periods(&position.entitlement.payer, position.period)
            .await?
        {
            changed |= self
                .settle_period(&position.entitlement, period, now, ReloadCheck::Skip)
                .await?;
        }
        changed |= self
            .settle_period(
                &position.entitlement,
                position.period,
                now,
                ReloadCheck::Current,
            )
            .await?;
        if changed {
            self.announce_payer(&position.entitlement.payer).await;
        }
        Ok(())
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn update_overage(
        &self,
        user: &MacroUserIdStr<'_>,
        enabled: bool,
        _limit_cents: i64,
    ) -> Result<UsageSnapshot> {
        let entitlement = self.entitlements.entitlement(user).await?;
        Self::require_payer(&entitlement, user)?;
        if enabled {
            return Err(BillingError::DirectUsageBillingDisabled);
        }
        self.repo
            .update_overage(&entitlement.payer, false, 0)
            .await?;
        self.announce_payer(&entitlement.payer).await;
        self.snapshot(user).await
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn update_auto_reload(
        &self,
        user: &MacroUserIdStr<'_>,
        enabled: bool,
        thresholds: AutoReloadThresholds,
    ) -> Result<UsageSnapshot> {
        let entitlement = self.entitlements.entitlement(user).await?;
        Self::require_payer(&entitlement, user)?;
        if !enabled {
            self.repo
                .update_auto_reload(&entitlement.payer, false, 0, None)
                .await?;
            self.announce_payer(&entitlement.payer).await;
            return self.snapshot(user).await;
        }
        thresholds.validate()?;
        // Preserve the stored reload opt-in, without a direct-charge cap.
        self.repo
            .update_auto_reload(&entitlement.payer, true, 0, Some(&thresholds))
            .await?;
        self.announce_payer(&entitlement.payer).await;
        // A balance already under the minimum reloads now; a collection failure
        // re-suspends reloads and is reported in the snapshot.
        if let Err(e) = self.settle(user).await {
            tracing::warn!(error = ?e, "settlement after enabling automatic reload failed");
        }
        self.snapshot(user).await
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn purchase_credits(
        &self,
        user: &MacroUserIdStr<'_>,
        amount_cents: i64,
    ) -> Result<CreditPurchase> {
        let purchase = self.buy_credits(user, amount_cents).await;
        if purchase.is_ok() {
            // Whatever it ended in, an attempt moves the payer's position (its
            // credits, or what counts against the monthly limit). A seat's
            // change reaches everyone billed to the buyer's payer.
            self.changes
                .publish(UsageChange::Seat(user.clone().into_owned()))
                .await;
        }
        purchase
    }

    #[tracing::instrument(skip(self, user, success_url, cancel_url), err)]
    async fn create_credit_checkout(
        &self,
        user: &MacroUserIdStr<'_>,
        amount_cents: i64,
        success_url: String,
        cancel_url: String,
    ) -> Result<String> {
        let entitlement = self.entitlements.entitlement(user).await?;
        Self::require_payer(&entitlement, user)?;
        if !CREDIT_PACKS_CENTS.contains(&amount_cents) {
            return Err(BillingError::InvalidCreditAmount);
        }
        let customer_id = self
            .entitlements
            .stripe_customer_id(&entitlement.payer)
            .await?
            .ok_or(BillingError::NoStripeCustomer)?;
        self.payments
            .create_credit_checkout(CreditCheckoutRequest {
                customer_id,
                payer: entitlement.payer.clone(),
                amount_cents,
                success_url,
                cancel_url,
            })
            .await
    }

    #[tracing::instrument(skip(self, payer), err)]
    async fn apply_credit_purchase(
        &self,
        payer: &MacroUserIdStr<'_>,
        amount_cents: i64,
        stripe_reference: &str,
    ) -> Result<()> {
        if amount_cents <= 0 {
            return Err(BillingError::InvalidCreditAmount);
        }
        let inserted = self
            .repo
            .record_credit_purchase(payer, amount_cents, stripe_reference)
            .await?;
        if !inserted {
            tracing::info!("credit purchase already booked; ignoring retry");
            return Ok(());
        }
        self.announce_payer(payer).await;
        // Newly bought credits cover any usage that was waiting on them.
        if let Err(e) = self.settle(payer).await {
            tracing::warn!(error = ?e, "settlement after credit purchase failed");
        }
        Ok(())
    }

    #[tracing::instrument(skip(self, payer), err)]
    async fn sync_period(
        &self,
        payer: &MacroUserIdStr<'_>,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        verified: Option<SubscriptionPeriod>,
    ) -> Result<()> {
        if start >= end {
            tracing::warn!("ignoring inverted subscription period");
            return Ok(());
        }
        if let Some(facts) = verified {
            if facts.period != (BillingPeriod { start, end }) {
                tracing::warn!("ignoring mismatched verified subscription period");
                return Ok(());
            }
            if let Some(sync) = &self.period_sync {
                sync.sync(payer.clone().into_owned(), facts).await?;
                self.announce_payer(payer).await;
            }
            // Item-level policy periods do not change the legacy payer anchor.
            return Ok(());
        }
        self.repo.set_period(payer, start, end).await?;
        self.announce_payer(payer).await;
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn mark_overage_invoice(&self, stripe_invoice_id: &str, paid: bool) -> Result<()> {
        let status = if paid {
            OverageChargeStatus::Paid
        } else {
            OverageChargeStatus::Failed
        };
        let Some(payer) = self
            .repo
            .resolve_overage_invoice(stripe_invoice_id, status)
            .await?
        else {
            // Not ours, already paid, or already in this state.
            return Ok(());
        };
        // Webhooks arrive in any order. A late `paid` for an older invoice must
        // not lift the suspension a newer failure caused, and a late failure
        // must not re-suspend a payer whose newer charge went through: the
        // newest charge's outcome decides.
        match self.repo.latest_charge_status(&payer).await? {
            Some(OverageChargeStatus::Paid) => self.repo.clear_overage_suspension(&payer).await?,
            Some(OverageChargeStatus::Failed) => self.repo.suspend_overage(&payer).await?,
            Some(OverageChargeStatus::Pending) | None => {}
        }
        self.announce_payer(&payer).await;
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn mark_credit_reload_invoice(
        &self,
        stripe_invoice_id: &str,
        reload_id: Option<Uuid>,
        paid: bool,
    ) -> Result<()> {
        let status = if paid {
            CreditReloadStatus::Paid
        } else {
            CreditReloadStatus::Failed
        };
        let Some(resolved) = self
            .repo
            .resolve_credit_reload_invoice(stripe_invoice_id, reload_id, status)
            .await?
        else {
            // Not ours, already paid, or already in this state.
            return Ok(());
        };
        if !paid {
            if resolved.kind == CreditReloadKind::Automatic {
                self.repo.suspend_auto_reload(&resolved.payer).await?;
            }
            self.announce_payer(&resolved.payer).await;
            return Ok(());
        }
        self.announce_payer(&resolved.payer).await;
        // Resolving a paid reload atomically books its credits with the status.
        // The reloaded credits cover any usage that was waiting on them.
        if let Err(e) = self.settle(&resolved.payer).await {
            tracing::warn!(error = ?e, "settlement after credit reload failed");
        }
        Ok(())
    }
}
