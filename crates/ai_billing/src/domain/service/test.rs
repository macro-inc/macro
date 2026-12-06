use super::*;
use crate::domain::ledger::{ReloadState, plan_reload, plan_settlement};
use crate::domain::models::{
    AllowanceStore, AutoReloadThresholds, CreditPurchaseStatus, CreditReloadKind,
    CreditReloadStatus, DenyReason, OVERAGE_LIMIT_MIN_CENTS, OpenPeriodStart, PayerScope,
    PeriodAllowance, PeriodLedger, PlanTier, SeatGeneration,
};
use crate::domain::ports::{
    CreditReloadRequest, OverageChargeRequest, PendingCharge, PendingReload, PurchaseReservation,
    ResolvedReload, SettlementOutcome,
};
use chrono::TimeZone;
use macro_user_id::cowlike::CowLike;
use macro_uuid::Uuid;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use teams::domain::open_seat_release::OpenSeatRelease;

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).unwrap()
}

#[derive(Clone, Default)]
struct FakeEntitlements {
    by_user: Arc<Mutex<HashMap<String, Entitlement>>>,
    customers: Arc<Mutex<HashMap<String, String>>>,
    payers: Arc<Mutex<HashMap<Uuid, MacroUserIdStr<'static>>>>,
    fail_entitlement: Arc<Mutex<bool>>,
}

impl FakeEntitlements {
    fn with(self, ent: Entitlement) -> Self {
        self.set(ent);
        self
    }
    fn set(&self, ent: Entitlement) {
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
    fn with_customer(self, u: &MacroUserIdStr<'_>, customer: &str) -> Self {
        self.customers
            .lock()
            .unwrap()
            .insert(u.to_string(), customer.to_string());
        self
    }
    fn payer_for_team(self, team_id: Uuid, payer: MacroUserIdStr<'static>) -> Self {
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

#[derive(Clone, Default)]
struct FakeUsage {
    cents: Arc<Mutex<i64>>,
    /// Usage at a specific instant, attributed to one user.
    entries: Arc<Mutex<Vec<UsageEntry>>>,
}

struct UsageEntry {
    user: String,
    at: DateTime<Utc>,
    cents: i64,
}

impl FakeUsage {
    fn add(&self, user: &MacroUserIdStr<'_>, at: DateTime<Utc>, cents: i64) {
        self.entries.lock().unwrap().push(UsageEntry {
            user: user.to_string(),
            at,
            cents,
        });
    }
}

impl UsageReader for FakeUsage {
    /// `cents` is treated as current usage for the first requested user.
    /// `entries` are summed when their timestamp falls in the requested period.
    async fn usage_cost_cents_by_user(
        &self,
        users: &[MacroUserIdStr<'static>],
        period: BillingPeriod,
    ) -> Result<Vec<SeatUsage>> {
        let now = Utc::now();
        let mut totals: HashMap<String, i64> =
            users.iter().map(|user| (user.to_string(), 0)).collect();
        if period.start <= now
            && now < period.end
            && let Some(user) = users.first()
        {
            *totals.entry(user.to_string()).or_default() += *self.cents.lock().unwrap();
        }
        for entry in self.entries.lock().unwrap().iter() {
            if totals.contains_key(&entry.user) && period.start <= entry.at && entry.at < period.end
            {
                *totals.entry(entry.user.clone()).or_default() += entry.cents;
            }
        }
        totals
            .into_iter()
            .map(|(user, used_cents)| {
                Ok(SeatUsage {
                    user: MacroUserIdStr::try_from(user)
                        .map_err(|error| BillingError::Storage(error.into()))?,
                    used_cents,
                    chargeable_cost_cents: None,
                })
            })
            .collect()
    }
}

/// One `ai_overage_charge` row.
#[derive(Debug, Clone)]
struct FakeCharge {
    id: Uuid,
    period_start: DateTime<Utc>,
    amount_cents: i64,
    status: OverageChargeStatus,
    invoice: Option<String>,
}

/// One `ai_credit_reload` row.
#[derive(Debug, Clone)]
struct FakeReload {
    id: Uuid,
    amount_cents: i64,
    status: CreditReloadStatus,
    invoice: Option<String>,
    created_at: DateTime<Utc>,
    kind: CreditReloadKind,
    purchased_by: Option<String>,
}

#[derive(Default)]
struct RepoState {
    settings: BillingSettings,
    balance: i64,
    free_bonus_cents: i64,
    /// Credits consumed per period; charges are summed from `charges`.
    consumed: HashMap<DateTime<Utc>, i64>,
    purchases: Vec<String>,
    charges: Vec<FakeCharge>,
    suspended: bool,
    reloads: Vec<FakeReload>,
    reload_budget_payers: Vec<String>,
    auto_reload_suspended: bool,
    allowances: HashMap<DateTime<Utc>, PeriodAllowance>,
    usage_resets: Vec<(String, DateTime<Utc>, DateTime<Utc>)>,
    releases: Vec<(String, DateTime<Utc>, String)>,
    activated_seats: Vec<String>,
    period_writes: Vec<(String, DateTime<Utc>, DateTime<Utc>)>,
}

impl RepoState {
    fn reload_committed_cents(&self, month: BillingPeriod) -> i64 {
        self.reloads
            .iter()
            .filter(|reload| {
                (reload.status != CreditReloadStatus::Failed || reload.invoice.is_some())
                    && month.start <= reload.created_at
                    && reload.created_at < month.end
            })
            .map(|reload| reload.amount_cents)
            .sum()
    }

    fn ledger(&self, period_start: DateTime<Utc>) -> PeriodLedger {
        PeriodLedger {
            credits_consumed_cents: self.consumed.get(&period_start).copied().unwrap_or(0),
            // An invoiced charge can still collect even after a failure.
            overage_charged_cents: self
                .charges
                .iter()
                .filter(|c| {
                    c.period_start == period_start
                        && (c.status != OverageChargeStatus::Failed || c.invoice.is_some())
                })
                .map(|c| c.amount_cents)
                .sum(),
        }
    }
}

#[derive(Clone, Default)]
struct FakeRepo {
    state: Arc<Mutex<RepoState>>,
}

impl FakeRepo {
    fn charges(&self) -> Vec<FakeCharge> {
        self.state.lock().unwrap().charges.clone()
    }
    fn reloads(&self) -> Vec<FakeReload> {
        self.state.lock().unwrap().reloads.clone()
    }
    fn set_balance(&self, cents: i64) {
        self.state.lock().unwrap().balance = cents;
    }
    /// Overage without automatic reloads, as after a failed reload charge.
    /// Overage tests that start with no credits use this so the default
    /// thresholds do not top the balance up before the chunk is reserved.
    fn pause_reloads(&self) {
        self.state.lock().unwrap().auto_reload_suspended = true;
    }
    fn freeze(&self, period_start: DateTime<Utc>, allowance: PeriodAllowance) {
        self.state
            .lock()
            .unwrap()
            .allowances
            .insert(period_start, allowance);
    }
    fn allowance(&self, period_start: DateTime<Utc>) -> Option<PeriodAllowance> {
        self.state
            .lock()
            .unwrap()
            .allowances
            .get(&period_start)
            .cloned()
    }
    fn releases(&self) -> Vec<(String, DateTime<Utc>, String)> {
        self.state.lock().unwrap().releases.clone()
    }
    fn period_writes(&self) -> Vec<(String, DateTime<Utc>, DateTime<Utc>)> {
        self.state.lock().unwrap().period_writes.clone()
    }
}

impl BillingRepo for FakeRepo {
    async fn credit_reload_committed_cents(
        &self,
        payer: &MacroUserIdStr<'_>,
        month: BillingPeriod,
    ) -> Result<i64> {
        let mut state = self.state.lock().unwrap();
        state.reload_budget_payers.push(payer.as_ref().to_string());
        Ok(state.reload_committed_cents(month))
    }

    async fn legacy_seats(
        &self,
        _payer: &MacroUserIdStr<'_>,
        _period: BillingPeriod,
        mut seats: Vec<SeatAllowance>,
    ) -> Result<Vec<SeatAllowance>> {
        let state = self.state.lock().unwrap();
        seats.retain(|seat| {
            !state
                .activated_seats
                .iter()
                .any(|user| user == seat.user.as_ref())
        });
        Ok(seats)
    }

    async fn record_plan_change(
        &self,
        user: &MacroUserIdStr<'_>,
        record: crate::domain::plan_change::RecordedPlanChange,
    ) -> Result<()> {
        self.state.lock().unwrap().usage_resets.push((
            user.to_string(),
            record.change.period.start,
            record.change.at,
        ));
        Ok(())
    }

    async fn settings(&self, _payer: &MacroUserIdStr<'_>) -> Result<BillingSettings> {
        let s = self.state.lock().unwrap();
        let mut settings = s.settings.clone();
        settings.overage_suspended_at = s.suspended.then(Utc::now);
        settings.auto_reload_suspended_at = s.auto_reload_suspended.then(Utc::now);
        Ok(settings)
    }
    async fn update_overage(
        &self,
        _payer: &MacroUserIdStr<'_>,
        enabled: bool,
        limit_cents: i64,
    ) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.settings.overage_enabled = enabled;
        s.settings.overage_limit_cents = limit_cents;
        s.suspended = false;
        Ok(())
    }
    async fn set_period(
        &self,
        payer: &MacroUserIdStr<'_>,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        // Same guard as `PgBillingRepo::set_period`, which returns `Ok` when it refuses a write.
        let applies = match state.settings.period_anchor {
            None => true,
            Some((stored_start, stored_end)) => {
                (start > stored_start && start >= stored_end)
                    || (start == stored_start && end > start)
            }
        };
        if applies {
            state.settings.period_anchor = Some((start, end));
        }
        state
            .period_writes
            .push((payer.as_ref().to_string(), start, end));
        Ok(())
    }
    async fn suspend_overage(&self, _payer: &MacroUserIdStr<'_>) -> Result<()> {
        self.state.lock().unwrap().suspended = true;
        Ok(())
    }
    async fn clear_overage_suspension(&self, _payer: &MacroUserIdStr<'_>) -> Result<()> {
        self.state.lock().unwrap().suspended = false;
        Ok(())
    }
    async fn free_allowance_bonus_cents(&self, _user: &MacroUserIdStr<'_>) -> Result<i64> {
        Ok(self.state.lock().unwrap().free_bonus_cents)
    }
    async fn credit_balance_cents(&self, _payer: &MacroUserIdStr<'_>) -> Result<i64> {
        Ok(self.state.lock().unwrap().balance)
    }
    async fn period_ledger(
        &self,
        _payer: &MacroUserIdStr<'_>,
        period_start: DateTime<Utc>,
    ) -> Result<PeriodLedger> {
        Ok(self.state.lock().unwrap().ledger(period_start))
    }
    async fn period_allowance(
        &self,
        _payer: &MacroUserIdStr<'_>,
        period_start: DateTime<Utc>,
    ) -> Result<Option<PeriodAllowance>> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .allowances
            .get(&period_start)
            .cloned())
    }
    async fn frozen_period_starts(
        &self,
        _payer: &MacroUserIdStr<'_>,
        since: DateTime<Utc>,
        before: DateTime<Utc>,
    ) -> Result<Vec<DateTime<Utc>>> {
        let mut starts: Vec<DateTime<Utc>> = self
            .state
            .lock()
            .unwrap()
            .allowances
            .keys()
            .copied()
            .filter(|start| since <= *start && *start < before)
            .collect();
        starts.sort_unstable();
        Ok(starts)
    }
    async fn store_open_allowance(
        &self,
        _payer: &MacroUserIdStr<'_>,
        period: OpenPeriodStart,
        seats: &[SeatAllowance],
        observed: SeatGeneration,
    ) -> Result<AllowanceStore> {
        let mut state = self.state.lock().unwrap();
        if state.settings.seat_generation != observed {
            return Ok(AllowanceStore::Conflict);
        }
        state.allowances.insert(
            period.start(),
            PeriodAllowance {
                seats: seats.to_vec(),
            },
        );
        Ok(AllowanceStore::Stored)
    }
    async fn release_open_seat(
        &self,
        payer: &MacroUserIdStr<'_>,
        period: OpenPeriodStart,
        member: &MacroUserIdStr<'_>,
    ) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        let next = state.settings.seat_generation.raw().saturating_add(1);
        state.settings.seat_generation = SeatGeneration::from_raw(next);
        if let Some(allowance) = state.allowances.get_mut(&period.start()) {
            allowance
                .seats
                .retain(|seat| seat.user.as_ref() != member.as_ref());
        }
        state.releases.push((
            payer.as_ref().to_string(),
            period.start(),
            member.as_ref().to_string(),
        ));
        Ok(())
    }
    async fn record_credit_purchase(
        &self,
        _payer: &MacroUserIdStr<'_>,
        amount_cents: i64,
        stripe_reference: &str,
    ) -> Result<bool> {
        let mut s = self.state.lock().unwrap();
        if s.purchases.iter().any(|r| r == stripe_reference) {
            return Ok(false);
        }
        s.purchases.push(stripe_reference.to_string());
        s.balance += amount_cents;
        Ok(true)
    }
    /// Mirrors the Postgres adapter: credits first, then hand back a charge
    /// still owed. A failed invoiced charge remains coverage and is always
    /// retried once overage is active; an uninvoiced one must still fit the
    /// new charge plan.
    async fn apply_settlement(
        &self,
        _payer: &MacroUserIdStr<'_>,
        period_start: DateTime<Utc>,
        chargeable_customer_cents: i64,
        policy: SettlementPolicy,
    ) -> Result<SettlementOutcome> {
        let mut s = self.state.lock().unwrap();
        let ledger = s.ledger(period_start);
        let overage_active = policy.overage_active
            && s.settings.overage_enabled
            && !s.suspended
            && s.settings.overage_limit_cents > 0;
        let plan = plan_settlement(
            crate::domain::ledger::SettlementState {
                chargeable_customer_cents,
                credits_consumed_cents: ledger.credits_consumed_cents,
                overage_charged_cents: ledger.overage_charged_cents,
                credit_balance_cents: s.balance,
            },
            SettlementPolicy {
                overage_active,
                overage_limit_cents: s.settings.overage_limit_cents,
                ..policy
            },
        );
        *s.consumed.entry(period_start).or_default() += plan.consume_credits_cents;
        s.balance -= plan.consume_credits_cents;

        let owed = s.charges.iter().position(|c| {
            policy.overage_active
                && c.period_start == period_start
                && ((c.status == OverageChargeStatus::Pending && c.invoice.is_none())
                    || (c.status == OverageChargeStatus::Failed
                        && overage_active
                        && (c.invoice.is_some() || c.amount_cents <= plan.charge_overage_cents)))
        });
        let pending_charge = if let Some(i) = owed {
            s.charges[i].status = OverageChargeStatus::Pending;
            let c = &s.charges[i];
            Some(PendingCharge {
                id: c.id,
                amount_cents: c.amount_cents,
                stripe_invoice_id: c.invoice.clone(),
            })
        } else if plan.charge_overage_cents > 0 {
            let id = macro_uuid::generate_uuid_v7();
            s.charges.push(FakeCharge {
                id,
                period_start,
                amount_cents: plan.charge_overage_cents,
                status: OverageChargeStatus::Pending,
                invoice: None,
            });
            Some(PendingCharge {
                id,
                amount_cents: plan.charge_overage_cents,
                stripe_invoice_id: None,
            })
        } else {
            None
        };
        Ok(SettlementOutcome {
            consumed_credits_cents: plan.consume_credits_cents,
            pending_charge,
        })
    }
    async fn finish_overage_charge(
        &self,
        charge_id: Uuid,
        stripe_invoice_id: Option<&str>,
        status: OverageChargeStatus,
    ) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        for c in s.charges.iter_mut().filter(|c| c.id == charge_id) {
            c.status = status;
            if let Some(inv) = stripe_invoice_id {
                c.invoice = Some(inv.to_string());
            }
        }
        Ok(())
    }
    async fn resolve_overage_invoice(
        &self,
        stripe_invoice_id: &str,
        status: OverageChargeStatus,
    ) -> Result<Option<MacroUserIdStr<'static>>> {
        let mut s = self.state.lock().unwrap();
        let found = s.charges.iter_mut().find(|c| {
            c.invoice.as_deref() == Some(stripe_invoice_id)
                && c.status != OverageChargeStatus::Paid
                && c.status != status
        });
        Ok(found.map(|c| {
            c.status = status;
            user("payer@x.com")
        }))
    }
    async fn latest_charge_status(
        &self,
        _payer: &MacroUserIdStr<'_>,
    ) -> Result<Option<OverageChargeStatus>> {
        Ok(self.state.lock().unwrap().charges.last().map(|c| c.status))
    }
    async fn update_auto_reload(
        &self,
        _payer: &MacroUserIdStr<'_>,
        enabled: bool,
        overage_limit_cents: i64,
        thresholds: Option<&AutoReloadThresholds>,
    ) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        s.settings.overage_enabled = enabled;
        s.settings.overage_limit_cents = overage_limit_cents;
        if let Some(thresholds) = thresholds {
            s.settings.auto_reload = *thresholds;
        }
        s.suspended = false;
        s.auto_reload_suspended = false;
        Ok(())
    }
    /// Mirrors the Postgres adapter: a stale uninvoiced reload is handed
    /// back, any other pending reload blocks, otherwise plan a new one.
    async fn reserve_credit_reload(
        &self,
        _payer: &MacroUserIdStr<'_>,
        period_start: DateTime<Utc>,
        chargeable_customer_cents: i64,
        now: DateTime<Utc>,
    ) -> Result<Option<PendingReload>> {
        let mut s = self.state.lock().unwrap();
        let active = s.settings.overage_enabled && !s.auto_reload_suspended;
        if !active {
            return Ok(None);
        }

        let stale_before = now - chrono::Duration::minutes(10);
        let pending: Vec<&FakeReload> = s
            .reloads
            .iter()
            .filter(|r| r.status == CreditReloadStatus::Pending)
            .filter(|r| r.kind == CreditReloadKind::Automatic)
            .collect();
        if let Some(orphan) = pending
            .iter()
            .find(|r| r.invoice.is_none() && r.created_at < stale_before)
        {
            return Ok(Some(PendingReload {
                id: orphan.id,
                amount_cents: orphan.amount_cents,
                stripe_invoice_id: orphan.invoice.clone(),
            }));
        }
        if !pending.is_empty() {
            return Ok(None);
        }

        let ledger = s.ledger(period_start);
        let covered = ledger.credits_consumed_cents + ledger.overage_charged_cents;
        let month = BillingPeriod::calendar_month(now);
        let spent_this_month_cents = s.reload_committed_cents(month);
        let amount_cents = plan_reload(
            ReloadState {
                credit_balance_cents: s.balance,
                uncovered_cents: (chargeable_customer_cents - covered).max(0),
                spent_this_month_cents,
            },
            &s.settings.auto_reload,
        );
        let Some(amount_cents) = amount_cents else {
            return Ok(None);
        };
        let id = macro_uuid::generate_uuid_v7();
        s.reloads.push(FakeReload {
            id,
            amount_cents,
            status: CreditReloadStatus::Pending,
            invoice: None,
            created_at: now,
            kind: CreditReloadKind::Automatic,
            purchased_by: None,
        });
        Ok(Some(PendingReload {
            id,
            amount_cents,
            stripe_invoice_id: None,
        }))
    }
    async fn reserve_credit_purchase(
        &self,
        _payer: &MacroUserIdStr<'_>,
        purchased_by: &MacroUserIdStr<'_>,
        amount_cents: i64,
        monthly_limit_cents: Option<i64>,
        now: DateTime<Utc>,
    ) -> Result<PurchaseReservation> {
        let mut s = self.state.lock().unwrap();
        let stale_before = now - chrono::Duration::minutes(10);
        for r in s.reloads.iter_mut().filter(|r| {
            r.kind == CreditReloadKind::Purchase
                && r.status == CreditReloadStatus::Pending
                && r.invoice.is_none()
                && r.created_at < stale_before
        }) {
            r.status = CreditReloadStatus::Failed;
        }
        if let Some(r) = s.reloads.iter_mut().find(|r| {
            r.kind == CreditReloadKind::Purchase
                && r.status == CreditReloadStatus::Failed
                && r.invoice.is_some()
        }) {
            r.status = CreditReloadStatus::Pending;
            return Ok(PurchaseReservation::Retry(PendingReload {
                id: r.id,
                amount_cents: r.amount_cents,
                stripe_invoice_id: r.invoice.clone(),
            }));
        }
        if s.reloads.iter().any(|r| {
            r.kind == CreditReloadKind::Purchase && r.status == CreditReloadStatus::Pending
        }) {
            return Ok(PurchaseReservation::InProgress);
        }
        if let Some(limit) = monthly_limit_cents {
            let committed = s.reload_committed_cents(BillingPeriod::calendar_month(now));
            let remaining_cents = (limit - committed).max(0);
            if amount_cents > remaining_cents {
                return Ok(PurchaseReservation::OverLimit { remaining_cents });
            }
        }
        let id = macro_uuid::generate_uuid_v7();
        s.reloads.push(FakeReload {
            id,
            amount_cents,
            status: CreditReloadStatus::Pending,
            invoice: None,
            created_at: now,
            kind: CreditReloadKind::Purchase,
            purchased_by: Some(purchased_by.as_ref().to_string()),
        });
        Ok(PurchaseReservation::New(PendingReload {
            id,
            amount_cents,
            stripe_invoice_id: None,
        }))
    }
    async fn declined_credit_purchases(
        &self,
        _payer: &MacroUserIdStr<'_>,
    ) -> Result<Vec<PendingReload>> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .reloads
            .iter()
            .filter(|r| {
                r.kind == CreditReloadKind::Purchase
                    && r.status == CreditReloadStatus::Failed
                    && r.invoice.is_some()
            })
            .map(|r| PendingReload {
                id: r.id,
                amount_cents: r.amount_cents,
                stripe_invoice_id: r.invoice.clone(),
            })
            .collect())
    }
    async fn void_credit_purchase(&self, reload_id: Uuid) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        for r in s.reloads.iter_mut().filter(|r| r.id == reload_id) {
            r.status = CreditReloadStatus::Failed;
            r.invoice = None;
        }
        Ok(())
    }
    async fn finish_credit_reload(
        &self,
        reload_id: Uuid,
        stripe_invoice_id: Option<&str>,
        status: CreditReloadStatus,
    ) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        for r in s.reloads.iter_mut().filter(|r| r.id == reload_id) {
            r.status = status;
            if let Some(inv) = stripe_invoice_id {
                r.invoice = Some(inv.to_string());
            }
        }
        Ok(())
    }
    async fn record_credit_reload(
        &self,
        payer: &MacroUserIdStr<'_>,
        amount_cents: i64,
        stripe_invoice_id: &str,
        _kind: CreditReloadKind,
    ) -> Result<bool> {
        self.record_credit_purchase(payer, amount_cents, stripe_invoice_id)
            .await
    }
    async fn resolve_credit_reload_invoice(
        &self,
        stripe_invoice_id: &str,
        reload_id: Option<Uuid>,
        status: CreditReloadStatus,
    ) -> Result<Option<ResolvedReload>> {
        let mut s = self.state.lock().unwrap();
        let adopt = status == CreditReloadStatus::Paid;
        let found = s.reloads.iter_mut().find(|r| {
            (r.invoice.as_deref() == Some(stripe_invoice_id)
                || (adopt && Some(r.id) == reload_id && r.invoice.is_none()))
                && r.status != CreditReloadStatus::Paid
                && r.status != status
        });
        let resolved = found.map(|r| {
            r.status = status;
            r.invoice = Some(stripe_invoice_id.to_string());
            ResolvedReload {
                payer: user("payer@x.com"),
                amount_cents: r.amount_cents,
                kind: r.kind,
            }
        });
        if let Some(resolved) = &resolved
            && status == CreditReloadStatus::Paid
            && !s.purchases.iter().any(|r| r == stripe_invoice_id)
        {
            s.purchases.push(stripe_invoice_id.to_string());
            s.balance += resolved.amount_cents;
        }
        Ok(resolved)
    }
    async fn suspend_auto_reload(&self, _payer: &MacroUserIdStr<'_>) -> Result<()> {
        self.state.lock().unwrap().auto_reload_suspended = true;
        Ok(())
    }
}

