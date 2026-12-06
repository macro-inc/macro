//! Who may get a Macro computer: computers are free, but only for teams on a
//! paid plan. The plan is the team subscription's, read through `teams`.

use uuid::Uuid;
use {hosted_runtimes_core::ports::PaidPlan, hosted_runtimes_core::ports::PaidPlanError};
use {
    teams_core::model::CustomerError, teams_core::subscription_terms::TeamSubscriptionError,
    teams_core::subscription_terms::TeamSubscriptionTerms,
};

#[cfg(test)]
mod test;

/// [`PaidPlan`] over the team subscription: a team needs one, and not on a
/// trial.
#[derive(Clone)]
pub struct TeamPaidPlan<Teams> {
    teams: Teams,
}

impl<Teams: TeamSubscriptionTerms> TeamPaidPlan<Teams> {
    pub fn new(teams: Teams) -> Self {
        Self { teams }
    }
}

impl<Teams: TeamSubscriptionTerms> PaidPlan for TeamPaidPlan<Teams> {
    #[tracing::instrument(name = "computer.paid_plan.check", skip(self), err)]
    async fn require_paid_plan(&self, team_id: Uuid) -> Result<(), PaidPlanError> {
        let terms = self
            .teams
            .team_subscription_terms(&team_id)
            .await
            .map_err(paid_plan_error)?;
        if terms.trialing {
            return Err(PaidPlanError::TeamOnTrial);
        }
        Ok(())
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
