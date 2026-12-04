//! Shared, snapshot-based admission for user-owned AI work. This is not a reservation.

use super::{AllowanceDecision, BillingService, DenyReason, PlanTier};
use ai_usage::{AiFeature, AiUsageEnforcement};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use std::{future::Future, pin::Pin, sync::Arc};

#[cfg(test)]
mod test;

/// Public admission failure. Internal billing diagnostics are logged, never carried here.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, thiserror::Error,
)]
#[serde(rename_all = "snake_case")]
pub enum AiAdmissionError {
    /// The user's allowance policy refuses new work.
    #[error("{}", .0.message())]
    Denied(DenyReason),
    /// Billing could not validate the request. Retry later without starting AI work.
    #[error("AI usage validation is temporarily unavailable. Please try again.")]
    Unavailable,
}

impl AiAdmissionError {
    /// Stable public failure code, also suitable for tools and queued commands.
    pub fn code(self) -> &'static str {
        match self {
            Self::Denied(reason) => reason.code(),
            Self::Unavailable => "ai_billing_unavailable",
        }
    }

    /// Whether a bounded retry may succeed without a billing-policy change.
    pub fn is_retryable(self) -> bool {
        matches!(self, Self::Unavailable)
    }
}

/// Object-safe future returned by the shared admission port.
pub type AdmissionFuture<'a> =
    Pin<Box<dyn Future<Output = Result<(), AiAdmissionError>> + Send + 'a>>;

/// Admission for a trusted originating user and a server-selected feature.
/// Call after authorization, before provider calls or AI-related durable state.
/// Never substitute the system identity for an unknown or missing caller.
pub trait AiAdmissionService: Send + Sync + 'static {
    /// Validate new AI work. Denial and validation failure both prevent execution.
    fn admit<'a>(&'a self, user: &'a MacroUserIdStr<'_>, feature: AiFeature)
    -> AdmissionFuture<'a>;
}

/// Where a user stands for new AI work, read without admitting any: what
/// [`AiAdmissionService::admit`] would answer now, and what it is decided on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiStanding {
    /// Why new work would be refused; none when it would be admitted.
    pub refused: Option<DenyReason>,
    /// The metered facts it was decided on; none when the work isn't counted
    /// (enforcement off, or an exempt feature or user).
    pub metered: Option<MeteredStanding>,
}

/// The facts a counted user's standing is decided on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeteredStanding {
    /// The plan.
    pub tier: PlanTier,
    /// The start of the user's billing period.
    pub period_start: DateTime<Utc>,
    /// Cost cents of usage the user may still consume
    /// ([`super::UsageSnapshot::remaining_cents`]); none when unlimited
    /// (enterprise), where nothing bounds it.
    pub remaining_cents: Option<i64>,
}

/// Object-safe future returned by [`AiStandingReader::standing`].
pub type StandingFuture<'a> =
    Pin<Box<dyn Future<Output = Result<AiStanding, AiAdmissionError>> + Send + 'a>>;

/// A user's standing for new AI work, for a host that must notice when a
/// refused user can spend again. Answers as admission would for `feature`.
pub trait AiStandingReader: Send + Sync + 'static {
    /// The standing now; fails only as [`AiAdmissionError::Unavailable`].
    fn standing<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
        feature: AiFeature,
    ) -> StandingFuture<'a>;
}

/// Explicitly disabled admission for source-compatible constructors and tests.
/// Production composition must inject configured admission instead.
#[derive(Debug, Clone, Copy, Default)]
pub struct DisabledAiAdmissionService;

impl AiAdmissionService for DisabledAiAdmissionService {
    fn admit<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'_>,
        _feature: AiFeature,
    ) -> AdmissionFuture<'a> {
        Box::pin(async { Ok(()) })
    }
}

/// Shared policy gate around an existing billing service; never requests settlement.
pub struct BillingAdmissionService<B> {
    billing: Arc<B>,
    enforcement: AiUsageEnforcement,
}

impl<B: BillingService> BillingAdmissionService<B> {
    /// Wrap billing configured with the same enforcement policy. Existing billing
    /// instances can be shared with summaries and usage recorders via `Arc`.
    pub fn new(billing: Arc<B>, enforcement: AiUsageEnforcement) -> Self {
        Self {
            billing,
            enforcement,
        }
    }
}

impl<B: BillingService> AiAdmissionService for BillingAdmissionService<B> {
    fn admit<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
        feature: AiFeature,
    ) -> AdmissionFuture<'a> {
        // Use exactly the counting policy, before touching any billing port.
        if !self.enforcement.should_count(user, feature) {
            return Box::pin(async { Ok(()) });
        }
        Box::pin(async move {
            match self.billing.check_allowance(user).await {
                Ok(AllowanceDecision::Allow) => Ok(()),
                Ok(AllowanceDecision::Deny(reason)) => Err(AiAdmissionError::Denied(reason)),
                Err(error) => {
                    tracing::error!(error = ?error, "AI admission validation failed");
                    Err(AiAdmissionError::Unavailable)
                }
            }
        })
    }
}

impl<B: BillingService> AiStandingReader for BillingAdmissionService<B> {
    fn standing<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
        feature: AiFeature,
    ) -> StandingFuture<'a> {
        // Uncounted work is always admitted, as `admit` answers.
        if !self.enforcement.should_count(user, feature) {
            return Box::pin(async {
                Ok(AiStanding {
                    refused: None,
                    metered: None,
                })
            });
        }
        Box::pin(async move {
            // Read as `check_allowance` reads, without the summary's facts.
            match self.billing.allowance_position(user).await {
                Ok(position) => Ok(AiStanding {
                    refused: match position.decision {
                        AllowanceDecision::Allow => None,
                        AllowanceDecision::Deny(reason) => Some(reason),
                    },
                    metered: Some(MeteredStanding {
                        tier: position.tier,
                        period_start: position.period_start,
                        remaining_cents: (!position.unlimited).then_some(position.remaining_cents),
                    }),
                }),
                Err(error) => {
                    tracing::error!(error = ?error, "AI standing read failed");
                    Err(AiAdmissionError::Unavailable)
                }
            }
        })
    }
}
