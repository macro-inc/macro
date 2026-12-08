//! Team billing status for callers outside seat accounting, such as computer
//! purchase eligibility.

use crate::model::{CustomerError, SubscriptionStatus, TeamError};

/// How a team is billed.
pub enum TeamBillingStatus {
    /// The team is billed out of band.
    Enterprise,
    /// The status of the team's linked subscription.
    Subscription(SubscriptionStatus),
}

/// Errors from reading a team's billing status.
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

/// Reads a team's billing status.
pub trait TeamBilling: Clone + Send + Sync + 'static {
    /// Enterprise billing or the status of the team's subscription.
    fn team_billing_status(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<TeamBillingStatus, TeamSubscriptionError>> + Send;
}
