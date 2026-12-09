use super::*;

/// A team whose billing status read returns `answer`.
#[derive(Clone)]
struct Team {
    answer: fn() -> Result<TeamBillingStatus, TeamSubscriptionError>,
}

impl TeamBilling for Team {
    async fn team_billing_status(
        &self,
        _: &Uuid,
    ) -> Result<TeamBillingStatus, TeamSubscriptionError> {
        (self.answer)()
    }
}

async fn check(
    answer: fn() -> Result<TeamBillingStatus, TeamSubscriptionError>,
) -> Result<(), PaidPlanError> {
    TeamPaidPlan::new(Team { answer })
        .require_paid_plan(Uuid::nil())
        .await
}

#[tokio::test]
async fn an_enterprise_team_may_get_a_computer_without_a_subscription() {
    assert!(check(|| Ok(TeamBillingStatus::Enterprise)).await.is_ok());
}

#[tokio::test]
async fn a_paying_team_may_get_a_computer() {
    assert!(
        check(|| Ok(TeamBillingStatus::Subscription(SubscriptionStatus::Active)))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_team_on_a_trial_is_refused() {
    assert!(matches!(
        check(|| Ok(TeamBillingStatus::Subscription(
            SubscriptionStatus::Trialing
        )))
        .await,
        Err(PaidPlanError::TeamOnTrial)
    ));
}

#[tokio::test]
async fn a_team_without_an_active_subscription_is_refused() {
    assert!(matches!(
        check(|| Ok(TeamBillingStatus::Subscription(
            SubscriptionStatus::Inactive
        )))
        .await,
        Err(PaidPlanError::NoSubscription)
    ));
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
