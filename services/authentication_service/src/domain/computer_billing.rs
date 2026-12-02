//! Macro computers billed as items on the team subscription: their prices,
//! and the port that keeps purchased computers in step with what Stripe bills.

use hosted_runtimes::domain::models::BillingInterval;

/// The Stripe prices a computer is billed at, one per billing interval;
/// `None` when not sold at it. Not seat plans: seat accounting ignores these
/// prices. Computers bought at an earlier size keep the price saved on them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputerPrices {
    pub monthly: Option<stripe::PriceId>,
    pub yearly: Option<stripe::PriceId>,
}

impl ComputerPrices {
    /// Whether this deployment has no computer billing prices configured.
    pub fn is_empty(&self) -> bool {
        self.monthly.is_none() && self.yearly.is_none()
    }

    /// The price a computer bills at on an `interval` subscription.
    pub fn price_id(&self, interval: BillingInterval) -> Option<&stripe::PriceId> {
        match interval {
            BillingInterval::Month => self.monthly.as_ref(),
            BillingInterval::Year => self.yearly.as_ref(),
        }
    }
}

/// Receives every team subscription snapshot the Stripe inbox applies, in
/// order. It only reports; `hosted_runtimes` decides what the
/// snapshot means for each computer (items matched by computer id).
// Object-safe: the Stripe inbox consumers hold it as `Arc<dyn ComputerBillingObserver>`.
#[async_trait::async_trait]
pub trait ComputerBillingObserver: Send + Sync {
    async fn subscription_observed(
        &self,
        team_id: uuid::Uuid,
        observed: hosted_runtimes::domain::service::SubscriptionObserved,
    ) -> Result<(), rootcause::Report>;
}

/// Releases a team's computers ahead of its deletion.
#[async_trait::async_trait]
pub trait TeamComputers: Send + Sync {
    async fn release_team(&self, team_id: uuid::Uuid) -> Result<(), rootcause::Report>;
}

#[async_trait::async_trait]
impl<Repo, Time> TeamComputers for hosted_runtimes::domain::service::TeamComputerRelease<Repo, Time>
where
    Repo: hosted_runtimes::domain::ports::ComputerRepo,
    Time: hosted_runtimes::domain::service::Clock,
{
    async fn release_team(&self, team_id: uuid::Uuid) -> Result<(), rootcause::Report> {
        hosted_runtimes::domain::service::TeamComputerRelease::release_team(self, team_id)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())
    }
}

#[cfg(test)]
mod test;