/// How the fake provider answers the next payment attempts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PayOutcome {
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
enum PeriodReply {
    #[default]
    Missing,
    Found(BillingPeriod),
    Failed,
}

#[derive(Clone, Default)]
struct FakePayments {
    fail_open: Arc<Mutex<bool>>,
    pay_outcome: Arc<Mutex<PayOutcome>>,
    checkouts: Arc<Mutex<Vec<CreditCheckoutRequest>>>,
    opened: Arc<Mutex<Vec<OverageChargeRequest>>>,
    opened_reloads: Arc<Mutex<Vec<CreditReloadRequest>>>,
    payments: Arc<Mutex<Vec<(Uuid, String)>>>,
    period_reply: Arc<Mutex<PeriodReply>>,
    period_requests: Arc<Mutex<Vec<(String, SubscriptionScope)>>>,
    no_card: Arc<Mutex<bool>>,
    voided: Arc<Mutex<Vec<String>>>,
    /// Outcomes for the next payment attempts, before `pay_outcome` applies.
    pay_queue: Arc<Mutex<std::collections::VecDeque<PayOutcome>>>,
    void_outcome: Arc<Mutex<VoidOutcome>>,
}

/// How the fake provider answers a request to void an invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum VoidOutcome {
    #[default]
    Voided,
    /// Stripe collected the invoice before it could be voided.
    AlreadyPaid,
    /// The provider could not be reached.
    Error,
}

impl FakePayments {
    fn queue_pay(&self, outcomes: &[PayOutcome]) {
        self.pay_queue.lock().unwrap().extend(outcomes);
    }
    fn set_void(&self, outcome: VoidOutcome) {
        *self.void_outcome.lock().unwrap() = outcome;
    }
    fn restore_card(&self) {
        *self.no_card.lock().unwrap() = false;
    }
    fn voided(&self) -> Vec<String> {
        self.voided.lock().unwrap().clone()
    }
    fn remove_card(&self) {
        *self.no_card.lock().unwrap() = true;
    }
    fn set_pay(&self, outcome: PayOutcome) {
        *self.pay_outcome.lock().unwrap() = outcome;
    }
    fn set_period(&self, reply: PeriodReply) {
        *self.period_reply.lock().unwrap() = reply;
    }
    fn period_requests(&self) -> Vec<(String, SubscriptionScope)> {
        self.period_requests.lock().unwrap().clone()
    }
    fn opened(&self) -> Vec<OverageChargeRequest> {
        self.opened.lock().unwrap().clone()
    }
    fn opened_reloads(&self) -> Vec<CreditReloadRequest> {
        self.opened_reloads.lock().unwrap().clone()
    }
    fn payments(&self) -> Vec<(Uuid, String)> {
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

#[derive(Default)]
struct FakePeriodSync(Mutex<Vec<SubscriptionPeriod>>);

impl PeriodSync for FakePeriodSync {
    fn sync<'a>(
        &'a self,
        _payer: MacroUserIdStr<'static>,
        observation: SubscriptionPeriod,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            self.0.lock().unwrap().push(observation);
            Ok(())
        })
    }
}

#[tokio::test]
async fn period_sync_is_gated_and_never_calls_payments_or_changes_item_anchors() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    let start = Utc::now();
    let end = start + chrono::Duration::days(31);
    let facts = SubscriptionPeriod {
        event_id: "evt_period".parse().unwrap(),
        event_at: start,
        subscription_id: "sub_verified".parse().unwrap(),
        subscription_created_at: start,
        customer_id: "cus_123".parse().unwrap(),
        team_id: None,
        quantity: 1,
        item_count: 1,
        item_id: "si_verified".parse().unwrap(),
        price_id: "price_verified".parse().unwrap(),
        product_id: "prod_verified".parse().unwrap(),
        unit_amount: Some(4000),
        currency: "usd".into(),
        monthly: true,
        activity: super::super::period::SubscriptionActivity::Active,
        period: BillingPeriod { start, end },
        evidence: super::super::period::PeriodEvidence::Initial,
    };
    svc.sync_period(&payer, start, end, Some(facts.clone()))
        .await
        .unwrap();
    assert!(repo.settings(&payer).await.unwrap().period_anchor.is_none());
    let sync = Arc::new(FakePeriodSync::default());
    let svc = svc.with_period_sync(sync.clone());
    svc.sync_period(&payer, start, end, None).await.unwrap();
    assert!(sync.0.lock().unwrap().is_empty());
    svc.sync_period(&payer, start, end, Some(facts.clone()))
        .await
        .unwrap();
    assert_eq!(*sync.0.lock().unwrap(), vec![facts.clone()]);
    svc.sync_period(&payer, start, end + chrono::Duration::days(1), Some(facts))
        .await
        .unwrap();
    assert_eq!(sync.0.lock().unwrap().len(), 1);
    assert!(payments.opened().is_empty());
    assert!(payments.payments().is_empty());
    assert!(payments.checkouts.lock().unwrap().is_empty());
}

type Service = BillingServiceImpl<FakeEntitlements, FakeUsage, FakeRepo, FakePayments>;

fn thresholds(minimum: i64, target: i64, monthly_limit: Option<i64>) -> AutoReloadThresholds {
    AutoReloadThresholds {
        minimum_cents: minimum,
        target_cents: target,
        monthly_limit_cents: monthly_limit,
    }
}

fn premium_service(used_cents: i64) -> (Service, FakeRepo, FakePayments, FakeUsage) {
    premium_service_with(AiUsageBilling::Enabled, used_cents)
}

fn premium_service_with(
    billing: AiUsageBilling,
    used_cents: i64,
) -> (Service, FakeRepo, FakePayments, FakeUsage) {
    let payer = user("payer@x.com");
    let ents = FakeEntitlements::default()
        .with(Entitlement::personal(payer.clone(), PlanTier::Premium))
        .with_customer(&payer, "cus_123");
    let usage = FakeUsage {
        cents: Arc::new(Mutex::new(used_cents)),
        entries: Default::default(),
    };
    let repo = FakeRepo::default();
    let payments = FakePayments::default();
    (
        BillingServiceImpl::new(
            ents,
            usage.clone(),
            repo.clone(),
            payments.clone(),
            AiPricing::testing(),
        )
        .with_enforcement(AiUsageEnforcement::Enabled)
        .with_billing(billing),
        repo,
        payments,
        usage,
    )
}

#[tokio::test]
async fn recorded_new_policy_never_enters_legacy_analytics_settlement() {
    let (svc, repo, payments, _) = premium_service(100_000);
    let payer = user("payer@x.com");
    {
        let mut state = repo.state.lock().unwrap();
        state.activated_seats.push(payer.as_ref().to_owned());
        state.balance = 10_000;
        state.settings.overage_enabled = true;
        state.settings.overage_limit_cents = 10_000;
    }
    svc.settle(&payer).await.unwrap();
    assert!(repo.state.lock().unwrap().consumed.is_empty());
    assert!(repo.charges().is_empty());
    assert!(payments.opened().is_empty());
    assert_eq!(repo.state.lock().unwrap().balance, 10_000);
}

