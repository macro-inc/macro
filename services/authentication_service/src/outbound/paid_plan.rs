//! Macro computers are included with enterprise billing and paid team
//! subscriptions.

use teams_core::{
    model::{CustomerError, SubscriptionStatus},
    subscription_terms::{TeamBilling, TeamBillingStatus, TeamSubscriptionError},
};
use uuid::Uuid;
use {hosted_runtimes_core::ports::PaidPlan, hosted_runtimes_core::ports::PaidPlanError};

#[cfg(test)]
mod test;

/// [`PaidPlan`] backed by the team's billing status.
#[derive(Clone)]
pub struct TeamPaidPlan<Teams> {
    teams: Teams,
}

impl<Teams: TeamBilling> TeamPaidPlan<Teams> {
    pub fn new(teams: Teams) -> Self {
        Self { teams }
    }
}

impl<Teams: TeamBilling> PaidPlan for TeamPaidPlan<Teams> {
    #[tracing::instrument(name = "computer.paid_plan.check", skip(self), err)]
    async fn require_paid_plan(&self, team_id: Uuid) -> Result<(), PaidPlanError> {
        let status = self
            .teams
            .team_billing_status(&team_id)
            .await
            .map_err(paid_plan_error)?;
        match status {
            TeamBillingStatus::Enterprise
            | TeamBillingStatus::Subscription(SubscriptionStatus::Active) => Ok(()),
            TeamBillingStatus::Subscription(SubscriptionStatus::Trialing) => {
                Err(PaidPlanError::TeamOnTrial)
            }
            TeamBillingStatus::Subscription(SubscriptionStatus::Inactive) => {
                Err(PaidPlanError::NoSubscription)
            }
        }
    }
}

fn paid_plan_error(error: TeamSubscriptionError) -> PaidPlanError {
    match error {
        TeamSubscriptionError::NoSubscription
        | TeamSubscriptionError::Customer(CustomerError::SubscriptionNotActive) => {
            PaidPlanError::NoSubscription
        }
        error => PaidPlanError::Provider(rootcause::Report::new(error).into_dynamic()),
    }
}
