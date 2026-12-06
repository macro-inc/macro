use super::*;
use ai_billing::domain::{AiUsageStream, AutoReloadSnapshot, PlanTier};
use async_graphql::{EmptyMutation, Object, Request, Schema};
use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Mutex;

struct Query;

#[Object]
impl Query {
    async fn value(&self) -> bool {
        true
    }
}

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).unwrap()
}

fn position(of: &MacroUserIdStr<'static>, used_cents: i64) -> UsageSnapshot {
    let period_start = Utc::now();
    UsageSnapshot {
        tier: PlanTier::Premium,
        unlimited: false,
        payer: of.clone(),
        can_manage_billing: true,
        seats: 1,
        period_start,
        period_end: period_start + chrono::TimeDelta::days(30),
        included_cents: 2_000,
        used_cents,
        credits_consumed_cents: 0,
        credit_balance_cents: 0,
        credits_shared_with_team: false,
        overage_enabled: false,
        overage_limit_cents: 0,
        overage_charged_cents: 0,
        overage_suspended: false,
        auto_reload: AutoReloadSnapshot {
            minimum_balance_cents: 0,
            target_balance_cents: 0,
            monthly_spend_limit_cents: None,
            monthly_budget: None,
            suspended: false,
            active: false,
        },
        uncovered_cents: 0,
        remaining_cents: 2_000 - used_cents,
        blocked_reason: None,
        credit_purchase: None,
    }
}

/// Pushes each subscriber one position of its own, and records who
/// subscribed.
#[derive(Clone, Default)]
struct OnePush(Arc<Mutex<Vec<MacroUserIdStr<'static>>>>);

impl AiUsageSubscriptionService for OnePush {
    fn subscribe(&self, user: MacroUserIdStr<'static>) -> AiUsageStream {
        self.0.lock().unwrap().push(user.clone());
        Box::pin(futures::stream::iter([AiUsagePush {
            snapshot: position(&user, 700),
            span: tracing::Span::none(),
        }]))
    }
}

fn schema(service: OnePush) -> Schema<Query, EmptyMutation, AiUsageSubscriptionRoot> {
    Schema::build(Query, EmptyMutation, AiUsageSubscriptionRoot)
        .data(ai_usage_subscriptions(service))
        .finish()
}

const SUBSCRIPTION: &str = "subscription { aiUsageUpdates { snapshot traceparent } }";

#[tokio::test]
async fn pushes_the_callers_own_summary_body() {
    let service = OnePush::default();
    let caller = user("caller@example.com");
    let mut stream =
        schema(service.clone()).execute_stream(Request::new(SUBSCRIPTION).data(caller.clone()));
    let response = stream.next().await.unwrap();
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let snapshot = &data["aiUsageUpdates"]["snapshot"];
    // The REST summary's own field names.
    assert_eq!(snapshot["payer"], "macro|caller@example.com");
    assert_eq!(snapshot["used_cents"], 700);
    assert_eq!(snapshot["remaining_cents"], 1_300);
    assert!(data["aiUsageUpdates"]["traceparent"].is_null());
    assert_eq!(*service.0.lock().unwrap(), vec![caller]);
}

#[tokio::test]
async fn refuses_a_caller_who_is_not_signed_in() {
    let service = OnePush::default();
    let mut stream = schema(service.clone()).execute_stream(Request::new(SUBSCRIPTION));
    let response = stream.next().await.unwrap();
    assert_eq!(response.errors[0].message, "authentication required");
    assert!(service.0.lock().unwrap().is_empty());
}
