//! A team subscription's terms: its period, interval and whether it is
//! trialing, read by callers outside seat accounting (whether a team may
//! buy a Macro computer).

use crate::domain::model::{CustomerError, SubscriptionTerms, TeamError};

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

/// Reads a team subscription's terms.
pub trait TeamSubscriptionTerms: Clone + Send + Sync + 'static {
    /// The team subscription's period end, interval and whether it is trialing.
    fn team_subscription_terms(
        &self,
        team_id: &uuid::Uuid,
    ) -> impl Future<Output = Result<SubscriptionTerms, TeamSubscriptionError>> + Send;
}
