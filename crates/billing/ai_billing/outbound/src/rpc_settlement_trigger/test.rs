use super::*;
use authentication_service_rpc::api::{StripeCustomerId, SubscriptionPeriod, SubscriptionScope};
use authentication_service_rpc::{ErrorCode, ErrorResponse};
use std::collections::VecDeque;
use std::sync::Mutex;
use tokio::sync::mpsc;

const PAYER: &str = "macro|payer@example.com";

/// The authentication service's billing API: answers each settle request
/// with the next scripted answer (success once they run out) and reports
/// whom it was asked to settle.
struct FakeBilling {
    answers: Mutex<VecDeque<Result<(), ErrorResponse>>>,
    settled: mpsc::UnboundedSender<MacroUserIdStr<'static>>,
}

impl FakeBilling {
    fn answering(
        answers: impl IntoIterator<Item = Result<(), ErrorResponse>>,
    ) -> (Self, mpsc::UnboundedReceiver<MacroUserIdStr<'static>>) {
        let (settled, requests) = mpsc::unbounded_channel();
        let billing = Self {
            answers: Mutex::new(answers.into_iter().collect()),
            settled,
        };
        (billing, requests)
    }
}

impl AiBilling for FakeBilling {
    type Error = ErrorResponse;

    async fn settle(&self, user: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.settled.send(user).unwrap();
        self.answers.lock().unwrap().pop_front().unwrap_or(Ok(()))
    }

    async fn subscription_period(
        &self,
        _customer: StripeCustomerId,
        _scope: SubscriptionScope,
    ) -> Result<Option<SubscriptionPeriod>, ErrorResponse> {
        unreachable!("the trigger only settles")
    }
}

fn payer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(PAYER.to_owned()).unwrap()
}

fn unavailable() -> ErrorResponse {
    ErrorResponse::new(ErrorCode::Unavailable, "stripe is down")
}

/// Every settle request `requests` sees until the trigger's task ends.
async fn all_requests(
    mut requests: mpsc::UnboundedReceiver<MacroUserIdStr<'static>>,
) -> Vec<MacroUserIdStr<'static>> {
    let mut seen = Vec::new();
    while let Some(user) = requests.recv().await {
        seen.push(user);
    }
    seen
}

#[tokio::test(start_paused = true)]
async fn settles_the_payer_once_when_the_service_accepts() {
    let (billing, requests) = FakeBilling::answering([]);
    let trigger = RpcSettlementTrigger::new(billing);

    trigger.request_settlement(payer());
    drop(trigger);

    assert_eq!(all_requests(requests).await, vec![payer()]);
}

#[tokio::test(start_paused = true)]
async fn retries_a_failed_request_until_it_is_accepted() {
    let (billing, requests) = FakeBilling::answering([Err(unavailable())]);
    let trigger = RpcSettlementTrigger::new(billing);

    trigger.request_settlement(payer());
    drop(trigger);

    assert_eq!(all_requests(requests).await, vec![payer(), payer()]);
}

#[tokio::test(start_paused = true)]
async fn gives_up_after_the_bounded_retries() {
    let (billing, requests) =
        FakeBilling::answering(std::iter::repeat_with(|| Err(unavailable())).take(10));
    let trigger = RpcSettlementTrigger::new(billing);

    trigger.request_settlement(payer());
    drop(trigger);

    assert_eq!(all_requests(requests).await.len(), RETRY_BACKOFF.len() + 1);
}