#[tokio::test]
async fn unlimited_payers_are_never_charged_overage_or_gated() {
    let payer = user("unlimited@x.com");
    let entitlements = FakeEntitlements::default()
        .with(Entitlement {
            unlimited: true,
            ..Entitlement::personal(payer.clone(), PlanTier::Premium)
        })
        .with_customer(&payer, "cus_unlimited");
    let usage = FakeUsage {
        cents: Arc::new(Mutex::new(50_000)),
        entries: Default::default(),
    };
    let repo = FakeRepo::default();
    let payments = FakePayments::default();
    {
        let mut state = repo.state.lock().unwrap();
        state.balance = 10_000;
        state.settings.overage_enabled = true;
        state.settings.overage_limit_cents = 10_000;
    }
    let svc = BillingServiceImpl::new(
        entitlements,
        usage,
        repo.clone(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_enforcement(AiUsageEnforcement::Enabled)
    .with_billing(AiUsageBilling::Enabled);

    assert_eq!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Allow
    );
    svc.settle(&payer).await.unwrap();
    assert!(repo.state.lock().unwrap().consumed.is_empty());
    assert!(repo.charges().is_empty());
    assert!(payments.opened().is_empty());
    assert_eq!(repo.state.lock().unwrap().balance, 10_000);
}

#[tokio::test]
async fn policy_activation_during_analytics_read_cannot_double_bill() {
    struct ActivatingUsage(FakeRepo);
    impl UsageReader for ActivatingUsage {
        async fn usage_cost_cents_by_user(
            &self,
            users: &[MacroUserIdStr<'static>],
            _period: BillingPeriod,
        ) -> Result<Vec<SeatUsage>> {
            self.0.state.lock().unwrap().activated_seats =
                users.iter().map(ToString::to_string).collect();
            Ok(users
                .iter()
                .map(|user| SeatUsage {
                    user: user.clone(),
                    used_cents: 100_000,
                    chargeable_cost_cents: None,
                })
                .collect())
        }
    }
    let (svc, repo, payments, _) = premium_service(0);
    repo.state.lock().unwrap().balance = 10_000;
    let svc = BillingServiceImpl::new(
        svc.entitlements,
        ActivatingUsage(repo.clone()),
        repo.clone(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);
    svc.settle(&user("payer@x.com")).await.unwrap();
    assert!(repo.state.lock().unwrap().consumed.is_empty());
    assert!(repo.charges().is_empty());
    assert!(payments.opened().is_empty());
}

#[tokio::test]
async fn allows_within_allowance_and_denies_past_it() {
    let (svc, _, _, usage) = premium_service(1_500);
    let payer = user("payer@x.com");
    assert_eq!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Allow
    );
    *usage.cents.lock().unwrap() = 2_000;
    assert_eq!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Deny(DenyReason::AllowanceExhausted)
    );
    assert_eq!(
        svc.snapshot(&payer).await.unwrap().blocked_reason,
        Some(DenyReason::AllowanceExhausted)
    );
}

#[tokio::test]
async fn disabled_allows_exhausted_allowances_caps_and_failed_payments_regardless_of_settlement() {
    for billing in [AiUsageBilling::Disabled, AiUsageBilling::Enabled] {
        let (svc, repo, _, _) = premium_service_with(billing, 1_000_000);
        let svc = svc.with_enforcement(AiUsageEnforcement::Disabled);
        let payer = user("payer@x.com");
        assert_eq!(
            svc.check_allowance(&payer).await.unwrap(),
            AllowanceDecision::Allow
        );
        assert_eq!(svc.snapshot(&payer).await.unwrap().blocked_reason, None);

        // Changing settings directly keeps this admission test independent of settlement.
        repo.update_overage(&payer, true, 1_000).await.unwrap();
        assert_eq!(svc.snapshot(&payer).await.unwrap().blocked_reason, None);
        assert_eq!(
            svc.check_allowance(&payer).await.unwrap(),
            AllowanceDecision::Allow
        );

        repo.state.lock().unwrap().suspended = true;
        assert_eq!(
            svc.check_allowance(&payer).await.unwrap(),
            AllowanceDecision::Allow
        );
        assert_eq!(svc.snapshot(&payer).await.unwrap().blocked_reason, None);
    }
}

#[tokio::test]
async fn enabled_enforces_allowances_under_either_settlement_policy_without_settling() {
    for billing in [AiUsageBilling::Disabled, AiUsageBilling::Enabled] {
        let (svc, repo, payments, usage) = premium_service_with(billing, 4_000);
        let payer = user("payer@x.com");
        assert_eq!(
            svc.check_allowance(&payer).await.unwrap(),
            AllowanceDecision::Deny(DenyReason::AllowanceExhausted)
        );
        assert_eq!(
            svc.snapshot(&payer).await.unwrap().blocked_reason,
            Some(DenyReason::AllowanceExhausted)
        );
        repo.update_overage(&payer, true, 1_000).await.unwrap();
        *usage.cents.lock().unwrap() = 5_000;
        assert_eq!(
            svc.check_allowance(&payer).await.unwrap(),
            AllowanceDecision::Deny(DenyReason::AllowanceExhausted)
        );
        repo.state.lock().unwrap().auto_reload_suspended = true;
        assert_eq!(
            svc.check_allowance(&payer).await.unwrap(),
            AllowanceDecision::Deny(DenyReason::OveragePaymentFailed)
        );
        assert!(repo.charges().is_empty());
        assert!(repo.state.lock().unwrap().consumed.is_empty());
        assert!(payments.opened().is_empty());
        assert!(payments.payments().is_empty());
    }
}

#[tokio::test]
async fn default_disabled_gate_and_disabled_settlement_do_not_read_entitlements() {
    struct PanicEntitlements;
    impl EntitlementSource for PanicEntitlements {
        async fn entitlement(&self, _: &MacroUserIdStr<'_>) -> Result<Entitlement> {
            panic!("must not read entitlements")
        }
        async fn stripe_customer_id(&self, _: &MacroUserIdStr<'_>) -> Result<Option<String>> {
            panic!("must not resolve a payment customer")
        }
        async fn team_payer(&self, _: Uuid) -> Result<Option<MacroUserIdStr<'static>>> {
            panic!("must not resolve a team payer")
        }
    }
    let svc = BillingServiceImpl::new(
        PanicEntitlements,
        FakeUsage::default(),
        FakeRepo::default(),
        FakePayments::default(),
        AiPricing::testing(),
    );
    assert_eq!(
        svc.check_allowance(&user("payer@x.com")).await.unwrap(),
        AllowanceDecision::Allow
    );
    // Quota enforcement alone never turns settlement on.
    svc.with_enforcement(AiUsageEnforcement::Enabled)
        .settle(&user("payer@x.com"))
        .await
        .unwrap();
}

#[tokio::test]
async fn disabled_settlement_preserves_credits_and_never_reserves_or_collects_overage() {
    let (mut svc, repo, payments, usage, _, payer, previous, current) = anchored_premium(1_000_000);
    svc.billing = AiUsageBilling::Disabled;
    svc.sync_period(&payer, current.start, current.end, None)
        .await
        .unwrap();
    usage.add(
        &payer,
        previous.start + chrono::Duration::days(2),
        1_000_000,
    );

    repo.update_overage(&payer, true, 10_000).await.unwrap();
    svc.apply_credit_purchase(&payer, 2_500, "cs_paused")
        .await
        .unwrap();
    svc.apply_credit_purchase(&payer, 2_500, "cs_paused")
        .await
        .unwrap();
    svc.settle(&payer).await.unwrap();
    svc.settle(&payer).await.unwrap();

    let snapshot = svc.snapshot(&payer).await.unwrap();
    assert_eq!(snapshot.used_cents, 1_000_000);
    assert_eq!(snapshot.credit_balance_cents, 2_500);
    assert_eq!(snapshot.credits_consumed_cents, 0);
    assert_eq!(snapshot.overage_charged_cents, 0);
    assert!(repo.state.lock().unwrap().consumed.is_empty());
    assert!(repo.charges().is_empty());
    assert!(payments.opened().is_empty());
    assert!(payments.payments().is_empty());
}

#[tokio::test]
async fn enabled_settlement_does_not_retry_pending_or_failed_direct_charges() {
    for status in [OverageChargeStatus::Pending, OverageChargeStatus::Failed] {
        for invoice in [None, Some("in_existing".to_string())] {
            let (svc, repo, payments, _) = premium_service_with(AiUsageBilling::Enabled, 1_000_000);
            let payer = user("payer@x.com");
            let period = BillingPeriod::current(None, Utc::now());
            repo.state.lock().unwrap().charges.push(FakeCharge {
                id: macro_uuid::generate_uuid_v7(),
                period_start: period.start,
                amount_cents: 1_000,
                status,
                invoice: invoice.clone(),
            });

            repo.update_overage(&payer, true, 10_000).await.unwrap();
            repo.pause_reloads();
            svc.settle(&payer).await.unwrap();

            let charges = repo.charges();
            assert_eq!(charges.len(), 1);
            assert_eq!(charges[0].status, status);
            assert_eq!(charges[0].invoice, invoice);
            assert!(payments.opened().is_empty());
            assert!(payments.payments().is_empty());
        }
    }
}

#[tokio::test]
async fn free_users_are_hard_capped_at_the_free_allowance() {
    // `FakeUsage::cents` is attributed to the first requested user, which for
    // a free user is the user themself.
    let (svc, repo, _, usage) = premium_service(499);
    let free = user("free@x.com");
    assert_eq!(
        svc.check_allowance(&free).await.unwrap(),
        AllowanceDecision::Allow
    );
    let snap = svc.snapshot(&free).await.unwrap();
    assert_eq!(snap.tier, PlanTier::Free);
    assert_eq!(snap.included_cents, 500);
    assert_eq!(snap.used_cents, 499);
    assert_eq!(snap.remaining_cents, 1);
    assert_eq!(snap.blocked_reason, None);
    // The free period is the calendar month: no Stripe anchor exists.
    let month = BillingPeriod::calendar_month(Utc::now());
    assert_eq!(
        BillingPeriod {
            start: snap.period_start,
            end: snap.period_end
        },
        month
    );
    // Even a live anchor left behind by a lapsed subscription (the fake
    // repo's settings are shared by every payer) does not move it.
    let start = Utc::now() - chrono::Duration::days(3);
    repo.set_period(&free, start, start + chrono::Duration::days(30))
        .await
        .unwrap();
    let snap = svc.snapshot(&free).await.unwrap();
    assert_eq!(
        (snap.period_start, snap.period_end),
        (month.start, month.end)
    );

    *usage.cents.lock().unwrap() = 500;
    assert_eq!(
        svc.check_allowance(&free).await.unwrap(),
        AllowanceDecision::Deny(DenyReason::FreeAllowanceExhausted)
    );
    let snap = svc.snapshot(&free).await.unwrap();
    assert_eq!(snap.remaining_cents, 0);
    assert_eq!(
        snap.blocked_reason,
        Some(DenyReason::FreeAllowanceExhausted)
    );

    // Nothing is ever settled for a free user, and they cannot buy their way out.
    svc.settle(&free).await.unwrap();
    assert_eq!(repo.state.lock().unwrap().balance, 0);
    assert!(matches!(
        svc.update_overage(&free, true, 5_000).await,
        Err(BillingError::FreePlan)
    ));
    assert!(matches!(
        svc.update_auto_reload(&free, true, AutoReloadThresholds::default())
            .await,
        Err(BillingError::FreePlan)
    ));
    assert!(matches!(
        svc.create_credit_checkout(&free, 1_000, String::new(), String::new())
            .await,
        Err(BillingError::FreePlan)
    ));
}

#[tokio::test]
async fn earned_bonus_raises_the_free_allowance_up_to_the_cap() {
    let (svc, repo, _, usage) = premium_service(500);
    let free = user("free@x.com");
    assert_eq!(
        svc.check_allowance(&free).await.unwrap(),
        AllowanceDecision::Deny(DenyReason::FreeAllowanceExhausted)
    );

    // Two rewards: $20 more allowance at provider cost.
    repo.state.lock().unwrap().free_bonus_cents = 2_000;
    let snap = svc.snapshot(&free).await.unwrap();
    assert_eq!(snap.included_cents, 2_500);
    assert_eq!(snap.remaining_cents, 2_000);
    assert_eq!(
        svc.check_allowance(&free).await.unwrap(),
        AllowanceDecision::Allow
    );

    // Past the cap, more rewards add nothing.
    repo.state.lock().unwrap().free_bonus_cents = 9_000;
    *usage.cents.lock().unwrap() = 0;
    let snap = svc.snapshot(&free).await.unwrap();
    assert_eq!(snap.included_cents, 500 + 5_000);
}

#[tokio::test]
async fn free_users_are_not_gated_while_enforcement_is_off() {
    let (svc, ..) = premium_service_with(AiUsageBilling::Enabled, 1_000_000);
    let svc = svc.with_enforcement(AiUsageEnforcement::Disabled);
    let free = user("free@x.com");
    assert_eq!(
        svc.check_allowance(&free).await.unwrap(),
        AllowanceDecision::Allow
    );
    let snap = svc.snapshot(&free).await.unwrap();
    assert_eq!(snap.used_cents, 1_000_000);
    assert_eq!(snap.remaining_cents, 0);
    assert_eq!(snap.blocked_reason, None);
}

#[tokio::test]
async fn credits_unblock_and_settlement_consumes_them() {
    let (svc, repo, ..) = premium_service(2_600);
    let payer = user("payer@x.com");
    assert!(matches!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Deny(_)
    ));

    svc.apply_credit_purchase(&payer, 2_500, "cs_1")
        .await
        .unwrap();
    // The purchase settles: 600 cost over is 630 consumed, 1_870 left, which
    // pays for 1_780 more cost cents at the markup.
    let snap = svc.snapshot(&payer).await.unwrap();
    assert_eq!(snap.credits_consumed_cents, 630);
    assert_eq!(snap.credit_balance_cents, 1_870);
    assert_eq!(snap.uncovered_cents, 0);
    assert_eq!(snap.remaining_cents, 1_780);
    assert_eq!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Allow
    );

    // A webhook retry books nothing twice.
    svc.apply_credit_purchase(&payer, 2_500, "cs_1")
        .await
        .unwrap();
    assert_eq!(repo.state.lock().unwrap().balance, 1_870);
}

#[tokio::test]
async fn legacy_overage_opt_in_never_funds_or_charges_usage() {
    let (svc, repo, payments, _) = premium_service(5_000);
    let payer = user("payer@x.com");
    repo.update_overage(&payer, true, 10_000).await.unwrap();
    repo.pause_reloads();
    repo.set_balance(500);
    svc.settle(&payer).await.unwrap();
    let snap = svc.snapshot(&payer).await.unwrap();
    assert_eq!(snap.credits_consumed_cents, 500);
    assert_eq!(snap.credit_balance_cents, 0);
    assert_eq!(snap.uncovered_cents, 2_650);
    assert_eq!(snap.remaining_cents, 0);
    assert_eq!(snap.blocked_reason, Some(DenyReason::OveragePaymentFailed));
    assert!(repo.charges().is_empty());
    assert!(payments.opened().is_empty());
    assert!(payments.payments().is_empty());
}

#[tokio::test]
async fn direct_usage_billing_cannot_be_enabled() {
    let (svc, repo, payments, _) = premium_service(5_000);
    let payer = user("payer@x.com");
    for limit in [100, 5_000, 500_000] {
        assert!(matches!(
            svc.update_overage(&payer, true, limit).await,
            Err(BillingError::DirectUsageBillingDisabled)
        ));
    }
    assert!(!repo.settings(&payer).await.unwrap().overage_enabled);
    assert!(repo.charges().is_empty());
    assert!(payments.payments().is_empty());
}

