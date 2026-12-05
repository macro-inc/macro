//! Shared, snapshot-based admission for user-owned AI work. This is not a reservation.

use super::{AllowanceDecision, BillingService, DenyReason, PlanTier};
use ai_usage_core::{AiFeature, AiUsageEnforcement};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use std::{future::Future, pin::Pin, sync::Arc};

#[cfg(test)]
mod test;

pub use ai_admission::{
    AdmissionFuture, AiAdmissionError, AiAdmissionService, DisabledAiAdmissionService,
};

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
