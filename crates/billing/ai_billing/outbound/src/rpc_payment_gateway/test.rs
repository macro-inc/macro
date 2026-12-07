use super::*;
use authentication_service_rpc::api::{MacroUserIdStr, SubscriptionPeriod};
use authentication_service_rpc::{ErrorCode, ErrorResponse};
use chrono::{TimeZone, Utc};
use std::sync::{Arc, Mutex};

const CUSTOMER_ID: &str = "cus_123";
const TEAM_ID: Uuid = Uuid::from_u128(7);

/// The authentication service's billing API: answers `answer` to every
/// period read and remembers what it was asked; clones share what was
/// asked.
#[derive(Clone)]
struct FakeBilling {
    answer: std::result::Result<Option<SubscriptionPeriod>, ErrorResponse>,
    asked: Arc<Mutex<Vec<(StripeCustomerId, api::SubscriptionScope)>>>,
}

impl FakeBilling {
    fn answering(answer: std::result::Result<Option<SubscriptionPeriod>, ErrorResponse>) -> Self {
        Self {
            answer,
            asked: Arc::default(),
        }
    }

    fn asked(&self) -> Vec<(StripeCustomerId, api::SubscriptionScope)> {
        self.asked.lock().unwrap().clone()
    }
}

impl AiBilling for FakeBilling {
    type Error = ErrorResponse;

    async fn settle(
        &self,
        _user: MacroUserIdStr<'static>,
    ) -> std::result::Result<(), ErrorResponse> {
        unreachable!("the gateway never settles")
    }

    async fn subscription_period(
        &self,
        customer: StripeCustomerId,
        scope: api::SubscriptionScope,
    ) -> std::result::Result<Option<SubscriptionPeriod>, ErrorResponse> {
        self.asked.lock().unwrap().push((customer, scope));
        self.answer.clone()
    }
}

fn customer() -> StripeCustomerId {
    StripeCustomerId::try_new(CUSTOMER_ID).unwrap()
}

#[tokio::test]
async fn reads_the_period_for_a_team_scope() {
    let start = Utc.with_ymd_and_hms(2026, 3, 18, 8, 0, 0).unwrap();
    let end = Utc.with_ymd_and_hms(2026, 4, 18, 8, 0, 0).unwrap();
    let billing = FakeBilling::answering(Ok(Some(SubscriptionPeriod { start, end })));

    let period = RpcPaymentGateway::over(billing.clone())
        .subscription_period(CUSTOMER_ID, SubscriptionScope::Team { team_id: TEAM_ID })
        .await
        .unwrap();

    assert_eq!(period, Some(BillingPeriod { start, end }));
    assert_eq!(
        billing.asked(),
        vec![(
            customer(),
            api::SubscriptionScope::Team { team_id: TEAM_ID }
        )]
    );
}

#[tokio::test]
async fn reads_the_period_for_the_personal_scope() {
    let start = Utc.with_ymd_and_hms(2026, 4, 10, 0, 0, 0).unwrap();
    let end = Utc.with_ymd_and_hms(2026, 5, 10, 0, 0, 0).unwrap();
    let billing = FakeBilling::answering(Ok(Some(SubscriptionPeriod { start, end })));

    let period = RpcPaymentGateway::over(billing.clone())
        .subscription_period(CUSTOMER_ID, SubscriptionScope::Personal)
        .await
        .unwrap();

    assert_eq!(period, Some(BillingPeriod { start, end }));
    assert_eq!(
        billing.asked(),
        vec![(customer(), api::SubscriptionScope::Personal)]
    );
}

#[tokio::test]
async fn missing_subscription_is_none() {
    let period = RpcPaymentGateway::over(FakeBilling::answering(Ok(None)))
        .subscription_period(CUSTOMER_ID, SubscriptionScope::Personal)
        .await
        .unwrap();

    assert_eq!(period, None);
}

#[tokio::test]
async fn provider_errors_are_payment_errors() {
    let billing = FakeBilling::answering(Err(ErrorResponse::new(
        ErrorCode::Internal,
        "stripe is down",
    )));

    match RpcPaymentGateway::over(billing)
        .subscription_period(CUSTOMER_ID, SubscriptionScope::Personal)
        .await
    {
        Err(BillingError::Payment(error)) => assert_eq!(
            format!("{error:#}"),
            "reading the subscription period from the authentication service: INTERNAL: stripe is down"
        ),
        other => panic!("expected a payment error, got {other:?}"),
    }
}

#[tokio::test]
async fn refused_requests_are_payment_errors() {
    let billing = FakeBilling::answering(Err(ErrorResponse::new(
        ErrorCode::InvalidRequest,
        "customer_id is empty",
    )));

    match RpcPaymentGateway::over(billing)
        .subscription_period(CUSTOMER_ID, SubscriptionScope::Personal)
        .await
    {
        Err(BillingError::Payment(error)) => assert_eq!(
            format!("{error:#}"),
            "reading the subscription period from the authentication service: INVALID_REQUEST: customer_id is empty"
        ),
        other => panic!("expected a payment error, got {other:?}"),
    }
}

#[tokio::test]
async fn an_empty_customer_id_is_a_payment_error_without_a_request() {
    let billing = FakeBilling::answering(Ok(None));

    match RpcPaymentGateway::over(billing.clone())
        .subscription_period("", SubscriptionScope::Personal)
        .await
    {
        Err(BillingError::Payment(error)) => assert_eq!(
            format!("{error:#}"),
            "reading the subscription period from the authentication service: StripeCustomerId is empty"
        ),
        other => panic!("expected a payment error, got {other:?}"),
    }
    assert!(billing.asked().is_empty());
}