#[tokio::test]
async fn only_the_payer_manages_billing_and_needs_a_paid_plan() {
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let team = Entitlement {
        tier: PlanTier::Premium,
        seat_tiers: vec![PlanTier::Premium, PlanTier::Premium],
        unlimited: false,
        payer: owner.clone(),
        billed_users: vec![owner.clone(), member.clone()],
        scope: PayerScope::TeamOwner {
            team_id: macro_uuid::generate_uuid_v7(),
        },
    };
    let ents = FakeEntitlements::default()
        .with(team)
        .with_customer(&owner, "cus_owner");
    let svc = BillingServiceImpl::new(
        ents,
        FakeUsage::default(),
        FakeRepo::default(),
        FakePayments::default(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    assert!(matches!(
        svc.update_overage(&member, true, 1_000).await,
        Err(BillingError::NotPayer)
    ));
    assert!(matches!(
        svc.update_auto_reload(&member, true, AutoReloadThresholds::default())
            .await,
        Err(BillingError::NotPayer)
    ));
    assert!(matches!(
        svc.create_credit_checkout(&member, 1_000, "s".into(), "c".into())
            .await,
        Err(BillingError::NotPayer)
    ));
    assert!(matches!(
        svc.create_credit_checkout(&owner, 1_234, "s".into(), "c".into())
            .await,
        Err(BillingError::InvalidCreditAmount)
    ));
    assert!(matches!(
        svc.update_overage(&owner, true, 100).await,
        Err(BillingError::DirectUsageBillingDisabled)
    ));
    let url = svc
        .create_credit_checkout(&owner, 2_500, "s".into(), "c".into())
        .await
        .unwrap();
    assert!(url.starts_with("https://checkout.stripe.test"));

    let free = user("free@x.com");
    assert!(matches!(
        svc.create_credit_checkout(&free, 1_000, "s".into(), "c".into())
            .await,
        Err(BillingError::FreePlan)
    ));

    // A member's snapshot shows their own seat allowance but no payer controls.
    let snap = svc.snapshot(&member).await.unwrap();
    assert!(!snap.can_manage_billing);
    assert_eq!(snap.seats, 2);
    assert_eq!(snap.included_cents, 2_000);
}

#[tokio::test]
async fn summary_reports_calendar_month_commitments_and_minimum_reload_cap_status() {
    let (service, repo, _, _) = premium_service(0);
    let payer = user("payer@x.com");
    let now = Utc::now();
    let month = BillingPeriod::calendar_month(now);
    {
        let mut state = repo.state.lock().unwrap();
        state.settings.auto_reload.monthly_limit_cents = Some(5_000);
        for (amount_cents, status, invoice, created_at) in [
            (2_500, CreditReloadStatus::Paid, Some("in_paid"), now),
            (2_000, CreditReloadStatus::Pending, None, now),
            (450, CreditReloadStatus::Failed, Some("in_retry"), now),
            (10_000, CreditReloadStatus::Failed, None, now),
            (
                10_000,
                CreditReloadStatus::Paid,
                Some("in_old"),
                month.start - chrono::Duration::seconds(1),
            ),
            (10_000, CreditReloadStatus::Paid, Some("in_next"), month.end),
        ] {
            state.reloads.push(FakeReload {
                id: macro_uuid::generate_uuid_v7(),
                amount_cents,
                status,
                invoice: invoice.map(str::to_string),
                created_at,
                kind: CreditReloadKind::Automatic,
                purchased_by: None,
            });
        }
    }
    // Manual credit balance does not consume the reload cap.
    repo.set_balance(50_000);
    let snapshot = service.snapshot(&payer).await.unwrap();
    let budget = snapshot.auto_reload.monthly_budget.unwrap();
    assert_eq!(budget.committed_cents, 4_950);
    assert_eq!(budget.resets_at, month.end);
    assert!(
        !budget.limit_reached,
        "exactly the minimum reload still fits"
    );
    repo.state.lock().unwrap().reloads.push(FakeReload {
        id: macro_uuid::generate_uuid_v7(),
        amount_cents: 1,
        status: CreditReloadStatus::Paid,
        invoice: Some("in_last_cent".to_string()),
        created_at: now,
        kind: CreditReloadKind::Automatic,
        purchased_by: None,
    });
    let budget = service
        .snapshot(&payer)
        .await
        .unwrap()
        .auto_reload
        .monthly_budget
        .unwrap();
    assert_eq!(budget.committed_cents, 4_951);
    assert!(budget.limit_reached);
    let reads = repo.state.lock().unwrap().reload_budget_payers.len();
    service.check_allowance(&payer).await.unwrap();
    assert_eq!(repo.state.lock().unwrap().reload_budget_payers.len(), reads);
    repo.state
        .lock()
        .unwrap()
        .settings
        .auto_reload
        .monthly_limit_cents = None;
    assert!(
        service
            .snapshot(&payer)
            .await
            .unwrap()
            .auto_reload
            .monthly_budget
            .is_none()
    );
}

#[tokio::test]
async fn team_seats_keep_allowances_separate_and_share_credits() {
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let team = Entitlement {
        tier: PlanTier::Premium,
        seat_tiers: vec![PlanTier::Premium, PlanTier::Premium],
        unlimited: false,
        payer: owner.clone(),
        billed_users: vec![owner.clone(), member.clone()],
        scope: PayerScope::TeamOwner {
            team_id: macro_uuid::generate_uuid_v7(),
        },
    };
    let entitlements = FakeEntitlements::default()
        .with(team)
        .with_customer(&owner, "cus_owner");
    let usage = FakeUsage::default();
    usage.add(&member, Utc::now(), 3_000);
    let repo = FakeRepo::default();
    repo.state
        .lock()
        .unwrap()
        .settings
        .auto_reload
        .monthly_limit_cents = Some(5_000);
    let service = BillingServiceImpl::new(
        entitlements,
        usage,
        repo.clone(),
        FakePayments::default(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled)
    .with_enforcement(AiUsageEnforcement::Enabled);

    let owner_snapshot = service.snapshot(&owner).await.unwrap();
    assert_eq!(owner_snapshot.used_cents, 0);
    assert_eq!(owner_snapshot.included_cents, 2_000);
    let member_snapshot = service.snapshot(&member).await.unwrap();
    assert_eq!(member_snapshot.used_cents, 3_000);
    assert_eq!(member_snapshot.included_cents, 2_000);
    assert_eq!(
        owner_snapshot
            .auto_reload
            .monthly_budget
            .unwrap()
            .committed_cents,
        0
    );
    assert_eq!(
        member_snapshot
            .auto_reload
            .monthly_budget
            .unwrap()
            .committed_cents,
        0
    );
    assert_eq!(
        repo.state.lock().unwrap().reload_budget_payers,
        vec![owner.as_ref().to_string(); 2]
    );
    assert_eq!(
        member_snapshot.blocked_reason,
        Some(DenyReason::AllowanceExhausted)
    );

    service
        .apply_credit_purchase(&owner, 2_500, "cs_team")
        .await
        .unwrap();
    // 1_000 cost over the member's allowance is 1_050 of the shared credits.
    let member_snapshot = service.snapshot(&member).await.unwrap();
    assert_eq!(member_snapshot.credits_consumed_cents, 1_050);
    assert_eq!(member_snapshot.credit_balance_cents, 1_450);
    assert_eq!(member_snapshot.blocked_reason, None);
    assert_eq!(repo.state.lock().unwrap().balance, 1_450);
}

#[tokio::test]
async fn overage_invoice_webhooks_update_suspension() {
    let (svc, repo, _, _) = premium_service(3_500);
    let payer = user("payer@x.com");
    let invoice = "in_legacy".to_string();
    repo.state.lock().unwrap().charges.push(FakeCharge {
        id: macro_uuid::generate_uuid_v7(),
        period_start: BillingPeriod::current(None, Utc::now()).start,
        amount_cents: 1_575,
        status: OverageChargeStatus::Pending,
        invoice: Some(invoice.clone()),
    });

    svc.mark_overage_invoice(&invoice, false).await.unwrap();
    assert!(svc.snapshot(&payer).await.unwrap().overage_suspended);

    // Stripe's own retry collected it.
    svc.mark_overage_invoice(&invoice, true).await.unwrap();
    let snap = svc.snapshot(&payer).await.unwrap();
    assert!(!snap.overage_suspended);
    assert_eq!(snap.overage_charged_cents, 1_575);

    // Paid is terminal: a late or duplicate failure changes nothing.
    svc.mark_overage_invoice(&invoice, false).await.unwrap();
    let snap = svc.snapshot(&payer).await.unwrap();
    assert!(!snap.overage_suspended);
    assert_eq!(snap.overage_charged_cents, 1_575);
    assert_eq!(repo.charges()[0].status, OverageChargeStatus::Paid);

    // Unknown invoices are ignored.
    svc.mark_overage_invoice("in_unknown", false).await.unwrap();
    assert!(!svc.snapshot(&payer).await.unwrap().overage_suspended);
}

#[tokio::test]
async fn out_of_order_invoice_webhooks_follow_the_newest_charge() {
    let (svc, repo, _, _) = premium_service(5_500);
    let payer = user("payer@x.com");
    let (a, b) = ("in_legacy_a".to_string(), "in_legacy_b".to_string());
    for (invoice, amount) in [(&a, 2_100), (&b, 1_575)] {
        repo.state.lock().unwrap().charges.push(FakeCharge {
            id: macro_uuid::generate_uuid_v7(),
            period_start: BillingPeriod::current(None, Utc::now()).start,
            amount_cents: amount,
            status: OverageChargeStatus::Pending,
            invoice: Some(invoice.clone()),
        });
    }

    // B fails: suspended.
    svc.mark_overage_invoice(&b, false).await.unwrap();
    assert!(svc.snapshot(&payer).await.unwrap().overage_suspended);
    // A late `paid` for the older A must not lift B's suspension.
    svc.mark_overage_invoice(&a, true).await.unwrap();
    let snap = svc.snapshot(&payer).await.unwrap();
    assert!(snap.overage_suspended);
    assert_eq!(snap.overage_charged_cents, 3_675);
    // B eventually collects: cleared, everything covered.
    svc.mark_overage_invoice(&b, true).await.unwrap();
    let snap = svc.snapshot(&payer).await.unwrap();
    assert!(!snap.overage_suspended);
    assert_eq!(snap.overage_charged_cents, 3_675);

    // The mirror image: a late failure for an older invoice after the newest
    // charge went through does not re-suspend.
    for charge in &mut repo.state.lock().unwrap().charges {
        charge.status = OverageChargeStatus::Pending;
    }
    svc.mark_overage_invoice(&b, true).await.unwrap();
    svc.mark_overage_invoice(&a, false).await.unwrap();
    let snap = svc.snapshot(&payer).await.unwrap();
    assert!(!snap.overage_suspended);
    // A remains coverage because its invoice can still collect. Settlement
    // retries that same invoice rather than replacing it.
    assert_eq!(snap.overage_charged_cents, 3_675);
    assert_eq!(repo.charges()[0].status, OverageChargeStatus::Failed);
}

#[tokio::test]
async fn disabled_billing_never_reloads_credits() {
    let (svc, repo, payments, _) = premium_service_with(AiUsageBilling::Disabled, 2_600);
    let payer = user("payer@x.com");
    repo.set_balance(500);

    let snap = svc
        .update_auto_reload(&payer, true, AutoReloadThresholds::default())
        .await
        .unwrap();
    assert!(snap.overage_enabled);
    assert!(snap.auto_reload.active);
    svc.settle(&payer).await.unwrap();
    svc.snapshot(&payer).await.unwrap();

    assert!(repo.reloads().is_empty());
    assert!(payments.opened_reloads().is_empty());
    assert!(payments.payments().is_empty());
    assert_eq!(repo.state.lock().unwrap().balance, 500);
}

#[tokio::test]
async fn overage_off_never_reloads_credits() {
    let (svc, repo, payments, _) = premium_service(2_600);
    let payer = user("payer@x.com");
    repo.set_balance(500);

    svc.settle(&payer).await.unwrap();
    let snap = svc.snapshot(&payer).await.unwrap();

    assert!(!snap.overage_enabled);
    assert!(!snap.auto_reload.active);
    assert!(!snap.auto_reload.suspended);
    assert!(repo.reloads().is_empty());
    assert!(payments.opened_reloads().is_empty());
    // The 630 owed drains the 500 of credits; the rest stays uncovered.
    assert_eq!(snap.credit_balance_cents, 0);
    assert_eq!(snap.uncovered_cents, 130);
}

#[tokio::test]
async fn a_low_balance_reloads_credits_before_overage_is_reserved() {
    let (svc, repo, payments, _) = premium_service(2_600);
    let payer = user("payer@x.com");
    repo.set_balance(500);

    // 600 cost over is 630 owed: the balance would end at -130, so the
    // reload brings it back to the $100 target after this usage is paid.
    let snap = svc
        .update_auto_reload(&payer, true, thresholds(1_000, 10_000, None))
        .await
        .unwrap();
    let opened = payments.opened_reloads();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].amount_cents, 10_130);
    assert_eq!(opened[0].customer_id, "cus_123");
    assert_eq!(opened[0].payer, payer);
    assert_eq!(opened[0].scope, SubscriptionScope::Personal);
    assert!(opened[0].description.contains("$101.30"));
    let reloads = repo.reloads();
    assert_eq!(reloads.len(), 1);
    assert_eq!(reloads[0].status, CreditReloadStatus::Paid);
    assert_eq!(
        reloads[0].invoice.as_deref(),
        Some(format!("in_{}", reloads[0].id).as_str())
    );
    assert_eq!(
        payments.payments(),
        vec![(reloads[0].id, format!("in_{}", reloads[0].id))]
    );

    // The reloaded credits covered the usage: no overage chunk was reserved.
    assert_eq!(snap.credits_consumed_cents, 630);
    assert_eq!(snap.credit_balance_cents, 10_000);
    assert_eq!(snap.overage_charged_cents, 0);
    assert_eq!(snap.uncovered_cents, 0);
    assert!(repo.charges().is_empty());
    assert!(payments.opened().is_empty());

    // Back at the target, nothing more is reloaded.
    svc.settle(&payer).await.unwrap();
    assert_eq!(repo.reloads().len(), 1);
}

#[tokio::test]
async fn reload_amount_covers_the_usage_about_to_be_consumed() {
    // 1_904 cost over is exactly 2_000 owed at the 5% markup.
    let (svc, repo, payments, _) = premium_service(3_904);
    let payer = user("payer@x.com");
    repo.set_balance(500);

    let snap = svc
        .update_auto_reload(&payer, true, thresholds(1_000, 10_000, None))
        .await
        .unwrap();

    // 500 on hand less 2_000 owed is -1_500; reaching 10_000 takes 11_500.
    assert_eq!(payments.opened_reloads()[0].amount_cents, 11_500);
    assert_eq!(repo.reloads()[0].amount_cents, 11_500);
    assert_eq!(snap.credits_consumed_cents, 2_000);
    assert_eq!(snap.credit_balance_cents, 10_000);
    assert!(repo.charges().is_empty());
}

#[tokio::test]
async fn monthly_spend_limit_caps_reloads() {
    let (svc, repo, payments, usage) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_balance(500);

    let snap = svc
        .update_auto_reload(&payer, true, thresholds(1_000, 10_000, Some(5_000)))
        .await
        .unwrap();
    assert_eq!(payments.opened_reloads()[0].amount_cents, 5_000);
    assert_eq!(snap.credit_balance_cents, 5_500);
    assert_eq!(snap.auto_reload.monthly_spend_limit_cents, Some(5_000));

    // The month's limit is spent: draining the balance reloads nothing more.
    repo.set_balance(500);
    *usage.cents.lock().unwrap() = 10_000;
    svc.settle(&payer).await.unwrap();
    assert_eq!(repo.reloads().len(), 1);
    assert_eq!(payments.opened_reloads().len(), 1);
    assert_eq!(repo.state.lock().unwrap().balance, 0);
    assert!(repo.charges().is_empty());
    assert!(payments.opened().is_empty());
    assert_eq!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Deny(DenyReason::AllowanceExhausted)
    );
}

#[tokio::test]
async fn a_declined_reload_stays_pending_for_the_webhook() {
    let (svc, repo, payments, _) = premium_service(3_500);
    let payer = user("payer@x.com");
    repo.set_balance(500);
    payments.set_pay(PayOutcome::Declined);

    let snap = svc
        .update_auto_reload(&payer, true, AutoReloadThresholds::default())
        .await
        .unwrap();
    // Not suspended: Stripe retries, the webhook decides.
    assert!(snap.auto_reload.active);
    assert!(!snap.auto_reload.suspended);
    assert_eq!(snap.credit_balance_cents, 0);
    assert_eq!(snap.uncovered_cents, 1_075);
    assert_eq!(snap.remaining_cents, 0);
    assert!(repo.charges().is_empty());
    assert!(payments.opened().is_empty());
    let reloads = repo.reloads();
    assert_eq!(reloads.len(), 1);
    assert_eq!(reloads[0].status, CreditReloadStatus::Pending);
    assert!(reloads[0].invoice.is_some());

    // While it is open no second reload is reserved or attempted.
    svc.settle(&payer).await.unwrap();
    assert_eq!(repo.reloads().len(), 1);
    assert_eq!(payments.payments().len(), 1);
}

#[tokio::test]
async fn a_failed_reload_blocks_unfunded_usage_without_a_direct_charge() {
    for fail_open in [false, true] {
        let (svc, repo, payments, _) = premium_service(3_500);
        let payer = user("payer@x.com");
        payments.set_pay(PayOutcome::Error);
        *payments.fail_open.lock().unwrap() = fail_open;
        let snap = svc
            .update_auto_reload(&payer, true, AutoReloadThresholds::default())
            .await
            .unwrap();
        assert_eq!(repo.reloads().len(), 1);
        assert_eq!(repo.reloads()[0].status, CreditReloadStatus::Failed);
        assert!(snap.auto_reload.suspended);
        assert!(!snap.auto_reload.active);
        assert_eq!(snap.uncovered_cents, 1_575);
        assert_eq!(snap.remaining_cents, 0);
        assert_eq!(
            svc.check_allowance(&payer).await.unwrap(),
            AllowanceDecision::Deny(DenyReason::OveragePaymentFailed)
        );
        svc.settle(&payer).await.unwrap();
        assert!(repo.charges().is_empty());
        assert!(payments.opened().is_empty());
        assert_eq!(payments.payments().len(), usize::from(!fail_open));
    }
}

#[tokio::test]
async fn enabling_auto_reload_validates_the_thresholds() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_balance(500);

    for invalid in [
        thresholds(0, 10_000, None),
        thresholds(-1, 10_000, None),
        thresholds(1_000, 1_049, None),
        thresholds(1_000, 500_001, None),
        thresholds(1_000, 10_000, Some(0)),
    ] {
        assert!(
            matches!(
                svc.update_auto_reload(&payer, true, invalid).await,
                Err(BillingError::InvalidAutoReload(_))
            ),
            "{invalid:?} must be rejected"
        );
    }
    let settings = repo.settings(&payer).await.unwrap();
    assert!(!settings.overage_enabled);
    assert_eq!(settings.auto_reload, AutoReloadThresholds::default());
    assert!(repo.reloads().is_empty());
    assert!(payments.opened_reloads().is_empty());

    // Disabling never validates: the stored thresholds are kept as they are.
    svc.update_auto_reload(&payer, false, thresholds(0, 0, Some(0)))
        .await
        .unwrap();
    assert_eq!(
        repo.settings(&payer).await.unwrap().auto_reload,
        AutoReloadThresholds::default()
    );
}

