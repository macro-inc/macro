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
pub use service::{BillingServiceImpl, RECONCILED_CLOSED_PERIODS};
pub use sweep::{RECONCILIATION_LOOKBACK, SettlementSweep, SweepReport};
