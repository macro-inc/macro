#![deny(missing_docs)]
//! Facade over the split `ai_usage` crates, kept so imports such as
//! `ai_usage::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `ai_usage_core`: the domain: models, ports and services. No I/O.
//! - `ai_usage_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `ai_usage_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

//!
//! AI cost logging — a robust log of AI usage with a flexible admin query API.
//!
//! The crate follows the hexagonal layout used elsewhere in this workspace:
//! - [`domain`] holds the cost model, ports, and the service that computes
//!   cost from a model id and token counts, audio duration, or provider credits.
//! - [`outbound`] holds the Postgres storage adapter.
//! - [`inbound`] holds the axum router mounted in the document cognition
//!   service (DCS).
//!
//! The agent crate records usage through the [`UsageRecorder`](domain::UsageRecorder)
//! port; analytics recording is best-effort and never fails the originating call.
//! Activated billable traffic additionally requires the awaited, object-safe
//! [`FinancialUsage`] capability. [`financial`] defines immutable provider evidence,
//! exact public usage/customer money, and fail-closed capability selection.

/// The domain: models, ports and services. No I/O (`ai_usage_core`).
pub use ai_usage_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`ai_usage_inbound`).
pub use ai_usage_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`ai_usage_outbound`).
pub use ai_usage_outbound as outbound;

pub use domain::counting::{AiUsageEnforcement, NON_BILLABLE_AI_FEATURES, is_billable_feature};

pub use domain::financial;

pub use domain::financial_service::{
    CacheWritePolicy, CounterSemantics, FinancialRateCatalog, FinancialUsageRepo,
    FinancialUsageService, PreparedInvocation, RatePublication,
};

pub use domain::tracking::{
    TrackedInvocation, UsageTracking, UsageTrackingRepo, UsageTrackingService,
};

pub use domain::{
    AiFeature, CompletionUsage, FeatureUsage, FinancialFuture, FinancialRateResolver,
    FinancialUsage, InvocationFunding, ModelPricing, NoOpUsageRecorder, Price, SYSTEM_USER_ID,
    Usage, UsageAmount, UsageApiParams, UsageContext, UsageEvent, UsageRecorder, UsageRepo,
    UsageService, UsageSummary, normalize_model_id,
};

pub use ai_usage_core::{for_agent_session, with_tracking};