#[tokio::test]
async fn enabling_auto_reload_clears_suspensions_and_settles_without_a_direct_charge_cap() {
    let (svc, repo, _, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_balance(500);
    {
        let mut state = repo.state.lock().unwrap();
        state.suspended = true;
        state.auto_reload_suspended = true;
    }

    // Reloads do not authorize a direct-charge cap, even without a monthly limit.
    let snap = svc
        .update_auto_reload(&payer, true, thresholds(2_000, 20_000, None))
        .await
        .unwrap();
    assert!(snap.overage_enabled);
    assert!(!snap.overage_suspended);
    assert_eq!(snap.auto_reload.minimum_balance_cents, 2_000);
    assert_eq!(snap.auto_reload.target_balance_cents, 20_000);
    assert_eq!(snap.auto_reload.monthly_spend_limit_cents, None);
    assert!(!snap.auto_reload.suspended);
    assert!(snap.auto_reload.active);
    assert_eq!(repo.settings(&payer).await.unwrap().overage_limit_cents, 0);
    // Enabling settled, so the low balance reloaded at once.
    assert_eq!(repo.reloads().len(), 1);
    assert_eq!(repo.reloads()[0].amount_cents, 19_500);
    assert_eq!(snap.credit_balance_cents, 20_000);

    // The monthly limit applies only to reload purchases; keep the offered minimum.
    assert!(matches!(
        svc.update_auto_reload(&payer, true, thresholds(2_000, 20_000, Some(100)))
            .await,
        Err(BillingError::InvalidAutoReload(_))
    ));
    for monthly_limit in [OVERAGE_LIMIT_MIN_CENTS, 25_000, 1_000_000] {
        let snap = svc
            .update_auto_reload(&payer, true, thresholds(2_000, 20_000, Some(monthly_limit)))
            .await
            .unwrap();
        assert_eq!(
            snap.auto_reload.monthly_spend_limit_cents,
            Some(monthly_limit)
        );
        assert_eq!(repo.settings(&payer).await.unwrap().overage_limit_cents, 0);
    }
    assert_eq!(repo.reloads().len(), 1);
}

#[tokio::test]
async fn disabling_auto_reload_turns_overage_off_and_keeps_the_thresholds() {
    let (svc, repo, _, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_balance(10_000);
    let custom = thresholds(2_000, 20_000, Some(30_000));
    svc.update_auto_reload(&payer, true, custom).await.unwrap();

    let snap = svc
        .update_auto_reload(&payer, false, AutoReloadThresholds::default())
        .await
        .unwrap();
    assert!(!snap.overage_enabled);
    assert!(!snap.auto_reload.active);
    assert_eq!(snap.auto_reload.minimum_balance_cents, 2_000);
    assert_eq!(snap.auto_reload.target_balance_cents, 20_000);
    assert_eq!(snap.auto_reload.monthly_spend_limit_cents, Some(30_000));
    let settings = repo.settings(&payer).await.unwrap();
    assert!(!settings.overage_enabled);
    assert_eq!(settings.overage_limit_cents, 0);
    assert_eq!(settings.auto_reload, custom);

    // Off means off: a low balance no longer reloads.
    repo.set_balance(500);
    svc.settle(&payer).await.unwrap();
    assert!(repo.reloads().is_empty());
}

#[tokio::test]
async fn reload_invoice_webhooks_book_credits_once() {
    // Collected synchronously: the webhook finds nothing left to book.
    let (svc, repo, _, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_balance(500);
    svc.update_auto_reload(&payer, true, thresholds(1_000, 10_000, None))
        .await
        .unwrap();
    let invoice = repo.reloads()[0].invoice.clone().unwrap();
    assert_eq!(repo.state.lock().unwrap().balance, 10_000);
    svc.mark_credit_reload_invoice(&invoice, None, true)
        .await
        .unwrap();
    assert_eq!(repo.state.lock().unwrap().balance, 10_000);

    // Declined at first, collected by Stripe's retry: the webhook books it.
    let (svc, repo, payments, _) = premium_service(0);
    repo.set_balance(500);
    payments.set_pay(PayOutcome::Declined);
    svc.update_auto_reload(&payer, true, thresholds(1_000, 10_000, None))
        .await
        .unwrap();
    let invoice = repo.reloads()[0].invoice.clone().unwrap();
    assert_eq!(repo.state.lock().unwrap().balance, 500);
    svc.mark_credit_reload_invoice(&invoice, None, true)
        .await
        .unwrap();
    assert_eq!(repo.reloads()[0].status, CreditReloadStatus::Paid);
    assert_eq!(repo.state.lock().unwrap().balance, 10_000);

    // Paid is terminal: a duplicate or a late failure changes nothing.
    svc.mark_credit_reload_invoice(&invoice, None, true)
        .await
        .unwrap();
    svc.mark_credit_reload_invoice(&invoice, None, false)
        .await
        .unwrap();
    assert_eq!(repo.state.lock().unwrap().balance, 10_000);
    assert_eq!(repo.reloads()[0].status, CreditReloadStatus::Paid);
    assert!(!svc.snapshot(&payer).await.unwrap().auto_reload.suspended);

    // Unknown invoices are ignored.
    svc.mark_credit_reload_invoice("in_unknown", None, false)
        .await
        .unwrap();
    assert!(!svc.snapshot(&payer).await.unwrap().auto_reload.suspended);
}

#[tokio::test]
async fn a_failed_reload_invoice_webhook_pauses_reloads_only() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_balance(500);
    payments.set_pay(PayOutcome::Declined);
    svc.update_auto_reload(&payer, true, thresholds(1_000, 10_000, None))
        .await
        .unwrap();
    let invoice = repo.reloads()[0].invoice.clone().unwrap();

    svc.mark_credit_reload_invoice(&invoice, None, false)
        .await
        .unwrap();
    assert_eq!(repo.reloads()[0].status, CreditReloadStatus::Failed);
    let snap = svc.snapshot(&payer).await.unwrap();
    assert!(snap.auto_reload.suspended);
    assert!(!snap.auto_reload.active);
    // Overage itself is untouched by a reload failure.
    assert!(snap.overage_enabled);
    assert!(!snap.overage_suspended);

    // Paused: the low balance does not reload again.
    payments.set_pay(PayOutcome::Paid);
    svc.settle(&payer).await.unwrap();
    assert_eq!(repo.reloads().len(), 1);
    assert_eq!(repo.state.lock().unwrap().balance, 500);
}

#[tokio::test]
async fn snapshot_reports_whether_automatic_reload_is_active() {
    let (svc, repo, _, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_balance(10_000);

    let snap = svc.snapshot(&payer).await.unwrap();
    assert!(!snap.auto_reload.active);
    assert!(!snap.auto_reload.suspended);

    let snap = svc
        .update_auto_reload(&payer, true, AutoReloadThresholds::default())
        .await
        .unwrap();
    assert!(snap.auto_reload.active);

    // Historical overage suspensions do not stop automatic reloads.
    repo.suspend_overage(&payer).await.unwrap();
    let snap = svc.snapshot(&payer).await.unwrap();
    assert!(snap.overage_suspended);
    assert!(!snap.auto_reload.suspended);
    assert!(snap.auto_reload.active);

    svc.update_auto_reload(&payer, false, AutoReloadThresholds::default())
        .await
        .unwrap();
    assert!(!svc.snapshot(&payer).await.unwrap().auto_reload.active);
}

#[tokio::test]
async fn synced_period_anchors_the_snapshot() {
    let (svc, ..) = premium_service(0);
    let payer = user("payer@x.com");
    let start = Utc::now() - chrono::Duration::days(3);
    let end = start + chrono::Duration::days(30);
    svc.sync_period(&payer, start, end, None).await.unwrap();
    let snap = svc.snapshot(&payer).await.unwrap();
    assert_eq!(snap.period_start, start);
    assert_eq!(snap.period_end, end);
    for corrected in [
        end + chrono::Duration::days(2),
        end - chrono::Duration::days(2),
    ] {
        svc.sync_period(&payer, start, corrected, None)
            .await
            .unwrap();
        let snapshot = svc.snapshot(&payer).await.unwrap();
        assert_eq!(
            (snapshot.period_start, snapshot.period_end),
            (start, corrected)
        );
    }
    // Inverted periods are ignored.
    svc.sync_period(&payer, end, start, None).await.unwrap();
    assert_eq!(svc.snapshot(&payer).await.unwrap().period_start, start);
}

fn anchored_premium(
    used_cents: i64,
) -> (
    Service,
    FakeRepo,
    FakePayments,
    FakeUsage,
    FakeEntitlements,
    MacroUserIdStr<'static>,
    BillingPeriod,
    BillingPeriod,
) {
    let payer = user("payer@x.com");
    let ents = FakeEntitlements::default()
        .with(Entitlement::personal(payer.clone(), PlanTier::Premium))
        .with_customer(&payer, "cus_123");
    let usage = FakeUsage {
        cents: Arc::new(Mutex::new(used_cents)),
        entries: Default::default(),
    };
    let repo = FakeRepo::default();
    let payments = FakePayments::default();
    let svc = BillingServiceImpl::new(
        ents.clone(),
        usage.clone(),
        repo.clone(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);
    let current_start = Utc::now() - chrono::Duration::days(3);
    let current_end = current_start + chrono::Duration::days(30);
    let current = BillingPeriod {
        start: current_start,
        end: current_end,
    };
    let previous = current.previous();
    (svc, repo, payments, usage, ents, payer, previous, current)
}

#[tokio::test]
async fn snapshot_freezes_the_open_period_allowance_and_refreshes_it() {
    let (svc, repo, _, _, ents, payer, _, current) = anchored_premium(0);
    svc.sync_period(&payer, current.start, current.end, None)
        .await
        .unwrap();
    svc.snapshot(&payer).await.unwrap();
    let frozen = repo.allowance(current.start).expect("open period frozen");
    assert_eq!(
        frozen.seats,
        vec![SeatAllowance {
            user: payer.clone(),
            included_cents: 2_000,
        }]
    );

    // A roster change while the period is open refreshes the freeze.
    let member = user("member@x.com");
    ents.set(Entitlement {
        tier: PlanTier::Premium,
        seat_tiers: vec![PlanTier::Premium, PlanTier::Premium],
        unlimited: false,
        payer: payer.clone(),
        billed_users: vec![payer.clone(), member.clone()],
        scope: PayerScope::TeamOwner {
            team_id: macro_uuid::generate_uuid_v7(),
        },
    });
    svc.snapshot(&payer).await.unwrap();
    let frozen = repo
        .allowance(current.start)
        .expect("open period refreshed");
    assert_eq!(
        frozen.seats,
        vec![
            SeatAllowance {
                user: payer.clone(),
                included_cents: 2_000,
            },
            SeatAllowance {
                user: member,
                included_cents: 2_000,
            },
        ]
    );
}

#[tokio::test]
async fn previous_period_credits_use_the_frozen_allowance_not_the_live_one() {
    let (svc, repo, payments, usage, _, payer, previous, current) = anchored_premium(0);
    repo.pause_reloads();
    repo.set_balance(10_000);
    svc.sync_period(&payer, current.start, current.end, None)
        .await
        .unwrap();
    // A smaller allowance was in force while the previous period was open.
    repo.freeze(
        previous.start,
        PeriodAllowance {
            seats: vec![SeatAllowance {
                user: payer.clone(),
                included_cents: 1_000,
            }],
        },
    );
    repo.update_overage(&payer, true, 10_000).await.unwrap();
    usage.add(&payer, previous.start + chrono::Duration::days(2), 2_500);

    svc.settle(&payer).await.unwrap();

    // 2_500 cost against the frozen 1_000: 1_500 over, 1_575 prepaid credits.
    assert_eq!(repo.state.lock().unwrap().consumed[&previous.start], 1_575);
    assert!(payments.opened().is_empty());
    assert!(repo.charges().is_empty());
    // The closed period keeps its freeze; the open one reflects the live allowance.
    assert_eq!(
        repo.allowance(previous.start).unwrap().seats[0].included_cents,
        1_000
    );
    assert_eq!(
        repo.allowance(current.start).unwrap().seats[0].included_cents,
        2_000
    );
}

#[tokio::test]
async fn previous_period_does_not_charge_usage_its_frozen_allowance_included() {
    let (svc, repo, payments, usage, _, payer, previous, current) = anchored_premium(0);
    repo.pause_reloads();
    svc.sync_period(&payer, current.start, current.end, None)
        .await
        .unwrap();
    // A larger allowance was in force while the previous period was open.
    repo.freeze(
        previous.start,
        PeriodAllowance {
            seats: vec![SeatAllowance {
                user: payer.clone(),
                included_cents: 5_000,
            }],
        },
    );
    repo.update_overage(&payer, true, 10_000).await.unwrap();
    // Over the live 2_000, but inside the frozen 5_000.
    usage.add(&payer, previous.start + chrono::Duration::days(2), 4_000);

    svc.settle(&payer).await.unwrap();

    assert!(payments.opened().is_empty());
    assert!(repo.charges().is_empty());
}

#[tokio::test]
async fn previous_period_usage_never_triggers_a_reload() {
    let (svc, repo, payments, usage, _, payer, previous, current) = anchored_premium(0);
    svc.sync_period(&payer, current.start, current.end, None)
        .await
        .unwrap();
    // 2_000 cost over the closed period's allowance is 2_100 owed, with no
    // credits on hand.
    usage.add(&payer, previous.start + chrono::Duration::days(2), 4_000);

    svc.update_auto_reload(&payer, true, thresholds(1_000, 10_000, None))
        .await
        .unwrap();

    // Unfunded closed-period usage stays uncovered; only the open period reloads.
    assert!(payments.opened().is_empty());
    assert!(repo.charges().is_empty());
    let reloads = repo.reloads();
    assert_eq!(reloads.len(), 1);
    assert_eq!(reloads[0].amount_cents, 10_000);
    assert_eq!(repo.state.lock().unwrap().balance, 10_000);
}

fn one_seat(payer: &MacroUserIdStr<'static>, included_cents: i64) -> PeriodAllowance {
    PeriodAllowance {
        seats: vec![SeatAllowance {
            user: payer.clone(),
            included_cents,
        }],
    }
}

/// Credits consumed per period start, oldest first.
fn consumed_by_period(repo: &FakeRepo) -> Vec<(DateTime<Utc>, i64)> {
    let mut consumed: Vec<(DateTime<Utc>, i64)> = repo
        .state
        .lock()
        .unwrap()
        .consumed
        .iter()
        .filter(|(_, cents)| **cents > 0)
        .map(|(start, cents)| (*start, *cents))
        .collect();
    consumed.sort_unstable();
    consumed
}

#[tokio::test]
async fn older_frozen_periods_are_settled_inside_the_reconciliation_window() {
    let (svc, repo, payments, usage, _, payer, previous, current) = anchored_premium(0);
    repo.pause_reloads();
    repo.set_balance(10_000);
    svc.sync_period(&payer, current.start, current.end, None)
        .await
        .unwrap();
    // Three closed periods behind the previous one, each observed while open
    // and each run 1_500 past its frozen allowance; nothing settled them.
    let two_back = previous.previous();
    let three_back = two_back.previous();
    let four_back = three_back.previous();
    for period in [two_back, three_back, four_back] {
        repo.freeze(period.start, one_seat(&payer, 1_000));
        usage.add(&payer, period.start + chrono::Duration::days(2), 2_500);
    }

    svc.settle(&payer).await.unwrap();

    // The two inside the window are booked from credits against their own
    // freeze; the one beyond it is left alone rather than settled from a
    // guessed period.
    assert_eq!(
        consumed_by_period(&repo),
        vec![(three_back.start, 1_575), (two_back.start, 1_575)]
    );
    assert_eq!(repo.state.lock().unwrap().balance, 10_000 - 2 * 1_575);
    assert!(payments.opened().is_empty());

    // Settling again books nothing more.
    svc.settle(&payer).await.unwrap();
    assert_eq!(repo.state.lock().unwrap().balance, 10_000 - 2 * 1_575);
}

#[tokio::test]
async fn an_older_frozen_period_ends_where_the_unfrozen_previous_one_begins() {
    let (svc, repo, _, usage, _, payer, previous, current) = anchored_premium(0);
    repo.pause_reloads();
    repo.set_balance(10_000);
    svc.sync_period(&payer, current.start, current.end, None)
        .await
        .unwrap();
    // The period before the previous one was frozen and ran 1_500 over; the
    // previous one was never observed but still carries 200 of usage over
    // the live allowance.
    let two_back = previous.previous();
    repo.freeze(two_back.start, one_seat(&payer, 1_000));
    usage.add(&payer, two_back.start + chrono::Duration::days(2), 2_500);
    usage.add(&payer, previous.start + chrono::Duration::days(2), 2_200);

    svc.settle(&payer).await.unwrap();

    // Each period's usage is booked once, under its own key: the frozen
    // period stops where the derived previous period starts rather than
    // swallowing (and double billing) the usage after it.
    assert_eq!(
        consumed_by_period(&repo),
        vec![(two_back.start, 1_575), (previous.start, 210)]
    );
}

#[tokio::test]
async fn a_period_frozen_inside_the_previous_window_replaces_the_derived_one() {
    let (svc, repo, _, usage, _, payer, previous, current) = anchored_premium(0);
    repo.pause_reloads();
    repo.set_balance(10_000);
    svc.sync_period(&payer, current.start, current.end, None)
        .await
        .unwrap();
    // The subscription was re-anchored mid-cycle: the period that actually
    // preceded the open one started ten days after the derived previous
    // period would have, and was frozen under that start.
    let shifted = previous.start + chrono::Duration::days(10);
    repo.freeze(shifted, one_seat(&payer, 1_000));
    usage.add(&payer, shifted + chrono::Duration::days(2), 2_500);

    svc.settle(&payer).await.unwrap();

    // Booked once, under the frozen start and its 1_000 allowance: a second
    // settlement under the derived start (live 2_000 allowance, 525 owed)
    // would have consumed credits for the same usage twice.
    assert_eq!(consumed_by_period(&repo), vec![(shifted, 1_575)]);
    assert_eq!(repo.state.lock().unwrap().balance, 10_000 - 1_575);
}

#[tokio::test]
async fn previous_period_usage_uses_the_frozen_billed_users() {
    let owner = user("owner@x.com");
    let member_a = user("a@x.com");
    let member_b = user("b@x.com");
    let team_id = macro_uuid::generate_uuid_v7();
    let old_team = Entitlement {
        tier: PlanTier::Premium,
        seat_tiers: vec![PlanTier::Premium, PlanTier::Premium],
        unlimited: false,
        payer: owner.clone(),
        billed_users: vec![owner.clone(), member_a.clone()],
        scope: PayerScope::TeamOwner { team_id },
    };
    let new_team = Entitlement {
        billed_users: vec![owner.clone(), member_b.clone()],
        ..old_team.clone()
    };
    let ents = FakeEntitlements::default()
        .with(old_team.clone())
        .with_customer(&owner, "cus_owner");
    let usage = FakeUsage::default();
    let repo = FakeRepo::default();
    let payments = FakePayments::default();
    let svc = BillingServiceImpl::new(
        ents.clone(),
        usage.clone(),
        repo.clone(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);
    let current_start = Utc::now() - chrono::Duration::days(3);
    let current_end = current_start + chrono::Duration::days(30);
    let current = BillingPeriod {
        start: current_start,
        end: current_end,
    };
    let previous = current.previous();
    svc.sync_period(&owner, current.start, current.end, None)
        .await
        .unwrap();
    repo.freeze(
        previous.start,
        PeriodAllowance {
            seats: vec![
                SeatAllowance {
                    user: owner.clone(),
                    included_cents: 2_000,
                },
                SeatAllowance {
                    user: member_a.clone(),
                    included_cents: 2_000,
                },
            ],
        },
    );
    usage.add(&member_a, previous.start + chrono::Duration::days(2), 7_200);
    usage.add(
        &member_b,
        previous.start + chrono::Duration::days(2),
        50_000,
    );
    ents.set(new_team);
    repo.pause_reloads();
    repo.set_balance(10_000);
    repo.update_overage(&owner, true, 10_000).await.unwrap();
    svc.settle(&owner).await.unwrap();

    assert!(payments.opened().is_empty());
    assert!(repo.charges().is_empty());
    // Member A gets only their own $20 at-cost allowance, so 5_200 cost is
    // chargeable: 5_460 at the markup. The owner's unused allowance does not
    // offset it. Member B's usage is ignored because they were not a billed
    // user in that period.
    assert_eq!(repo.state.lock().unwrap().consumed[&previous.start], 5_460);
}

#[tokio::test]
async fn current_period_uses_the_live_allowance_not_a_stale_freeze() {
    let (svc, repo, payments, usage, _, payer, _, current) = anchored_premium(0);
    repo.pause_reloads();
    svc.sync_period(&payer, current.start, current.end, None)
        .await
        .unwrap();
    // A stale freeze of the open period with a smaller allowance.
    repo.freeze(
        current.start,
        PeriodAllowance {
            seats: vec![SeatAllowance {
                user: payer.clone(),
                included_cents: 1_000,
            }],
        },
    );
    repo.update_overage(&payer, true, 10_000).await.unwrap();
    // Current-period usage over the stale 1_000 but inside the live 2_000.
    *usage.cents.lock().unwrap() = 1_500;
    svc.settle(&payer).await.unwrap();
    assert!(payments.opened().is_empty());
    let snap = svc.snapshot(&payer).await.unwrap();
    assert_eq!(snap.included_cents, 2_000);
    assert_eq!(snap.used_cents, 1_500);
    assert_eq!(snap.uncovered_cents, 0);
    // The open period was re-frozen from the live entitlement.
    assert_eq!(
        repo.allowance(current.start).unwrap().seats[0].included_cents,
        2_000
    );
}

fn open_anchor(now: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>, OpenPeriodStart) {
    let start = now - chrono::Duration::days(1);
    let end = now + chrono::Duration::days(20);
    let open = BillingPeriod::current(Some((start, end)), now)
        .open_start(now)
        .unwrap();
    (start, end, open)
}

#[tokio::test]
async fn release_targets_the_payer_open_period() {
    let now = Utc::now();
    let (start, end, open) = open_anchor(now);
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let team_id = Uuid::from_u128(7);
    let repo = FakeRepo::default();
    repo.set_period(&owner, start, end).await.unwrap();
    let ents = FakeEntitlements::default().payer_for_team(team_id, owner.clone());
    let svc = BillingServiceImpl::new(
        ents,
        FakeUsage::default(),
        repo.clone(),
        FakePayments::default(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    svc.release(team_id, &member).await.unwrap();

    assert_eq!(
        repo.releases(),
        vec![(
            owner.as_ref().to_string(),
            open.start(),
            member.as_ref().to_string()
        )]
    );
    assert!(repo.allowance(open.start()).is_none());
}

#[tokio::test]
async fn release_missing_team_leaves_allowances_unchanged() {
    let member = user("member@x.com");
    let repo = FakeRepo::default();
    let period_start = Utc::now();
    repo.freeze(
        period_start,
        PeriodAllowance {
            seats: vec![SeatAllowance {
                user: member.clone(),
                included_cents: 2_000,
            }],
        },
    );
    let svc = BillingServiceImpl::new(
        FakeEntitlements::default(),
        FakeUsage::default(),
        repo.clone(),
        FakePayments::default(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    svc.release(Uuid::from_u128(8), &member).await.unwrap();

    assert!(repo.releases().is_empty());
    assert_eq!(
        repo.allowance(period_start).unwrap().seats,
        vec![SeatAllowance {
            user: member,
            included_cents: 2_000,
        }]
    );
}

#[tokio::test]
async fn release_refuses_to_remove_the_payer() {
    let now = Utc::now();
    let (start, end, open) = open_anchor(now);
    let owner = user("owner@x.com");
    let team_id = Uuid::from_u128(9);
    let repo = FakeRepo::default();
    repo.set_period(&owner, start, end).await.unwrap();
    repo.freeze(
        open.start(),
        PeriodAllowance {
            seats: vec![SeatAllowance {
                user: owner.clone(),
                included_cents: 2_000,
            }],
        },
    );
    let ents = FakeEntitlements::default().payer_for_team(team_id, owner.clone());
    let svc = BillingServiceImpl::new(
        ents,
        FakeUsage::default(),
        repo.clone(),
        FakePayments::default(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    svc.release(team_id, &owner).await.unwrap();

    assert!(repo.releases().is_empty());
    assert_eq!(
        repo.allowance(open.start()).unwrap().seats,
        vec![SeatAllowance {
            user: owner,
            included_cents: 2_000,
        }]
    );
}

#[tokio::test]
async fn position_keeps_matching_pairs_in_their_stored_order() {
    let now = Utc::now();
    let (start, end, open) = open_anchor(now);
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let team_id = Uuid::from_u128(10);
    let entitlement = Entitlement {
        tier: PlanTier::Premium,
        seat_tiers: vec![PlanTier::Premium, PlanTier::Max],
        unlimited: false,
        payer: owner.clone(),
        billed_users: vec![owner.clone(), member.clone()],
        scope: PayerScope::TeamOwner { team_id },
    };
    // The same seat/allowance pairs as the live entitlement, in another order.
    let stored = vec![
        SeatAllowance {
            user: member.clone(),
            included_cents: 10_000,
        },
        SeatAllowance {
            user: owner.clone(),
            included_cents: 2_000,
        },
    ];
    let repo = FakeRepo::default();
    repo.set_period(&owner, start, end).await.unwrap();
    repo.freeze(
        open.start(),
        PeriodAllowance {
            seats: stored.clone(),
        },
    );
    let svc = BillingServiceImpl::new(
        FakeEntitlements::default().with(entitlement),
        FakeUsage::default(),
        repo.clone(),
        FakePayments::default(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    svc.position(&owner, now).await.unwrap();

    assert_eq!(repo.allowance(open.start()).unwrap().seats, stored);
}

#[tokio::test]
async fn position_does_not_restore_a_member_released_between_entitlement_reads() {
    let now = Utc::now();
    let (start, end, open) = open_anchor(now);
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let bob = user("bob@x.com");
    let team_id = Uuid::from_u128(11);
    let before = Entitlement {
        tier: PlanTier::Premium,
        seat_tiers: vec![PlanTier::Premium, PlanTier::Premium],
        unlimited: false,
        payer: owner.clone(),
        billed_users: vec![owner.clone(), member.clone()],
        scope: PayerScope::TeamOwner { team_id },
    };
    let after = Entitlement {
        billed_users: vec![owner.clone()],
        seat_tiers: vec![PlanTier::Premium],
        ..before.clone()
    };
    let repo = FakeRepo::default();
    repo.set_period(&owner, start, end).await.unwrap();
    repo.freeze(
        open.start(),
        PeriodAllowance {
            seats: vec![
                SeatAllowance {
                    user: owner.clone(),
                    included_cents: 100,
                },
                SeatAllowance {
                    user: member.clone(),
                    included_cents: 100,
                },
                SeatAllowance {
                    user: bob.clone(),
                    included_cents: 300,
                },
            ],
        },
    );
    let ents = ReleaseOnSecondRead {
        calls: Arc::new(Mutex::new(0)),
        before,
        after: after.clone(),
        repo: repo.clone(),
        open,
        member: member.clone(),
    };
    let svc = BillingServiceImpl::new(
        ents,
        FakeUsage::default(),
        repo.clone(),
        FakePayments::default(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    let position = svc.position(&owner, now).await.unwrap();

    assert_eq!(position.entitlement.billed_users, after.billed_users);
    assert_eq!(
        repo.allowance(open.start()).unwrap().seats,
        vec![
            SeatAllowance {
                user: owner,
                included_cents: 100,
            },
            SeatAllowance {
                user: bob,
                included_cents: 300,
            },
        ]
    );
}

struct ReleaseOnSecondRead {
    calls: Arc<Mutex<u32>>,
    before: Entitlement,
    after: Entitlement,
    repo: FakeRepo,
    open: OpenPeriodStart,
    member: MacroUserIdStr<'static>,
}

impl EntitlementSource for ReleaseOnSecondRead {
    async fn entitlement(&self, _user: &MacroUserIdStr<'_>) -> Result<Entitlement> {
        let first_read = {
            let mut calls = self.calls.lock().unwrap();
            *calls += 1;
            *calls == 1
        };
        if first_read {
            Ok(self.before.clone())
        } else {
            self.repo
                .release_open_seat(&self.before.payer, self.open, &self.member)
                .await?;
            Ok(self.after.clone())
        }
    }

    async fn stripe_customer_id(&self, _user: &MacroUserIdStr<'_>) -> Result<Option<String>> {
        Ok(None)
    }

    async fn team_payer(&self, _team_id: Uuid) -> Result<Option<MacroUserIdStr<'static>>> {
        Ok(None)
    }
}

fn d(year: i32, month: u32, day: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(year, month, day, 0, 0, 0).unwrap()
}

fn apr_18_noon() -> DateTime<Utc> {
    d(2026, 4, 18) + chrono::Duration::hours(12)
}

fn premium_team(
    owner: &MacroUserIdStr<'static>,
    member: &MacroUserIdStr<'static>,
    team_id: Uuid,
) -> Entitlement {
    Entitlement {
        tier: PlanTier::Premium,
        seat_tiers: vec![PlanTier::Premium, PlanTier::Premium],
        unlimited: false,
        payer: owner.clone(),
        billed_users: vec![owner.clone(), member.clone()],
        scope: PayerScope::TeamOwner { team_id },
    }
}

#[tokio::test]
async fn missing_anchor_reads_the_subscription_period_once_and_stores_it() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 4, 10),
        end: d(2026, 5, 10),
    }));

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 10),
            end: d(2026, 5, 10),
        }
    );
    assert_eq!(
        repo.settings(&payer).await.unwrap().period_anchor,
        Some((d(2026, 4, 10), d(2026, 5, 10)))
    );
    assert_eq!(
        payments.period_requests(),
        vec![("cus_123".to_string(), SubscriptionScope::Personal)]
    );

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();
    assert_eq!(position.period.start, d(2026, 4, 10));
    assert_eq!(
        payments.period_requests(),
        vec![("cus_123".to_string(), SubscriptionScope::Personal)],
        "the stored anchor answers the second read"
    );
}

#[tokio::test]
async fn an_annual_subscription_is_metered_and_stored_by_the_month() {
    let payer = user("payer@example.com");
    let repo = FakeRepo::default();
    let payments = FakePayments::default();
    let svc = BillingServiceImpl::new(
        FakeEntitlements::default()
            .with(Entitlement::personal(payer.clone(), PlanTier::Business))
            .with_customer(&payer, "cus_123"),
        FakeUsage {
            cents: Arc::new(Mutex::new(0)),
            entries: Default::default(),
        },
        repo.clone(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_enforcement(AiUsageEnforcement::Enabled)
    .with_billing(AiUsageBilling::Enabled);
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 1, 10),
        end: d(2027, 1, 10),
    }));

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();

    // The allowance resets monthly, so April 18 falls in the Apr 10 - May 10
    // month of the year-long subscription period.
    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 10),
            end: d(2026, 5, 10),
        }
    );
    assert_eq!(
        repo.settings(&payer).await.unwrap().period_anchor,
        Some((d(2026, 4, 10), d(2026, 5, 10)))
    );
}

#[tokio::test]
async fn an_annual_anchor_stored_by_the_webhook_is_metered_by_the_month() {
    let payer = user("payer@example.com");
    let repo = FakeRepo::default();
    let payments = FakePayments::default();
    let svc = BillingServiceImpl::new(
        FakeEntitlements::default()
            .with(Entitlement::personal(payer.clone(), PlanTier::Max))
            .with_customer(&payer, "cus_123"),
        FakeUsage {
            cents: Arc::new(Mutex::new(0)),
            entries: Default::default(),
        },
        repo.clone(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_enforcement(AiUsageEnforcement::Enabled)
    .with_billing(AiUsageBilling::Enabled);
    // The subscription webhook stores the whole annual period.
    svc.sync_period(&payer, d(2026, 1, 10), d(2027, 1, 10), None)
        .await
        .unwrap();

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 10),
            end: d(2026, 5, 10),
        }
    );
    assert!(
        payments.period_requests().is_empty(),
        "the stored annual anchor answers without reading Stripe"
    );
}

