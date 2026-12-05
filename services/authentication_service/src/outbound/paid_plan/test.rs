use super::*;
use {teams_core::model::BillingCadence, teams_core::model::SubscriptionTerms};

/// A team whose subscription read answers with `answer`.
#[derive(Clone)]
struct Team {
    answer: fn() -> Result<SubscriptionTerms, TeamSubscriptionError>,
}

impl TeamSubscriptionTerms for Team {
    async fn team_subscription_terms(
        &self,
        _: &Uuid,
    ) -> Result<SubscriptionTerms, TeamSubscriptionError> {
        (self.answer)()
    }
}

fn terms(trialing: bool) -> SubscriptionTerms {
    SubscriptionTerms {
        current_period_end: chrono::Utc::now(),
        interval: BillingCadence::Month,
        currency: "usd".to_owned(),
        trialing,
    }
}

async fn check(
    answer: fn() -> Result<SubscriptionTerms, TeamSubscriptionError>,
) -> Result<(), PaidPlanError> {
    TeamPaidPlan::new(Team { answer })
        .require_paid_plan(Uuid::nil())
        .await
}

#[tokio::test]
async fn a_paying_team_may_get_a_computer() {
    assert!(check(|| Ok(terms(false))).await.is_ok());
}

#[tokio::test]
async fn a_team_on_a_trial_is_refused() {
    assert!(matches!(
        check(|| Ok(terms(true))).await,
        Err(PaidPlanError::TeamOnTrial)
    ));
}

#[tokio::test]
async fn a_team_without_an_active_subscription_is_refused() {
    assert!(matches!(
        check(|| Err(TeamSubscriptionError::NoSubscription)).await,
        Err(PaidPlanError::NoSubscription)
    ));
    assert!(matches!(
        check(|| Err(TeamSubscriptionError::Customer(
            CustomerError::SubscriptionNotActive
        )))
        .await,
        Err(PaidPlanError::NoSubscription)
    ));
}

#[tokio::test]
async fn an_unreadable_plan_is_a_provider_failure() {
    assert!(matches!(
        check(|| Err(TeamSubscriptionError::Customer(
            CustomerError::NoMatchingLineItem
        )))
        .await,
        Err(PaidPlanError::Provider(_))
    ));
}
