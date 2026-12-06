#![deny(missing_docs)]
//! AI billing — plan allowances, prepaid credits, and post-paid overage.
//!
//! # The pricing model
//!
//! Every seat includes a monthly AI allowance measured **at cost**: the
//! provider's public price for what was consumed. Each plan has its own
//! allowance. Paid usage past the allowance is covered, in order, by prepaid
//! credits (bought in one-off Stripe Checkout payments) and then by opt-in
//! overage, billed to the payer's Stripe customer in chunks. Both are priced
//! at cost plus a small markup. The free plan is a hard cap: once its
//! allowance is used, only an upgrade (or the next calendar month) helps.
//!
//! ```text
//! free cap  = AI_USAGE_FREE_INCLUDED_ALLOWANCE_CENTS  (provider cost per user per month)
//! premium   = AI_USAGE_INCLUDED_ALLOWANCE_CENTS       (provider cost per seat per period)
//! max       = AI_USAGE_MAX_INCLUDED_ALLOWANCE_CENTS   (provider cost per seat per period)
//! extra     = cost x (100 + AI_USAGE_OVERAGE_MARKUP_PERCENT) / 100
//! ```
//!
//! None of the numbers live in code. All are mandatory Doppler values that
//! every host loads at startup (`ai_billing_outbound::config`) into one [`AiPricing`] and injects
//! into each billing component it composes ([`pricing`]). Change them
//! in Doppler and redeploy. Usage and allowances are **cost cents**; credits,
//! charges, caps and packs are **customer cents**. The conversions on
//! [`AiPricing`] are the only place the two units meet.
//!
//! # Layout
//!
//! - `ai_billing_core` — plan catalog, the configured pricing, the settlement ledger
//!   (pure), ports, the service, and the reconciliation sweep that settles
//!   whoever nobody asked to settle.
//! - `ai_billing_outbound` — Postgres repos over `ai_usage` and the billing tables, the
//!   Stripe gateway, the roles + teams entitlement resolver, the sweep's
//!   candidate finder, and the recorder wrapper that triggers settlement after
//!   usage lands.
//! - `ai_billing_inbound` — the axum router (summary, overage settings, credit
//!   checkout, internal settle) and the scheduled sweep worker.
//! - `ai_billing_outbound::composition` — how a host that does not own Stripe composes admission
//!   and the settling recorder.
//! - `ai_billing_outbound::config` — startup configuration: the mandatory pricing values and the
//!   `ENABLE_AI_USAGE_BILLING` loader, the default-off policy that gates
//!   settlement in every environment.
//!
//! The *payer* is the account that owns credits, overage settings, and the
//! Stripe customer: the personal subscriber, or the team owner for members
//! whose paid access comes through a team subscription. Each team seat uses
//! only its own plan allowance; credits and overage are shared by the payer.
//!
//! Domain layer: plans and the configured pricing, the settlement ledger, ports,
//! the billing service, and the reconciliation sweep.

pub mod admission;
pub mod credit_grant;
pub mod financial;
pub mod invite_reward;
pub mod ledger;
pub mod models;
pub mod period;
pub mod plan_change;
pub mod policy;
pub mod ports;
pub mod pricing;
pub mod realtime;
pub mod service;
pub mod sweep;
pub mod team_seats;

pub use admission::{
    AdmissionFuture, AiAdmissionError, AiAdmissionService, AiStanding, AiStandingReader,
    BillingAdmissionService, DisabledAiAdmissionService, MeteredStanding, StandingFuture,
};
pub use credit_grant::{CreditGrant, CreditGrantRepo, CreditGrantService, GrantTarget};
pub use invite_reward::{
    FreeAllowanceBonusRepo, InviteReward, InviteRewardService, RewardOutcome,
    capped_free_bonus_cents,
};
pub use ledger::{
    ReloadState, SettlementPlan, SettlementPolicy, SettlementState, plan_reload, plan_settlement,
};
pub use models::{
    AUTO_RELOAD_DEFAULT_MINIMUM_CENTS, AUTO_RELOAD_DEFAULT_TARGET_CENTS,
    AUTO_RELOAD_TARGET_MAX_CENTS, AiUsageBilling, AllowanceDecision, AllowancePosition,
    AllowanceStore, AutoReloadSnapshot, AutoReloadThresholds, BillingError, BillingPeriod,
    BillingSettings, CREDIT_PACKS_CENTS, CreditPurchase, CreditPurchaseSnapshot,
    CreditPurchaseStatus, CreditReloadKind, CreditReloadStatus, DailyUsageCost, DenyReason,
    Entitlement, MIN_STRIPE_CHARGE_CENTS, OVERAGE_CHARGE_THRESHOLD_CENTS, OVERAGE_LIMIT_MAX_CENTS,
    OVERAGE_LIMIT_MIN_CENTS, OpenPeriodStart, OverageChargeStatus, PayerScope, PeriodAllowance,
    PeriodLedger, PlanTier, Result, SeatAllowance, SeatGeneration, SeatUsage, SubscriptionScope,
    UsagePolicy, UsageSnapshot, UserPlan,
};
pub use ports::{
    BillingRepo, BillingService, CreditCheckoutRequest, CreditReloadRequest, DailyUsageCostReader,
    EntitlementSource, InvoicePayment, InvoiceVoid, OverageChargeRequest, PaymentGateway,
    PendingCharge, PendingReload, PurchaseReservation, ResolvedReload, SettlementCandidates,
    SettlementOutcome, SettlementTrigger, UsageReader,
};
pub use pricing::{
    AiPricing, FALLBACK_TOKEN_PRICES, IncludedAllowanceCents, OverageMarkupPercent, PlanAllowances,
    PricingError, TokenPrices, cost_cents,
};
pub use realtime::{
    AiUsagePush, AiUsageRealtimeService, AiUsageStream, AiUsageSubscriptionService,
    NoOpUsageChangePublisher, ReceivedUsageChange, SharedUsageInvalidator, SharedUsageReads,
    UsageChange, UsageChangePublisher, UsageChangeSource, UsageSnapshotReader,
};
pub use service::{BillingServiceImpl, RECONCILED_CLOSED_PERIODS, SeatPlanTransition};
pub use sweep::{RECONCILIATION_LOOKBACK, SettlementSweep, SweepReport};
pub use team_seats::{BillingTeam, TeamSeat, TeamSeats};

#[cfg(test)]
extern crate self as ai_billing_core;
#[cfg(test)]
#[path = "../../tests/support/service_fakes.rs"]
mod service_fakes;