#[tokio::test]
async fn ended_anchor_is_refreshed_from_the_subscription_before_rolling_forward() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_period(&payer, d(2026, 1, 15), d(2026, 2, 15))
        .await
        .unwrap();
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 4, 10),
        end: d(2026, 5, 10),
    }));

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 10),
            end: d(2026, 5, 10),
        },
        "the subscription window, not the anchor rolled to Apr 15"
    );
    assert_eq!(
        repo.settings(&payer).await.unwrap().period_anchor,
        Some((d(2026, 4, 10), d(2026, 5, 10)))
    );
}

#[tokio::test]
async fn overlapping_subscription_window_starts_at_the_stored_end() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_period(&payer, d(2026, 1, 15), d(2026, 2, 15))
        .await
        .unwrap();
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 2, 3),
        end: d(2026, 3, 3),
    }));

    let position = svc
        .position(&payer, d(2026, 2, 20) + chrono::Duration::hours(12))
        .await
        .unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 2, 15),
            end: d(2026, 3, 3),
        }
    );
    assert_eq!(
        repo.period_writes(),
        vec![
            (
                "macro|payer@x.com".to_string(),
                d(2026, 1, 15),
                d(2026, 2, 15)
            ),
            (
                "macro|payer@x.com".to_string(),
                d(2026, 2, 15),
                d(2026, 3, 3)
            ),
        ]
    );
    assert_eq!(
        repo.settings(&payer).await.unwrap().period_anchor,
        Some((d(2026, 2, 15), d(2026, 3, 3)))
    );

    svc.position(&payer, d(2026, 2, 21)).await.unwrap();
    assert_eq!(
        payments.period_requests(),
        vec![("cus_123".to_string(), SubscriptionScope::Personal)],
        "the stored window answers the second read"
    );
}

#[tokio::test]
async fn unrolled_subscription_window_rolls_the_anchor_and_stores_nothing() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_period(&payer, d(2026, 3, 18), d(2026, 4, 18))
        .await
        .unwrap();
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 3, 18),
        end: d(2026, 4, 18),
    }));

    let position = svc
        .position(&payer, d(2026, 4, 18) + chrono::Duration::minutes(30))
        .await
        .unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 18),
            end: d(2026, 5, 18),
        }
    );
    assert_eq!(
        repo.period_writes(),
        vec![(
            "macro|payer@x.com".to_string(),
            d(2026, 3, 18),
            d(2026, 4, 18)
        )],
        "only the seeded anchor was written"
    );
    assert_eq!(
        repo.settings(&payer).await.unwrap().period_anchor,
        Some((d(2026, 3, 18), d(2026, 4, 18)))
    );
}

#[tokio::test]
async fn subscription_window_after_now_keeps_the_calendar_month_and_stores_nothing() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 4, 19),
        end: d(2026, 5, 19),
    }));

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 1),
            end: d(2026, 5, 1),
        }
    );
    assert!(repo.period_writes().is_empty());
}

#[tokio::test]
async fn provider_failure_keeps_the_calendar_month_and_stores_nothing() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_period(PeriodReply::Failed);

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 1),
            end: d(2026, 5, 1),
        }
    );
    assert_eq!(repo.settings(&payer).await.unwrap().period_anchor, None);
}

#[tokio::test]
async fn provider_failure_rolls_an_ended_anchor_forward() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_period(&payer, d(2026, 1, 15), d(2026, 2, 15))
        .await
        .unwrap();
    payments.set_period(PeriodReply::Failed);

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 15),
            end: d(2026, 5, 15),
        }
    );
    assert_eq!(
        repo.settings(&payer).await.unwrap().period_anchor,
        Some((d(2026, 1, 15), d(2026, 2, 15)))
    );
}

