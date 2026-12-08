#![deny(missing_docs)]
//! AI cost models, policy, ports, and services without direct I/O.
//!
//! [`ports`] defines usage contracts; [`service`] computes costs from model ids,
//! token counts, audio duration, or provider credits. Postgres storage and HTTP
//! routes live in the sibling `ai_usage_outbound` and `ai_usage_inbound` crates.
//!
//! The agent crate records usage through the [`UsageRecorder`] port; analytics
//! recording is best-effort and never fails the originating call. Activated
//! billable traffic additionally requires the awaited, object-safe
//! [`FinancialUsage`] capability. [`financial`] defines immutable provider evidence,
//! exact public usage/customer money, and fail-closed capability selection.

pub mod call_diagnostics;
pub mod counting;
pub mod financial;
pub mod financial_service;
pub mod ports;
pub mod service;
pub mod tracking;
pub mod usage_change;
pub use usage_change::UsageChange;

pub use call_diagnostics::{
    CallDiagnostics, DerivedCacheMiss, PromptCacheDiagnosis, PromptCacheOutcome, ProviderCacheMiss,
    ServiceTier,
};
pub use counting::{AiUsageEnforcement, NON_BILLABLE_AI_FEATURES, is_billable_feature};
pub use ports::{
    AiFeature, CompletionUsage, DEFAULT_LEDGER_LIMIT, FeatureUsage, FinancialFuture,
    FinancialRateResolver, FinancialUsage, InvocationFunding, LEDGER_MAX_CREATED_AT,
    LEDGER_MIN_CREATED_AT, MAX_LEDGER_LIMIT, ModelPricing, NoOpUsageRecorder, Price, Result,
    RoutineUsage, SYSTEM_USER_ID, Usage, UsageAmount, UsageApiParams, UsageContext,
    UsageEntityType, UsageError, UsageEvent, UsageLedgerCursor, UsageLedgerEntry, UsageLedgerPage,
    UsageLedgerParams, UsageRecorder, UsageRepo, UsageService, UsageSummary,
    is_valid_ledger_timestamp, normalize_model_id,
};
pub use service::UsageServiceImpl;

mod recorders;
pub use financial_service::{
    CacheWritePolicy, CounterSemantics, FinancialRateCatalog, FinancialUsageRepo,
    FinancialUsageService, PreparedInvocation, RatePublication,
};
pub use recorders::{RequestAttribution, for_agent_session, for_requests, with_tracking};
pub use tracking::{TrackedInvocation, UsageTracking, UsageTrackingRepo, UsageTrackingService};
