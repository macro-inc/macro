use authentication_service_rpc::api::{StripeCustomerId, SubscriptionPeriod, SubscriptionScope};
use authentication_service_rpc::{AiBilling, ErrorCode};
use uuid::Uuid;

use super::*;
use crate::rpc::fakes::{self, LINKED_USER, user};

fn settle_error(error: BillingError) -> Option<ErrorCode> {
    let (rpc, fakes) = fakes::rpc(fakes::unreachable_fusionauth(), true);
    *fakes.billing.error.lock().unwrap() = Some(error);
    futures::executor::block_on(rpc.settle(user(LINKED_USER)))
        .err()
        .map(|error| error.code)
}

#[tokio::test]
async fn settling_settles_the_users_payer() {
    let (rpc, fakes) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    rpc.settle(user(LINKED_USER)).await.unwrap();

    assert_eq!(*fakes.billing.settled.lock().unwrap(), [LINKED_USER]);
}

#[test]
fn a_declined_card_or_a_payer_without_stripe_is_not_the_callers_error() {
    assert_eq!(
        settle_error(BillingError::Payment(anyhow::anyhow!("card declined"))),
        None
    );
    assert_eq!(settle_error(BillingError::NoStripeCustomer), None);
}

#[test]
fn other_settlement_failures_keep_the_rest_status_table() {
    assert_eq!(
        settle_error(BillingError::NotPayer),
        Some(ErrorCode::Forbidden)
    );
    assert_eq!(
        settle_error(BillingError::FreePlan),
        Some(ErrorCode::Forbidden)
    );
    assert_eq!(
        settle_error(BillingError::InvalidCreditAmount),
        Some(ErrorCode::InvalidRequest)
    );
    assert_eq!(
        settle_error(BillingError::PurchaseInProgress),
        Some(ErrorCode::Conflict)
    );
    assert_eq!(
        settle_error(BillingError::CreditGrantPayerMismatch),
        Some(ErrorCode::Conflict)
    );
    assert_eq!(
        settle_error(BillingError::Storage(anyhow::anyhow!("db down"))),
        Some(ErrorCode::Internal)
    );
}

#[test]
fn a_stripe_timeout_is_unavailable() {
    let error = billing_error(BillingError::Payment(stripe::StripeError::Timeout.into()));
    assert_eq!(error.code, ErrorCode::Unavailable);
}

#[test]
fn an_internal_failure_does_not_reach_the_caller_in_detail() {
    let error = billing_error(BillingError::Storage(anyhow::anyhow!("secret detail")));

    assert_eq!(error.message, "internal error");
}

#[tokio::test]
async fn a_subscription_period_is_read_in_the_scope_asked() {
    let (rpc, fakes) = fakes::rpc(fakes::unreachable_fusionauth(), true);
    let customer = StripeCustomerId::try_new("cus_1").unwrap();
    let team_id = Uuid::now_v7();

    let personal = rpc
        .subscription_period(customer.clone(), SubscriptionScope::Personal)
        .await
        .unwrap();
    let team = rpc
        .subscription_period(customer, SubscriptionScope::Team { team_id })
        .await
        .unwrap();

    let expected = fakes::period();
    assert_eq!(
        personal,
        Some(SubscriptionPeriod {
            start: expected.start,
            end: expected.end,
        })
    );
    assert_eq!(team, None);
    assert_eq!(
        *fakes.payments.asked.lock().unwrap(),
        [
            (
                "cus_1".to_owned(),
                ai_billing_core::SubscriptionScope::Personal
            ),
            (
                "cus_1".to_owned(),
                ai_billing_core::SubscriptionScope::Team { team_id }
            ),
        ]
    );
}

#[tokio::test]
async fn a_payment_provider_failure_reading_a_period_is_internal() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    let error = rpc
        .subscription_period(
            StripeCustomerId::try_new("cus_broken").unwrap(),
            SubscriptionScope::Personal,
        )
        .await
        .unwrap_err();

    assert_eq!(error.code, ErrorCode::Internal);
}