#[tokio::test]
async fn a_failed_read_is_not_repeated_for_a_minute() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_period(PeriodReply::Failed);
    let first = apr_18_noon();

    svc.position(&payer, first).await.unwrap();
    let within = svc
        .position(&payer, first + chrono::Duration::seconds(59))
        .await
        .unwrap();
    assert_eq!(
        within.period,
        BillingPeriod {
            start: d(2026, 4, 1),
            end: d(2026, 5, 1),
        }
    );
    assert_eq!(payments.period_requests().len(), 1);

    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 4, 10),
        end: d(2026, 5, 10),
    }));
    let after = svc
        .position(&payer, first + chrono::Duration::seconds(60))
        .await
        .unwrap();
    assert_eq!(
        after.period,
        BillingPeriod {
            start: d(2026, 4, 10),
            end: d(2026, 5, 10),
        }
    );
    assert_eq!(payments.period_requests().len(), 2);
    assert_eq!(
        repo.settings(&payer).await.unwrap().period_anchor,
        Some((d(2026, 4, 10), d(2026, 5, 10)))
    );
}

#[tokio::test]
async fn an_empty_or_unadoptable_read_is_not_repeated_for_a_minute() {
    let future_window = PeriodReply::Found(BillingPeriod {
        start: d(2026, 4, 19),
        end: d(2026, 5, 19),
    });
    for reply in [PeriodReply::Missing, future_window] {
        let (svc, _, payments, _) = premium_service(0);
        let payer = user("payer@x.com");
        payments.set_period(reply);

        svc.position(&payer, apr_18_noon()).await.unwrap();
        let again = svc
            .position(&payer, apr_18_noon() + chrono::Duration::seconds(30))
            .await
            .unwrap();

        assert_eq!(
            again.period,
            BillingPeriod {
                start: d(2026, 4, 1),
                end: d(2026, 5, 1),
            },
            "{reply:?}"
        );
        assert_eq!(payments.period_requests().len(), 1, "{reply:?}");
    }
}

#[tokio::test]
async fn covering_anchor_never_reads_the_provider() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    repo.set_period(&payer, d(2026, 4, 1), d(2026, 5, 1))
        .await
        .unwrap();
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 1, 1),
        end: d(2026, 2, 1),
    }));

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 1),
            end: d(2026, 5, 1),
        }
    );
    assert_eq!(
        repo.settings(&payer).await.unwrap().period_anchor,
        Some((d(2026, 4, 1), d(2026, 5, 1)))
    );
    assert!(payments.period_requests().is_empty());
}

#[tokio::test]
async fn free_and_unlimited_payers_never_read_the_provider() {
    let free = user("free@x.com");
    let unlimited = user("unlimited@x.com");
    let entitlements = FakeEntitlements::default()
        .with(Entitlement::personal(free.clone(), PlanTier::Free))
        .with(Entitlement {
            unlimited: true,
            ..Entitlement::personal(unlimited.clone(), PlanTier::Premium)
        })
        .with_customer(&free, "cus_free")
        .with_customer(&unlimited, "cus_unlimited");
    let payments = FakePayments::default();
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 4, 10),
        end: d(2026, 5, 10),
    }));
    let svc = BillingServiceImpl::new(
        entitlements,
        FakeUsage::default(),
        FakeRepo::default(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    for payer in [free, unlimited] {
        let position = svc.position(&payer, apr_18_noon()).await.unwrap();
        assert_eq!(
            position.period,
            BillingPeriod {
                start: d(2026, 4, 1),
                end: d(2026, 5, 1),
            },
            "{payer}"
        );
    }
    assert!(payments.period_requests().is_empty());
}

#[tokio::test]
async fn payer_without_a_stripe_customer_never_reads_the_provider() {
    let payer = user("payer@x.com");
    let payments = FakePayments::default();
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 4, 10),
        end: d(2026, 5, 10),
    }));
    let svc = BillingServiceImpl::new(
        FakeEntitlements::default().with(Entitlement::personal(payer.clone(), PlanTier::Premium)),
        FakeUsage::default(),
        FakeRepo::default(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    let position = svc.position(&payer, apr_18_noon()).await.unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 1),
            end: d(2026, 5, 1),
        }
    );
    assert!(payments.period_requests().is_empty());
}

#[tokio::test]
async fn team_member_reads_the_owner_subscription_in_team_scope() {
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let team_id = Uuid::from_u128(7);
    let repo = FakeRepo::default();
    let payments = FakePayments::default();
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 4, 10),
        end: d(2026, 5, 10),
    }));
    let svc = BillingServiceImpl::new(
        FakeEntitlements::default()
            .with(premium_team(&owner, &member, team_id))
            .with_customer(&owner, "cus_owner"),
        FakeUsage::default(),
        repo.clone(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    let position = svc.position(&member, apr_18_noon()).await.unwrap();

    assert_eq!(
        position.period,
        BillingPeriod {
            start: d(2026, 4, 10),
            end: d(2026, 5, 10),
        }
    );
    assert_eq!(
        payments.period_requests(),
        vec![(
            "cus_owner".to_string(),
            SubscriptionScope::Team {
                team_id: Uuid::from_u128(7)
            }
        )]
    );
    assert_eq!(
        repo.period_writes(),
        vec![(
            "macro|owner@x.com".to_string(),
            d(2026, 4, 10),
            d(2026, 5, 10)
        )]
    );
}

#[tokio::test]
async fn release_uses_the_subscription_period() {
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let team_id = Uuid::from_u128(7);
    let repo = FakeRepo::default();
    let payments = FakePayments::default();
    payments.set_period(PeriodReply::Found(BillingPeriod {
        start: d(2026, 3, 20),
        end: d(2026, 4, 20),
    }));
    let svc = BillingServiceImpl::new(
        FakeEntitlements::default()
            .with(premium_team(&owner, &member, team_id))
            .with_customer(&owner, "cus_owner")
            .payer_for_team(team_id, owner.clone()),
        FakeUsage::default(),
        repo.clone(),
        payments,
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    svc.release_at(team_id, &member, apr_18_noon())
        .await
        .unwrap();

    assert_eq!(
        repo.releases(),
        vec![(
            "macro|owner@x.com".to_string(),
            d(2026, 3, 20),
            "macro|member@x.com".to_string()
        )]
    );
}

#[tokio::test]
async fn release_with_a_covering_anchor_never_reads_the_entitlement() {
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let team_id = Uuid::from_u128(7);
    let repo = FakeRepo::default();
    repo.set_period(&owner, d(2026, 4, 10), d(2026, 5, 10))
        .await
        .unwrap();
    let payments = FakePayments::default();
    let entitlements = FakeEntitlements::default()
        .with(premium_team(&owner, &member, team_id))
        .with_customer(&owner, "cus_owner")
        .payer_for_team(team_id, owner.clone());
    *entitlements.fail_entitlement.lock().unwrap() = true;
    let svc = BillingServiceImpl::new(
        entitlements,
        FakeUsage::default(),
        repo.clone(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    svc.release_at(team_id, &member, apr_18_noon())
        .await
        .unwrap();

    assert_eq!(
        repo.releases(),
        vec![(
            "macro|owner@x.com".to_string(),
            d(2026, 4, 10),
            "macro|member@x.com".to_string()
        )]
    );
    assert!(payments.period_requests().is_empty());
}

#[tokio::test]
async fn release_rolls_an_ended_anchor_when_the_entitlement_read_fails() {
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let team_id = Uuid::from_u128(7);
    let repo = FakeRepo::default();
    repo.set_period(&owner, d(2026, 1, 15), d(2026, 2, 15))
        .await
        .unwrap();
    let entitlements = FakeEntitlements::default()
        .with(premium_team(&owner, &member, team_id))
        .with_customer(&owner, "cus_owner")
        .payer_for_team(team_id, owner.clone());
    *entitlements.fail_entitlement.lock().unwrap() = true;
    let svc = BillingServiceImpl::new(
        entitlements,
        FakeUsage::default(),
        repo.clone(),
        FakePayments::default(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);

    svc.release_at(team_id, &member, apr_18_noon())
        .await
        .unwrap();

    assert_eq!(
        repo.releases(),
        vec![(
            "macro|owner@x.com".to_string(),
            d(2026, 4, 15),
            "macro|member@x.com".to_string()
        )]
    );
}

#[tokio::test]
async fn only_valid_transitions_are_recorded_in_the_original_period() {
    use crate::domain::plan_change::PlanChange;
    let (svc, repo, _, _, _, payer, _, current) = anchored_premium(1_500);
    let at = current.start + chrono::Duration::seconds(1);
    for (from, to) in [
        (PlanTier::Free, PlanTier::Free),
        (PlanTier::Premium, PlanTier::Free),
        (PlanTier::Max, PlanTier::Free),
        (PlanTier::Max, PlanTier::Premium),
        (PlanTier::Max, PlanTier::Max),
        (PlanTier::Premium, PlanTier::Premium),
    ] {
        BillingService::change_plan(
            &svc,
            &payer,
            PlanChange {
                from,
                to,
                at,
                period: current,
            },
        )
        .await
        .unwrap();
    }
    for at in [current.start - chrono::Duration::seconds(1), current.end] {
        BillingService::change_plan(
            &svc,
            &payer,
            PlanChange {
                from: PlanTier::Premium,
                to: PlanTier::Max,
                at,
                period: current,
            },
        )
        .await
        .unwrap();
    }
    assert_eq!(repo.state.lock().unwrap().usage_resets.len(), 3);
    repo.state.lock().unwrap().usage_resets.clear();
    for (from, to) in [
        (PlanTier::Free, PlanTier::Premium),
        (PlanTier::Free, PlanTier::Max),
        (PlanTier::Premium, PlanTier::Max),
    ] {
        BillingService::change_plan(
            &svc,
            &payer,
            PlanChange {
                from,
                to,
                at,
                period: current,
            },
        )
        .await
        .unwrap();
    }
    assert_eq!(
        repo.state.lock().unwrap().usage_resets,
        vec![(payer.to_string(), current.start, at); 3]
    );
}

#[test]
fn prior_overage_remains_covered_separately_from_the_reset_max_allowance() {
    let user = user("upgrade@x.com");
    let seats = [SeatAllowance {
        user: user.clone(),
        included_cents: 10_000,
    }];
    let usage = [SeatUsage {
        user,
        used_cents: 10_500,
        chargeable_cost_cents: Some(700),
    }];
    // An existing 200-cent settlement covers the old Pro overage; the next
    // settlement must still book the 500 cents newly incurred on Max.
    assert_eq!(chargeable_cost_cents(&seats, &usage), 700);
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn all_plan_upgrades_reset_the_real_snapshot_and_gate(pool: sqlx::PgPool) {
    for (from, to) in [
        (PlanTier::Free, PlanTier::Premium),
        (PlanTier::Free, PlanTier::Max),
        (PlanTier::Premium, PlanTier::Max),
    ] {
        assert_upgrade_resets_snapshot_and_gate(pool.clone(), from, to).await;
    }
}

async fn assert_upgrade_resets_snapshot_and_gate(pool: sqlx::PgPool, from: PlanTier, to: PlanTier) {
    use crate::domain::plan_change::PlanChange;
    use crate::outbound::{PgBillingRepo, PgUsageReader};
    use ai_usage::outbound::PgUsageRepo;
    use ai_usage::{
        AiFeature, CompletionUsage, ModelPricing, Price, Usage, UsageAmount, UsageRepo,
    };
    let payer = user(&format!("upgrade-{from:?}-{to:?}@x.com"));
    let ents = FakeEntitlements::default().with(Entitlement::personal(payer.clone(), from));
    let pricing = AiPricing::testing();
    let svc = BillingServiceImpl::new(
        ents.clone(),
        PgUsageReader::new(pool.clone()),
        PgBillingRepo::new(pool.clone(), pricing),
        FakePayments::default(),
        pricing,
    )
    .with_enforcement(AiUsageEnforcement::Enabled);
    // PostgreSQL stores timestamps at microsecond precision.
    let now = DateTime::from_timestamp_micros(Utc::now().timestamp_micros()).unwrap();
    let period = BillingPeriod {
        start: now - chrono::Duration::days(1),
        end: now + chrono::Duration::days(29),
    };
    svc.sync_period(&payer, period.start, period.end, None)
        .await
        .unwrap();
    let usage_repo = PgUsageRepo::new(pool.clone());
    let mut usage = CompletionUsage {
        feature: AiFeature::Chat,
        user: payer.clone(),
        entity: None,
        agent_api_key_id: None,
        agent_session_id: None,
        agent_user_id: None,
        routine: None,
        cost: Usage {
            amount: UsageAmount::Tokens {
                input: 1_000_000,
                output: 0,
                cache_read: 0,
                cache_write: 0,
            },
            model: "upgrade-test".into(),
            price: Some(Price {
                pricing: ModelPricing::Tokens {
                    input: 20.0,
                    output: 0.0,
                    cache_read: None,
                    cache_write: None,
                },
                total: 20.0,
            }),
            created_at: now - chrono::Duration::seconds(1),
        },
    };
    usage_repo.insert_usage(&usage, true).await.unwrap();
    // Usage writes use the database clock, so place this fixture explicitly.
    sqlx::query!("UPDATE ai_usage SET created_at = $2 WHERE id = (SELECT id FROM ai_usage WHERE user_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1)", payer.as_ref(), usage.cost.created_at)
        .execute(&pool).await.unwrap();
    assert_eq!(svc.snapshot(&payer).await.unwrap().used_cents, 2_000);
    assert!(matches!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Deny(_)
    ));
    ents.set(Entitlement::personal(payer.clone(), to));
    let change = PlanChange {
        from,
        to,
        at: now,
        period,
    };
    BillingService::change_plan(&svc, &payer, change)
        .await
        .unwrap();
    let snapshot = svc.snapshot(&payer).await.unwrap();
    assert_eq!(snapshot.used_cents, 0);
    assert_eq!(
        snapshot.included_cents,
        to.included_ai_cents_per_seat(pricing)
    );
    assert_eq!(
        (snapshot.period_start, snapshot.period_end),
        (period.start, period.end)
    );
    assert!(matches!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Allow
    ));
    usage.cost.created_at = now;
    usage.cost.price.as_mut().unwrap().total = 2.0;
    usage_repo.insert_usage(&usage, true).await.unwrap();
    // Usage writes use the database clock, so place this fixture explicitly.
    sqlx::query!("UPDATE ai_usage SET created_at = $2 WHERE id = (SELECT id FROM ai_usage WHERE user_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1)", payer.as_ref(), usage.cost.created_at)
        .execute(&pool).await.unwrap();
    BillingService::change_plan(&svc, &payer, change)
        .await
        .unwrap();
    assert_eq!(svc.snapshot(&payer).await.unwrap().used_cents, 200);
}

fn purchase_team(monthly_limit: Option<i64>) -> (Service, FakeRepo, FakePayments) {
    let owner = user("owner@x.com");
    let member = user("member@x.com");
    let repo = FakeRepo::default();
    repo.state
        .lock()
        .unwrap()
        .settings
        .auto_reload
        .monthly_limit_cents = monthly_limit;
    let payments = FakePayments::default();
    let svc = BillingServiceImpl::new(
        FakeEntitlements::default()
            .with(premium_team(&owner, &member, Uuid::from_u128(9)))
            .with_customer(&owner, "cus_owner"),
        FakeUsage::default(),
        repo.clone(),
        payments.clone(),
        AiPricing::testing(),
    )
    .with_billing(AiUsageBilling::Enabled);
    (svc, repo, payments)
}

#[tokio::test]
async fn a_payer_buys_credits_on_the_card_on_file() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");

    let purchase = svc.purchase_credits(&payer, 2_500).await.unwrap();

    assert_eq!(
        purchase,
        CreditPurchase {
            amount_cents: 2_500,
            status: CreditPurchaseStatus::Paid,
        }
    );
    assert_eq!(repo.state.lock().unwrap().balance, 2_500);
    let opened = payments.opened_reloads();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].customer_id, "cus_123");
    assert_eq!(opened[0].description, "Macro AI credits, $25.00");
    let reloads = repo.reloads();
    assert_eq!(reloads[0].kind, CreditReloadKind::Purchase);
    assert_eq!(reloads[0].status, CreditReloadStatus::Paid);
    assert_eq!(reloads[0].purchased_by.as_deref(), Some(payer.as_ref()));
}

#[tokio::test]
async fn a_purchase_without_a_card_on_file_asks_for_checkout_and_charges_nothing() {
    let (svc, repo, payments, _) = premium_service(0);
    payments.remove_card();
    let payer = user("payer@x.com");

    let purchase = svc.purchase_credits(&payer, 2_500).await.unwrap();

    assert_eq!(
        purchase,
        CreditPurchase {
            amount_cents: 2_500,
            status: CreditPurchaseStatus::PaymentMethodRequired,
        }
    );
    assert!(payments.opened_reloads().is_empty());
    assert!(payments.payments().is_empty());
    assert!(repo.reloads().is_empty());
    assert_eq!(repo.state.lock().unwrap().balance, 0);
}

#[tokio::test]
async fn a_card_that_needs_authentication_voids_the_invoice_for_checkout() {
    let (svc, repo, payments, _) = premium_service(0);
    payments.set_pay(PayOutcome::AuthenticationRequired);
    let payer = user("payer@x.com");

    let purchase = svc.purchase_credits(&payer, 2_500).await.unwrap();

    assert_eq!(
        purchase.status,
        CreditPurchaseStatus::AuthenticationRequired
    );
    let reloads = repo.reloads();
    assert_eq!(payments.voided(), vec![format!("in_{}", reloads[0].id)]);
    // Voided: neither retried nor counted against the monthly limit.
    assert_eq!(reloads[0].status, CreditReloadStatus::Failed);
    assert_eq!(reloads[0].invoice, None);
    assert_eq!(repo.state.lock().unwrap().balance, 0);
    assert!(!repo.state.lock().unwrap().auto_reload_suspended);
}

#[tokio::test]
async fn removing_the_card_after_a_decline_voids_the_open_invoice_before_checkout() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_pay(PayOutcome::Declined);
    let declined = svc.purchase_credits(&payer, 2_500).await.unwrap();
    assert_eq!(declined.status, CreditPurchaseStatus::Declined);
    let invoice = repo.reloads()[0].invoice.clone().unwrap();

    payments.remove_card();
    let purchase = svc.purchase_credits(&payer, 5_000).await.unwrap();

    assert_eq!(purchase.status, CreditPurchaseStatus::PaymentMethodRequired);
    assert_eq!(payments.voided(), vec![invoice]);
    let reloads = repo.reloads();
    assert_eq!(reloads.len(), 1);
    assert_eq!(reloads[0].invoice, None);
}

