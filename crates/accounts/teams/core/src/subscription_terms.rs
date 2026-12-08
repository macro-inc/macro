//! Team billing terms for callers outside seat accounting, such as computer
//! purchase eligibility.

use crate::model::{CustomerError, SubscriptionTerms, TeamError};

/// How a team is billed.
pub enum TeamBillingTerms {
    /// The team is billed out of band.
    Enterprise,
    /// The team's active or trialing subscription.
    Subscription(SubscriptionTerms),
}

/// Errors from reading a team subscription's terms.
#[derive(Debug, thiserror::Error)]
pub enum TeamSubscriptionError {
    /// The team has no subscription.
    #[error("the team has no subscription")]
    NoSubscription,
    /// Reading the team failed.
    #[error(transparent)]
    Team(#[from] TeamError),
    /// The billing provider refused or failed the read.
    #[error(transparent)]
    Customer(#[from] CustomerError),
}

/// Reads a team's billing terms.
pub trait TeamBilling: Clone + Send + Sync + 'static {
    /// Enterprise billing or the terms of the team's subscription.
    fn team_billing_terms(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<TeamBillingTerms, TeamSubscriptionError>> + Send;
}