#[tokio::test]
async fn a_different_pack_voids_the_declined_invoice_instead_of_charging_it() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_pay(PayOutcome::Declined);
    svc.purchase_credits(&payer, 2_500).await.unwrap();
    let declined_invoice = repo.reloads()[0].invoice.clone().unwrap();

    payments.set_pay(PayOutcome::Paid);
    let purchase = svc.purchase_credits(&payer, 5_000).await.unwrap();

    assert_eq!(
        purchase,
        CreditPurchase {
            amount_cents: 5_000,
            status: CreditPurchaseStatus::Paid,
        }
    );
    assert_eq!(payments.voided(), vec![declined_invoice]);
    assert_eq!(repo.state.lock().unwrap().balance, 5_000);
    let reloads = repo.reloads();
    assert_eq!(reloads.len(), 2);
    assert_eq!(reloads[0].invoice, None);
    assert_eq!(reloads[1].status, CreditReloadStatus::Paid);
}

#[tokio::test]
async fn the_same_pack_retries_the_declined_invoice() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_pay(PayOutcome::Declined);
    svc.purchase_credits(&payer, 2_500).await.unwrap();

    payments.set_pay(PayOutcome::Paid);
    let purchase = svc.purchase_credits(&payer, 2_500).await.unwrap();

    assert_eq!(purchase.status, CreditPurchaseStatus::Paid);
    assert!(payments.voided().is_empty());
    assert_eq!(repo.reloads().len(), 1);
    assert_eq!(payments.opened_reloads().len(), 1);
    assert_eq!(repo.state.lock().unwrap().balance, 2_500);
}

#[tokio::test]
async fn a_declined_invoice_voided_in_stripe_is_replaced_by_a_fresh_purchase() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_pay(PayOutcome::Declined);
    svc.purchase_credits(&payer, 2_500).await.unwrap();

    // The retried invoice is void; the next reservation is new and paid.
    payments.set_pay(PayOutcome::Paid);
    payments.queue_pay(&[PayOutcome::Uncollectible]);
    let purchase = svc.purchase_credits(&payer, 2_500).await.unwrap();

    assert_eq!(purchase.status, CreditPurchaseStatus::Paid);
    let reloads = repo.reloads();
    assert_eq!(reloads.len(), 2);
    assert_eq!(reloads[0].status, CreditReloadStatus::Failed);
    assert_eq!(reloads[0].invoice, None);
    assert_eq!(reloads[1].status, CreditReloadStatus::Paid);
    assert_eq!(repo.state.lock().unwrap().balance, 2_500);
}

#[tokio::test]
async fn a_provider_error_is_an_error_not_a_decline() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_pay(PayOutcome::Error);

    assert!(matches!(
        svc.purchase_credits(&payer, 2_500).await,
        Err(BillingError::Payment(_))
    ));
    // The invoice stays on the row, so buying again retries it.
    let reloads = repo.reloads();
    assert_eq!(reloads[0].status, CreditReloadStatus::Failed);
    assert!(reloads[0].invoice.is_some());

    payments.set_pay(PayOutcome::Paid);
    let purchase = svc.purchase_credits(&payer, 2_500).await.unwrap();
    assert_eq!(purchase.status, CreditPurchaseStatus::Paid);
    assert_eq!(repo.reloads().len(), 1);
}

#[tokio::test]
async fn a_failed_void_after_3d_secure_leaves_the_invoice_retryable() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_pay(PayOutcome::AuthenticationRequired);
    payments.set_void(VoidOutcome::Error);

    assert!(svc.purchase_credits(&payer, 2_500).await.is_err());
    let reloads = repo.reloads();
    assert_eq!(reloads[0].status, CreditReloadStatus::Failed);
    assert!(reloads[0].invoice.is_some());

    // The next attempt retries the same invoice and voids it this time.
    payments.set_void(VoidOutcome::Voided);
    let purchase = svc.purchase_credits(&payer, 2_500).await.unwrap();
    assert_eq!(
        purchase.status,
        CreditPurchaseStatus::AuthenticationRequired
    );
    assert_eq!(repo.reloads().len(), 1);
    assert_eq!(repo.reloads()[0].invoice, None);
}

#[tokio::test]
async fn no_card_but_stripe_already_collected_the_declined_invoice_reports_paid() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_pay(PayOutcome::Declined);
    svc.purchase_credits(&payer, 2_500).await.unwrap();

    payments.remove_card();
    payments.set_void(VoidOutcome::AlreadyPaid);
    let purchase = svc.purchase_credits(&payer, 5_000).await.unwrap();

    assert_eq!(
        purchase,
        CreditPurchase {
            amount_cents: 2_500,
            status: CreditPurchaseStatus::Paid,
        }
    );
    assert_eq!(repo.state.lock().unwrap().balance, 2_500);
    assert_eq!(repo.reloads()[0].status, CreditReloadStatus::Paid);
    payments.restore_card();
}

#[tokio::test]
async fn a_paid_invoice_that_never_reached_its_row_is_booked_by_reload_id() {
    let (svc, repo, _, _) = premium_service(0);
    let payer = user("payer@x.com");
    // The collector died after Stripe finalized the invoice but before the
    // row recorded it.
    let PurchaseReservation::New(orphan) = repo
        .reserve_credit_purchase(&payer, &payer, 2_500, None, Utc::now())
        .await
        .unwrap()
    else {
        panic!("purchase reserved");
    };

    // A failure event never adopts the orphan.
    svc.mark_credit_reload_invoice("in_lost", Some(orphan.id), false)
        .await
        .unwrap();
    assert_eq!(repo.reloads()[0].invoice, None);

    svc.mark_credit_reload_invoice("in_lost", Some(orphan.id), true)
        .await
        .unwrap();
    let reloads = repo.reloads();
    assert_eq!(reloads[0].status, CreditReloadStatus::Paid);
    assert_eq!(reloads[0].invoice.as_deref(), Some("in_lost"));
    assert_eq!(repo.state.lock().unwrap().balance, 2_500);

    // A duplicate event books nothing twice.
    svc.mark_credit_reload_invoice("in_lost", Some(orphan.id), true)
        .await
        .unwrap();
    assert_eq!(repo.state.lock().unwrap().balance, 2_500);
}

#[tokio::test]
async fn a_team_member_without_a_team_card_on_file_reserves_nothing() {
    let (svc, repo, payments) = purchase_team(Some(5_000));
    payments.remove_card();

    let purchase = svc
        .purchase_credits(&user("member@x.com"), 2_500)
        .await
        .unwrap();

    assert_eq!(purchase.status, CreditPurchaseStatus::PaymentMethodRequired);
    assert!(repo.reloads().is_empty());
    assert!(payments.opened_reloads().is_empty());
}

#[tokio::test]
async fn purchases_need_a_paid_plan_and_an_offered_pack() {
    let (svc, _, _, _) = premium_service(0);
    let payer = user("payer@x.com");
    assert!(matches!(
        svc.purchase_credits(&payer, 1_234).await,
        Err(BillingError::InvalidCreditAmount)
    ));

    let free = user("free@x.com");
    let svc = BillingServiceImpl::new(
        FakeEntitlements::default().with(Entitlement::personal(free.clone(), PlanTier::Free)),
        FakeUsage::default(),
        FakeRepo::default(),
        FakePayments::default(),
        AiPricing::testing(),
    );
    assert!(matches!(
        svc.purchase_credits(&free, 2_500).await,
        Err(BillingError::FreePlan)
    ));
}

#[tokio::test]
async fn a_team_member_buys_on_the_team_card_within_the_plan_default_limit() {
    let (svc, repo, payments) = purchase_team(None);
    let member = user("member@x.com");

    // Premium's $200 default applies to members while the owner set no limit.
    svc.purchase_credits(&member, 10_000).await.unwrap();
    svc.purchase_credits(&member, 10_000).await.unwrap();
    assert!(matches!(
        svc.purchase_credits(&member, 2_500).await,
        Err(BillingError::CreditLimitExceeded { remaining_cents: 0 })
    ));

    assert_eq!(repo.state.lock().unwrap().balance, 20_000);
    assert!(
        payments
            .opened_reloads()
            .iter()
            .all(|request| request.customer_id == "cus_owner"
                && request.payer.as_ref() == user("owner@x.com").as_ref())
    );
    assert!(
        repo.reloads()
            .iter()
            .all(|reload| reload.purchased_by.as_deref() == Some(member.as_ref()))
    );

    // The owner set no limit, so their own purchases are not capped.
    svc.purchase_credits(&user("owner@x.com"), 10_000)
        .await
        .unwrap();
}

#[tokio::test]
async fn automatic_reloads_and_purchases_share_the_owners_monthly_limit() {
    let (svc, repo, _) = purchase_team(Some(5_000));
    let member = user("member@x.com");
    repo.state.lock().unwrap().reloads.push(FakeReload {
        id: macro_uuid::generate_uuid_v7(),
        amount_cents: 2_500,
        status: CreditReloadStatus::Paid,
        invoice: Some("in_auto".into()),
        created_at: Utc::now(),
        kind: CreditReloadKind::Automatic,
        purchased_by: None,
    });

    assert!(matches!(
        svc.purchase_credits(&member, 5_000).await,
        Err(BillingError::CreditLimitExceeded {
            remaining_cents: 2_500
        })
    ));
    svc.purchase_credits(&member, 2_500).await.unwrap();

    let snapshot = svc.snapshot(&member).await.unwrap();
    let limit = snapshot.credit_purchase.unwrap();
    assert_eq!(limit.monthly_limit_cents, Some(5_000));
    assert_eq!(limit.committed_cents, 5_000);
}

#[tokio::test]
async fn members_see_the_plan_default_limit_and_payers_their_own() {
    let (svc, _, _) = purchase_team(None);
    let member = svc.snapshot(&user("member@x.com")).await.unwrap();
    assert_eq!(
        member.credit_purchase.unwrap().monthly_limit_cents,
        Some(20_000)
    );
    let owner = svc.snapshot(&user("owner@x.com")).await.unwrap();
    assert_eq!(owner.credit_purchase.unwrap().monthly_limit_cents, None);
}

#[tokio::test]
async fn a_declined_purchase_retries_its_invoice_and_never_pauses_auto_reload() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_pay(PayOutcome::Declined);

    let declined = svc.purchase_credits(&payer, 2_500).await.unwrap();
    assert_eq!(declined.status, CreditPurchaseStatus::Declined);
    assert!(!repo.state.lock().unwrap().auto_reload_suspended);
    let invoice = repo.reloads()[0].invoice.clone().unwrap();

    // Stripe reports the failure too: still no effect on Auto-Reload.
    svc.mark_credit_reload_invoice(&invoice, None, false)
        .await
        .unwrap();
    assert!(!repo.state.lock().unwrap().auto_reload_suspended);

    // Buying the same pack again pays the open invoice instead of charging a
    // second time.
    payments.set_pay(PayOutcome::Paid);
    let retried = svc.purchase_credits(&payer, 2_500).await.unwrap();
    assert_eq!(
        retried,
        CreditPurchase {
            amount_cents: 2_500,
            status: CreditPurchaseStatus::Paid,
        }
    );
    assert_eq!(payments.opened_reloads().len(), 1);
    assert_eq!(repo.state.lock().unwrap().balance, 2_500);
}

#[tokio::test]
async fn automatic_reloads_never_pick_up_a_purchase() {
    let (svc, repo, payments, _) = premium_service(0);
    let payer = user("payer@x.com");
    payments.set_pay(PayOutcome::Declined);
    svc.purchase_credits(&payer, 2_500).await.unwrap();

    // Turning Auto-Reload on reserves its own reload rather than retrying
    // the declined purchase.
    payments.set_pay(PayOutcome::Paid);
    repo.set_balance(0);
    svc.update_auto_reload(&payer, true, thresholds(1_000, 10_000, None))
        .await
        .unwrap();
    let reloads = repo.reloads();
    assert_eq!(reloads.len(), 2);
    assert_eq!(reloads[0].kind, CreditReloadKind::Purchase);
    assert_eq!(reloads[0].status, CreditReloadStatus::Failed);
    assert_eq!(reloads[1].kind, CreditReloadKind::Automatic);
    assert_eq!(reloads[1].status, CreditReloadStatus::Paid);
}

/// Records every change the service announces.
#[derive(Clone, Default)]
struct RecordingPublisher(Arc<Mutex<Vec<UsageChange>>>);

#[async_trait::async_trait]
impl UsageChangePublisher for RecordingPublisher {
    async fn publish(&self, change: UsageChange) {
        self.0.lock().unwrap().push(change);
    }
}

impl RecordingPublisher {
    fn take(&self) -> Vec<UsageChange> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// A Premium payer's service, as `premium_service` builds one, announcing
/// into a recorder.
fn announcing(used_cents: i64) -> (Service, FakeRepo, RecordingPublisher) {
    let payer = announcing_payer();
    let ents = FakeEntitlements::default()
        .with(Entitlement::personal(payer.clone(), PlanTier::Premium))
        .with_customer(&payer, "cus_announcing");
    let usage = FakeUsage {
        cents: Arc::new(Mutex::new(used_cents)),
        entries: Default::default(),
    };
    let repo = FakeRepo::default();
    let changes = RecordingPublisher::default();
    let svc = BillingServiceImpl::new(
        ents,
        usage,
        repo.clone(),
        FakePayments::default(),
        AiPricing::testing(),
    )
    .with_enforcement(AiUsageEnforcement::Enabled)
    .with_billing(AiUsageBilling::Enabled)
    .with_change_publisher(Arc::new(changes.clone()));
    (svc, repo, changes)
}

fn announcing_payer() -> MacroUserIdStr<'static> {
    user("payer@example.com")
}

#[tokio::test]
async fn a_credit_purchase_announces_its_payer_once() {
    let (svc, _, changes) = announcing(2_600);
    let payer = announcing_payer();

    svc.apply_credit_purchase(&payer, 2_500, "cs_1")
        .await
        .unwrap();
    // The purchase, then the settlement that consumed its credits.
    assert_eq!(
        changes.take(),
        vec![
            UsageChange::Payer(payer.clone()),
            UsageChange::Payer(payer.clone())
        ]
    );

    // A webhook retry books nothing, so it announces nothing.
    svc.apply_credit_purchase(&payer, 2_500, "cs_1")
        .await
        .unwrap();
    assert_eq!(changes.take(), vec![]);
}

#[tokio::test]
async fn a_settlement_announces_only_when_it_books_something() {
    let (svc, repo, changes) = announcing(2_600);
    let payer = announcing_payer();

    // 600 cost cents over the allowance and no credits: nothing to book.
    svc.settle(&payer).await.unwrap();
    assert_eq!(changes.take(), vec![]);

    repo.state.lock().unwrap().balance = 5_000;
    svc.settle(&payer).await.unwrap();
    assert_eq!(changes.take(), vec![UsageChange::Payer(payer.clone())]);

    // Already covered: settling again books nothing.
    svc.settle(&payer).await.unwrap();
    assert_eq!(changes.take(), vec![]);
}

#[tokio::test]
async fn billing_settings_announce_the_payer() {
    let (svc, _, changes) = announcing(0);
    let payer = announcing_payer();

    svc.update_auto_reload(&payer, false, thresholds(1_000, 2_500, None))
        .await
        .unwrap();
    assert_eq!(changes.take(), vec![UsageChange::Payer(payer.clone())]);

    svc.update_overage(&payer, false, 0).await.unwrap();
    assert_eq!(changes.take(), vec![UsageChange::Payer(payer.clone())]);

    let start = Utc::now() - chrono::Duration::days(1);
    svc.sync_period(&payer, start, start + chrono::Duration::days(30), None)
        .await
        .unwrap();
    assert_eq!(changes.take(), vec![UsageChange::Payer(payer)]);
}
