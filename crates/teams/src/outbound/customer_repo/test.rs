use super::*;
use crate::domain::model::PlanPrices;

mod payment_terms;
mod personal_plans;
mod plans;
mod seat_requests;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::str::FromStr;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

pub(super) const MAX_TO_PRO: SeatDowngrade = SeatDowngrade {
    from: SeatPlan::Max,
    to: SeatPlan::Premium,
};

pub(super) fn subscription() -> stripe::Subscription {
    stripe::Subscription {
        id: "sub_team".parse().unwrap(),
        customer: stripe::Expandable::Id("cus_test".parse().unwrap()),
        status: stripe::SubscriptionStatus::Active,
        current_period_start: 1_800_000_000,
        current_period_end: 1_802_678_400,
        currency: stripe::Currency::USD,
        items: stripe::List {
            data: vec![
                item("si_max", "price_max", 2),
                item("si_pro", "price_pro", 2),
            ],
            has_more: false,
            total_count: Some(2),
            url: "/v1/subscription_items".into(),
        },
        ..Default::default()
    }
}
pub(super) fn item(id: &str, price: &str, quantity: u64) -> stripe::SubscriptionItem {
    let interval = if price.ends_with("_year") {
        stripe::RecurringInterval::Year
    } else {
        stripe::RecurringInterval::Month
    };
    stripe::SubscriptionItem {
        id: id.parse().unwrap(),
        price: Some(stripe::Price {
            id: price.parse().unwrap(),
            product: Some(stripe::Expandable::Id("prod_test".parse().unwrap())),
            recurring: Some(stripe::Recurring {
                interval,
                interval_count: 1,
                ..Default::default()
            }),
            ..Default::default()
        }),
        quantity: Some(quantity),
        ..Default::default()
    }
}
pub(super) fn schedule() -> stripe::SubscriptionSchedule {
    stripe::SubscriptionSchedule {
        id: "sub_sched_test".parse().unwrap(),
        customer: stripe::Expandable::Id("cus_test".parse().unwrap()),
        metadata: Some(HashMap::from([(OWNED_KEY.into(), "1".into())])),
        phases: vec![stripe::SubscriptionSchedulePhaseConfiguration {
            start_date: 1_800_000_000,
            end_date: 1_802_678_400,
            currency: stripe::Currency::USD,
            coupon: Some(stripe::Expandable::Id("coupon_existing".parse().unwrap())),
            default_payment_method: Some(stripe::Expandable::Id("pm_existing".parse().unwrap())),
            default_tax_rates: Some(vec![stripe::TaxRate {
                id: "txr_existing".parse().unwrap(),
                ..Default::default()
            }]),
            items: vec![
                stripe::SubscriptionScheduleConfigurationItem {
                    price: stripe::Expandable::Id("price_max".parse().unwrap()),
                    quantity: Some(2),
                    ..Default::default()
                },
                stripe::SubscriptionScheduleConfigurationItem {
                    price: stripe::Expandable::Id("price_pro".parse().unwrap()),
                    quantity: Some(2),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}
pub(super) fn repo(server: &MockServer, pool: sqlx::PgPool) -> CustomerRepositoryImpl {
    CustomerRepositoryImpl::new(
        stripe::Client::from_url(server.uri().as_str(), "sk_test"),
        SeatPrices {
            premium: PlanPrices {
                monthly: Some(stripe::PriceId::from_str("price_pro").unwrap()),
                ..Default::default()
            },
            business: PlanPrices {
                monthly: Some(stripe::PriceId::from_str("price_business").unwrap()),
                yearly: Some(stripe::PriceId::from_str("price_business_year").unwrap()),
                legacy: vec![],
            },
            max: PlanPrices {
                monthly: Some(stripe::PriceId::from_str("price_max").unwrap()),
                yearly: Some(stripe::PriceId::from_str("price_max_year").unwrap()),
                legacy: vec![stripe::PriceId::from_str("price_max_legacy").unwrap()],
            },
        },
        pool,
    )
}
pub(super) async fn mount<T: Serialize + DeserializeOwned>(
    server: &MockServer,
    verb: &str,
    route: &str,
    value: &T,
    priority: u8,
) {
    Mock::given(method(verb))
        .and(path(route))
        .respond_with(ResponseTemplate::new(200).set_body_json(response(value)))
        .with_priority(priority)
        .mount(server)
        .await;
}
fn response<T: Serialize + DeserializeOwned>(value: &T) -> Value {
    let mut value = serde_json::to_value(value).unwrap();
    for _ in 0..256 {
        match serde_json::from_value::<T>(value.clone()) {
            Ok(_) => return value,
            Err(error) => {
                let message = error.to_string();
                let field = message
                    .strip_prefix("missing field `")
                    .and_then(|s| s.split_once('`'))
                    .map(|(s, _)| s)
                    .unwrap_or_else(|| panic!("invalid fixture: {message}"));
                fill_missing(&mut value, field);
            }
        }
    }
    panic!("invalid stripe fixture")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pending_status_reads_only_the_callers_seat_from_an_active_owned_schedule(
    pool: sqlx::PgPool,
) {
    let server = MockServer::start().await;
    let sub = subscription();
    let mut sched = schedule();
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 5).await;
    mount(&server, "POST", "/v1/subscription_schedules", &sched, 5).await;
    mount(
        &server,
        "POST",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        5,
    )
    .await;
    let repo = repo(&server, pool);
    let user = MacroUserIdStr::try_from("macro|max@example.com").unwrap();
    repo.schedule_seat_plan(&sub.id, &user, Some(MAX_TO_PRO))
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    let update = form(
        requests
            .iter()
            .find(|r| {
                r.method.as_str() == "POST"
                    && r.url.path() == "/v1/subscription_schedules/sub_sched_test"
            })
            .unwrap(),
    );
    sched.status = stripe::SubscriptionScheduleStatus::Active;
    sched.metadata.as_mut().unwrap().insert(
        PENDING_KEY.into(),
        update["metadata[macro_pending_seats]"].clone(),
    );
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        5,
    )
    .await;
    let pending = repo
        .scheduled_seat_plan(&sub.id, &sched.id, &user)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pending.plan, SeatPlan::Premium);
    assert_eq!(pending.effective_at.timestamp(), sub.current_period_end);
    let mut attached = sub.clone();
    attached.schedule = Some(stripe::Expandable::Id(sched.id.clone()));
    mount(&server, "GET", "/v1/subscriptions/sub_team", &attached, 2).await;
    assert_eq!(
        repo.pending_seat_plan(&sub.id, &user).await.unwrap(),
        Some(pending)
    );
    attached.current_period_start = sub.current_period_end;
    mount(&server, "GET", "/v1/subscriptions/sub_team", &attached, 1).await;
    assert!(
        repo.pending_seat_plan(&sub.id, &user)
            .await
            .unwrap()
            .is_none()
    );
    let other = MacroUserIdStr::try_from("macro|other@example.com").unwrap();
    assert!(
        repo.scheduled_seat_plan(&sub.id, &sched.id, &other)
            .await
            .unwrap()
            .is_none()
    );

    sched.status = stripe::SubscriptionScheduleStatus::Released;
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        2,
    )
    .await;
    assert!(
        repo.scheduled_seat_plan(&sub.id, &sched.id, &user)
            .await
            .unwrap()
            .is_none()
    );
    sched.status = stripe::SubscriptionScheduleStatus::Active;
    sched.metadata.as_mut().unwrap().remove(OWNED_KEY);
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        1,
    )
    .await;
    assert!(
        repo.scheduled_seat_plan(&sub.id, &sched.id, &user)
            .await
            .unwrap()
            .is_none()
    );
}
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pending_seat_plans_reads_all_members_once_and_excludes_applied_or_untrusted_changes(
    pool: sqlx::PgPool,
) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    let mut sched = schedule();
    let id = macro_uuid::generate_uuid_v7();
    let at = chrono::DateTime::from_timestamp(sub.current_period_end, 0).unwrap();
    let members = json!({"macro|one@example.com": "premium", "macro|two@example.com": "premium"});
    sqlx::query!("INSERT INTO subscription_plan_schedule (id, subscription_id, effective_at, member_plans) VALUES ($1, 'sub_team', $2, $3)", id, at, members).execute(&pool).await.unwrap();
    sched.status = stripe::SubscriptionScheduleStatus::Active;
    sched
        .metadata
        .as_mut()
        .unwrap()
        .insert(PENDING_KEY.into(), id.to_string());
    sub.schedule = Some(stripe::Expandable::Id(sched.id.clone()));
    Mock::given(method("GET"))
        .and(path("/v1/subscriptions/sub_team"))
        .respond_with(ResponseTemplate::new(200).set_body_json(response(&sub)))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/subscription_schedules/sub_sched_test"))
        .respond_with(ResponseTemplate::new(200).set_body_json(response(&sched)))
        .expect(1)
        .mount(&server)
        .await;
    let repo = repo(&server, pool);
    let pending = repo.pending_seat_plans(&sub.id).await.unwrap();
    assert_eq!(pending.len(), 2);
    for user in ["macro|one@example.com", "macro|two@example.com"] {
        assert_eq!(
            pending[user],
            ScheduledSeatPlan {
                plan: SeatPlan::Premium,
                effective_at: at
            }
        );
    }
    server.verify().await;

    // An applied phase is not a cancellation control, even before its webhook arrives.
    server.reset().await;
    sub.current_period_start = sub.current_period_end;
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        1,
    )
    .await;
    assert!(repo.pending_seat_plans(&sub.id).await.unwrap().is_empty());

    server.reset().await;
    sub.current_period_start = subscription().current_period_start;
    sched.metadata.as_mut().unwrap().remove(OWNED_KEY);
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        1,
    )
    .await;
    assert!(repo.pending_seat_plans(&sub.id).await.unwrap().is_empty());

    // A schedule's record must also belong to the retrieved subscription.
    server.reset().await;
    sub.id = "sub_other".parse().unwrap();
    sched
        .metadata
        .as_mut()
        .unwrap()
        .insert(OWNED_KEY.into(), "1".into());
    mount(&server, "GET", "/v1/subscriptions/sub_other", &sub, 1).await;
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        1,
    )
    .await;
    assert!(repo.pending_seat_plans(&sub.id).await.is_err());

    server.reset().await;
    sub.schedule = None;
    mount(&server, "GET", "/v1/subscriptions/sub_other", &sub, 1).await;
    assert!(repo.pending_seat_plans(&sub.id).await.unwrap().is_empty());
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

fn fill_missing(value: &mut Value, field: &str) {
    match value {
        Value::Object(map) => {
            map.entry(field).or_insert(Value::Null);
            for child in map.values_mut() {
                fill_missing(child, field);
            }
        }
        Value::Array(values) => {
            for child in values {
                fill_missing(child, field);
            }
        }
        _ => {}
    }
}
pub(super) fn form(request: &wiremock::Request) -> HashMap<String, String> {
    url::form_urlencoded::parse(&request.body)
        .into_owned()
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn downgrade_preserves_current_prices_and_terms_then_keep_max_releases_schedule(
    pool: sqlx::PgPool,
) {
    let server = MockServer::start().await;
    let sub = subscription();
    let mut sched = schedule();
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 5).await;
    mount(&server, "POST", "/v1/subscription_schedules", &sched, 5).await;
    mount(
        &server,
        "POST",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        5,
    )
    .await;
    let repo = repo(&server, pool.clone());
    let user = MacroUserIdStr::try_from("macro|max@example.com").unwrap();
    repo.schedule_seat_plan(&sub.id, &user, Some(MAX_TO_PRO))
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    let update = form(
        requests
            .iter()
            .find(|r| {
                r.method.as_str() == "POST"
                    && r.url.path() == "/v1/subscription_schedules/sub_sched_test"
            })
            .unwrap(),
    );
    assert_eq!(update["proration_behavior"], "none");
    assert_eq!(
        update["phases[0][end_date]"],
        sub.current_period_end.to_string()
    );
    assert_eq!(update["phases[0][items][0][quantity]"], "2");
    assert_eq!(update["phases[1][items][0][quantity]"], "1");
    assert_eq!(update["phases[1][items][1][quantity]"], "3");
    assert_eq!(
        update["phases[1][start_date]"],
        sub.current_period_end.to_string()
    );
    assert_eq!(update["phases[1][coupon]"], "coupon_existing");
    assert_eq!(update["phases[1][default_payment_method]"], "pm_existing");
    assert_eq!(update["phases[1][default_tax_rates][0]"], "txr_existing");
    assert_eq!(update["end_behavior"], "release");
    assert!(
        !requests
            .iter()
            .any(|r| r.method.as_str() == "POST" && r.url.path() == "/v1/subscriptions/sub_team")
    );
    sched.metadata.as_mut().unwrap().insert(
        PENDING_KEY.into(),
        update[&format!("metadata[{PENDING_KEY}]")].clone(),
    );
    let mut sub = sub;
    sub.schedule = Some(stripe::Expandable::Id(sched.id.clone()));
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        1,
    )
    .await;
    mount(
        &server,
        "POST",
        "/v1/subscription_schedules/sub_sched_test/release",
        &sched,
        1,
    )
    .await;
    repo.schedule_seat_plan(&sub.id, &user, None).await.unwrap();
    assert!(
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .any(|r| r.url.path().ends_with("/release"))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unrelated_upgrade_keeps_other_seats_pending_and_prorates_only_current_phase(
    pool: sqlx::PgPool,
) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    let mut sched = schedule();
    let id = macro_uuid::generate_uuid_v7();
    let at = chrono::DateTime::from_timestamp(sub.current_period_end, 0).unwrap();
    let members = json!({"macro|one@example.com": "premium", "macro|two@example.com": "premium"});
    sqlx::query!("INSERT INTO subscription_plan_schedule (id, subscription_id, effective_at, member_plans) VALUES ($1, 'sub_team', $2, $3)", id, at, members).execute(&pool).await.unwrap();
    sched
        .metadata
        .as_mut()
        .unwrap()
        .insert(PENDING_KEY.into(), id.to_string());
    sub.schedule = Some(stripe::Expandable::Id(sched.id.clone()));
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        1,
    )
    .await;
    mount(
        &server,
        "POST",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        1,
    )
    .await;
    repo(&server, pool)
        .move_seat(&sub.id, SeatPlan::Premium, SeatPlan::Max)
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    let update = form(
        requests
            .iter()
            .find(|r| {
                r.method.as_str() == "POST"
                    && r.url.path() == "/v1/subscription_schedules/sub_sched_test"
            })
            .unwrap(),
    );
    assert_eq!(update["proration_behavior"], "always_invoice");
    assert_eq!(update["phases[0][items][0][quantity]"], "3");
    assert_eq!(update["phases[0][items][1][quantity]"], "1");
    assert_eq!(update["phases[1][items][0][quantity]"], "1");
    assert_eq!(update["phases[1][items][1][quantity]"], "3");
    assert_eq!(update["phases[1][proration_behavior]"], "none");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn scheduled_members_are_returned_only_after_the_provider_renews(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    let id = macro_uuid::generate_uuid_v7();
    let at = chrono::DateTime::from_timestamp(sub.current_period_end, 0).unwrap();
    let members = json!({"macro|max@example.com": "premium"});
    sqlx::query!("INSERT INTO subscription_plan_schedule (id, subscription_id, effective_at, member_plans) VALUES ($1, 'sub_team', $2, $3)", id, at, members).execute(&pool).await.unwrap();
    sub.metadata.insert(APPLIED_KEY.into(), id.to_string());
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 5).await;
    let repo = repo(&server, pool);
    assert!(repo.renewed_seat_plans(&sub.id).await.unwrap().is_empty());
    sub.current_period_start = sub.current_period_end;
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    assert_eq!(
        repo.renewed_seat_plans(&sub.id).await.unwrap(),
        vec![("macro|max@example.com".into(), SeatPlan::Premium)]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn personal_upgrade_replaces_the_existing_item_and_invoices_proration(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.items.data = vec![item("si_personal", "price_pro", 1)];
    let schedule = schedule();
    sub.schedule = Some(stripe::Expandable::Id(schedule.id.clone()));
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &schedule,
        1,
    )
    .await;
    mount(
        &server,
        "POST",
        "/v1/subscription_schedules/sub_sched_test/release",
        &schedule,
        1,
    )
    .await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;
    repo(&server, pool)
        .upgrade_personal_plan(&sub.id, SeatPlan::Max, false)
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    let update = form(
        requests
            .iter()
            .find(|r| r.method.as_str() == "POST" && r.url.path() == "/v1/subscriptions/sub_team")
            .unwrap(),
    );
    assert_eq!(update["items[0][id]"], "si_personal");
    assert_eq!(update["items[0][price]"], "price_max");
    assert_eq!(update["proration_behavior"], "always_invoice");
    assert!(update.get("trial_end").is_none());
    assert!(update.get("billing_cycle_anchor").is_none());
    let release = requests
        .iter()
        .position(|request| request.url.path().ends_with("/release"))
        .unwrap();
    let upgrade = requests
        .iter()
        .position(|request| {
            request.method.as_str() == "POST" && request.url.path() == "/v1/subscriptions/sub_team"
        })
        .unwrap();
    assert!(release < upgrade);
    assert!(
        chrono::DateTime::parse_from_rfc3339(&update["metadata[macro_plan_change_at]"]).is_ok()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pro_trial_upgrade_to_max_ends_the_trial_and_bills_now(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.status = stripe::SubscriptionStatus::Trialing;
    sub.items.data = vec![item("si_personal", "price_pro", 1)];
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;
    repo(&server, pool)
        .upgrade_personal_plan(&sub.id, SeatPlan::Max, true)
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    let update = form(
        requests
            .iter()
            .find(|r| r.method.as_str() == "POST" && r.url.path() == "/v1/subscriptions/sub_team")
            .unwrap(),
    );
    assert_eq!(update["items[0][price]"], "price_max");
    assert_eq!(update["trial_end"], "now");
    assert_eq!(update["billing_cycle_anchor"], "now");
    assert_eq!(update["proration_behavior"], "always_invoice");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn moving_a_trial_seat_to_max_ends_the_trial(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.status = stripe::SubscriptionStatus::Trialing;
    sub.items.data = vec![item("si_pro", "price_pro", 1)];
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;
    repo(&server, pool)
        .move_seat(&sub.id, SeatPlan::Premium, SeatPlan::Max)
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    let update = form(
        requests
            .iter()
            .find(|r| r.method.as_str() == "POST" && r.url.path() == "/v1/subscriptions/sub_team")
            .unwrap(),
    );
    assert_eq!(update["trial_end"], "now");
    assert_eq!(update["billing_cycle_anchor"], "now");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn adding_a_pro_seat_during_a_trial_keeps_the_trial(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.status = stripe::SubscriptionStatus::Trialing;
    sub.items.data = vec![item("si_pro", "price_pro", 1)];
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;
    repo(&server, pool)
        .increment_seat_count(&sub.id, SeatPlan::Premium, 1)
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    let update = form(
        requests
            .iter()
            .find(|r| r.method.as_str() == "POST" && r.url.path() == "/v1/subscriptions/sub_team")
            .unwrap(),
    );
    assert!(update.get("trial_end").is_none());
    assert!(update.get("billing_cycle_anchor").is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn seat_changes_on_a_max_trial_keep_the_trial(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.status = stripe::SubscriptionStatus::Trialing;
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;
    let repo = repo(&server, pool);
    repo.increment_seat_count(&sub.id, SeatPlan::Premium, 1)
        .await
        .unwrap();
    repo.decrement_seat_count(&sub.id, SeatPlan::Premium, 1)
        .await
        .unwrap();
    repo.increment_seat_count(&sub.id, SeatPlan::Max, 1)
        .await
        .unwrap();
    repo.move_seat(&sub.id, SeatPlan::Premium, SeatPlan::Max)
        .await
        .unwrap();
    let updates = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.method.as_str() == "POST" && r.url.path() == "/v1/subscriptions/sub_team")
        .map(form)
        .collect::<Vec<_>>();
    assert_eq!(updates.len(), 4);
    for update in updates {
        assert!(update.get("trial_end").is_none());
        assert!(update.get("billing_cycle_anchor").is_none());
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_max_trial_seat_change_keeps_scheduled_downgrades(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.status = stripe::SubscriptionStatus::Trialing;
    let mut sched = schedule();
    let id = macro_uuid::generate_uuid_v7();
    let at = chrono::DateTime::from_timestamp(sub.current_period_end, 0).unwrap();
    let members = json!({"macro|one@example.com": "premium"});
    sqlx::query!("INSERT INTO subscription_plan_schedule (id, subscription_id, effective_at, member_plans) VALUES ($1, 'sub_team', $2, $3)", id, at, members).execute(&pool).await.unwrap();
    sched
        .metadata
        .as_mut()
        .unwrap()
        .insert(PENDING_KEY.into(), id.to_string());
    sub.schedule = Some(stripe::Expandable::Id(sched.id.clone()));
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(
        &server,
        "GET",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        1,
    )
    .await;
    mount(
        &server,
        "POST",
        "/v1/subscription_schedules/sub_sched_test",
        &sched,
        1,
    )
    .await;
    repo(&server, pool)
        .increment_seat_count(&sub.id, SeatPlan::Max, 1)
        .await
        .unwrap();
    let requests = server.received_requests().await.unwrap();
    assert!(!requests.iter().any(|r| r.url.path().ends_with("/release")));
    assert!(
        !requests
            .iter()
            .any(|r| r.method.as_str() == "POST" && r.url.path() == "/v1/subscriptions/sub_team")
    );
    let update = form(
        requests
            .iter()
            .find(|r| {
                r.method.as_str() == "POST"
                    && r.url.path() == "/v1/subscription_schedules/sub_sched_test"
            })
            .unwrap(),
    );
    assert_eq!(update["phases[0][items][0][quantity]"], "3");
    assert_eq!(update["phases[1][items][0][quantity]"], "2");
    assert_eq!(update["phases[1][items][1][quantity]"], "3");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_instances_preserve_all_scheduled_members_and_seat_additions(
    pool: sqlx::PgPool,
) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    let sched = schedule();
    sub.schedule = Some(stripe::Expandable::Id(sched.id.clone()));
    let provider = Arc::new(std::sync::Mutex::new((sub, sched)));
    let read_sub = provider.clone();
    Mock::given(method("GET"))
        .and(path("/v1/subscriptions/sub_team"))
        .respond_with(move |_: &wiremock::Request| {
            ResponseTemplate::new(200)
                .set_body_json(response(&read_sub.lock().unwrap().0))
                .set_delay(std::time::Duration::from_millis(30))
        })
        .mount(&server)
        .await;
    let read_schedule = provider.clone();
    Mock::given(method("GET"))
        .and(path("/v1/subscription_schedules/sub_sched_test"))
        .respond_with(move |_: &wiremock::Request| {
            ResponseTemplate::new(200).set_body_json(response(&read_schedule.lock().unwrap().1))
        })
        .mount(&server)
        .await;
    let write = provider.clone();
    Mock::given(method("POST"))
        .and(path("/v1/subscription_schedules/sub_sched_test"))
        .respond_with(move |request: &wiremock::Request| {
            let fields = form(request);
            let mut state = write.lock().unwrap();
            state.1.metadata.as_mut().unwrap().insert(
                PENDING_KEY.into(),
                fields["metadata[macro_pending_seats]"].clone(),
            );
            let original = state.1.phases[0].clone();
            state.1.phases = (0..2)
                .map(|phase_index| {
                    let mut phase = original.clone();
                    phase.items = (0..3)
                        .filter_map(|index| {
                            let price = fields
                                .get(&format!("phases[{phase_index}][items][{index}][price]"))?;
                            let quantity = fields
                                [&format!("phases[{phase_index}][items][{index}][quantity]")]
                                .parse()
                                .unwrap();
                            Some(stripe::SubscriptionScheduleConfigurationItem {
                                price: stripe::Expandable::Id(price.parse().unwrap()),
                                quantity: Some(quantity),
                                ..Default::default()
                            })
                        })
                        .collect();
                    phase
                })
                .collect();
            state.0.items.data = state.1.phases[0]
                .items
                .iter()
                .map(|seat| {
                    let price = seat.price.id();
                    item(
                        if price.as_str() == "price_max" {
                            "si_max"
                        } else {
                            "si_pro"
                        },
                        price.as_str(),
                        seat.quantity.unwrap(),
                    )
                })
                .collect();
            ResponseTemplate::new(200).set_body_json(response(&state.1))
        })
        .mount(&server)
        .await;
    // Separate adapters (and lock pools) simulate independent service replicas.
    let one = repo(&server, pool.clone());
    let two = repo(&server, pool.clone());
    let seats = repo(&server, pool);
    let subscription = "sub_team".parse().unwrap();
    let first = MacroUserIdStr::try_from("macro|one@example.com").unwrap();
    let second = MacroUserIdStr::try_from("macro|two@example.com").unwrap();
    let (a, b, c) = tokio::join!(
        one.schedule_seat_plan(&subscription, &first, Some(MAX_TO_PRO)),
        two.schedule_seat_plan(&subscription, &second, Some(MAX_TO_PRO)),
        seats.increment_seat_count(&subscription, SeatPlan::Premium, 1),
    );
    a.unwrap();
    b.unwrap();
    c.unwrap();
    let schedule = provider.lock().unwrap().1.clone();
    let sub = provider.lock().unwrap().0.clone();
    let pending = one.pending_changes(&schedule, &sub).await.unwrap();
    assert_eq!(pending.members.len(), 2);
    assert_eq!(
        pending.members.get(first.as_ref()),
        Some(&PendingSeat::Target(SeatPlan::Premium))
    );
    assert_eq!(
        pending.members.get(second.as_ref()),
        Some(&PendingSeat::Target(SeatPlan::Premium))
    );
    assert_eq!(
        phase_quantities(&phase_parameters(&schedule.phases[0]).unwrap()).unwrap(),
        HashMap::from([("price_max".into(), 2), ("price_pro".into(), 3)])
    );
    assert_eq!(
        phase_quantities(&phase_parameters(&schedule.phases[1]).unwrap()).unwrap(),
        HashMap::from([("price_pro".into(), 5)])
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn cancelling_a_guard_holder_releases_the_subscription_for_another_instance(
    pool: sqlx::PgPool,
) {
    let server = MockServer::start().await;
    let holder = repo(&server, pool.clone());
    let waiter = repo(&server, pool);
    let locked = Arc::new(tokio::sync::Notify::new());
    let acquired = locked.clone();
    let task = tokio::spawn(async move {
        let id = "sub_team".parse().unwrap();
        let _guard = holder.subscription_guard(&id, None).await.unwrap();
        acquired.notify_one();
        std::future::pending::<()>().await;
    });
    locked.notified().await;
    let id = "sub_team".parse().unwrap();
    let mut waiting = Box::pin(waiter.subscription_guard(&id, None));
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(40), &mut waiting)
            .await
            .is_err()
    );
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    let _guard = tokio::time::timeout(std::time::Duration::from_secs(2), waiting)
        .await
        .unwrap()
        .unwrap();
}

/// Lists the customer's subscriptions with the given statuses and returns the
/// one a team would bill through.
async fn subscription_for_customer(
    pool: sqlx::PgPool,
    statuses: &[(&str, stripe::SubscriptionStatus)],
) -> Result<Option<stripe::SubscriptionId>, CustomerError> {
    let server = MockServer::start().await;
    let list = stripe::List {
        data: statuses
            .iter()
            .map(|(id, status)| stripe::Subscription {
                id: id.parse().unwrap(),
                status: status.clone(),
                ..subscription()
            })
            .collect::<Vec<_>>(),
        has_more: false,
        total_count: None,
        url: "/v1/subscriptions".into(),
    };
    Mock::given(method("GET"))
        .and(path("/v1/subscriptions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(response(&list)))
        .expect(1)
        .mount(&server)
        .await;
    let customer = "cus_test".parse().unwrap();
    let found = repo(&server, pool)
        .get_subscription_id_for_customer(&customer)
        .await;
    let requests = server.received_requests().await.unwrap();
    let query = requests[0].url.query().unwrap_or_default().to_owned();
    assert!(query.contains("customer=cus_test"), "{query}");
    assert!(
        !query.contains("status="),
        "lists every uncanceled status: {query}"
    );
    found
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_trialing_subscription_is_linked_when_none_is_active(pool: sqlx::PgPool) {
    let found = subscription_for_customer(
        pool,
        &[
            ("sub_past_due", stripe::SubscriptionStatus::PastDue),
            ("sub_trial", stripe::SubscriptionStatus::Trialing),
        ],
    )
    .await
    .unwrap();
    assert_eq!(found.as_ref().map(|id| id.as_str()), Some("sub_trial"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_active_subscription_wins_over_a_trial(pool: sqlx::PgPool) {
    let found = subscription_for_customer(
        pool,
        &[
            ("sub_trial", stripe::SubscriptionStatus::Trialing),
            ("sub_active", stripe::SubscriptionStatus::Active),
        ],
    )
    .await
    .unwrap();
    assert_eq!(found.as_ref().map(|id| id.as_str()), Some("sub_active"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unpaid_or_incomplete_subscriptions_are_not_linked(pool: sqlx::PgPool) {
    let found = subscription_for_customer(
        pool,
        &[
            ("sub_unpaid", stripe::SubscriptionStatus::Unpaid),
            ("sub_incomplete", stripe::SubscriptionStatus::Incomplete),
        ],
    )
    .await;
    assert!(matches!(found, Ok(None)));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_subscription_listing_is_an_error_not_a_free_customer(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/subscriptions"))
        .respond_with(ResponseTemplate::new(500).set_body_json(json!({
            "error": { "type": "api_error", "message": "stripe is down" }
        })))
        .mount(&server)
        .await;

    let found = repo(&server, pool)
        .get_subscription_id_for_customer(&"cus_test".parse().unwrap())
        .await;

    assert!(matches!(found, Err(CustomerError::StorageLayerError(_))));
}

pub(super) fn subscription_update(requests: &[wiremock::Request]) -> Vec<&wiremock::Request> {
    requests
        .iter()
        .filter(|r| r.method.as_str() == "POST" && r.url.path() == "/v1/subscriptions/sub_team")
        .collect()
}

pub(super) fn computer(delta: i64) -> ItemQuantityChange {
    ItemQuantityChange {
        price_id: stripe::PriceId::from_str("price_computer").unwrap(),
        delta,
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_absent_item_price_is_added_idempotently_and_must_be_paid(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let sub = subscription();
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;

    repo(&server, pool)
        .change_item_quantities(
            &sub.id,
            vec![computer(1)],
            ItemProration::InvoiceNow,
            "purchase-1",
        )
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    let updates = subscription_update(&requests);
    assert_eq!(updates.len(), 1);
    let update = form(updates[0]);
    assert_eq!(
        update,
        HashMap::from([
            ("items[0][price]".to_string(), "price_computer".to_string()),
            ("items[0][quantity]".to_string(), "1".to_string()),
            (
                "proration_behavior".to_string(),
                "always_invoice".to_string()
            ),
            (
                "payment_behavior".to_string(),
                "error_if_incomplete".to_string()
            ),
            (
                "metadata[macro_item_change]".to_string(),
                "purchase-1".to_string()
            ),
        ])
    );
    assert_eq!(
        updates[0].headers.get("Idempotency-Key").unwrap(),
        "purchase-1"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_existing_item_price_gains_the_delta(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.items
        .data
        .push(item("si_computer", "price_computer", 1));
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;

    repo(&server, pool)
        .change_item_quantities(
            &sub.id,
            vec![computer(2)],
            ItemProration::InvoiceNow,
            "purchase-2",
        )
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    let update = form(subscription_update(&requests)[0]);
    assert_eq!(update["items[0][id]"], "si_computer");
    assert_eq!(update["items[0][quantity]"], "3");
    assert!(update.get("items[0][price]").is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn seat_and_computer_changes_join_one_update(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let sub = subscription();
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;

    repo(&server, pool)
        .change_item_quantities(
            &sub.id,
            vec![
                computer(1),
                ItemQuantityChange {
                    price_id: stripe::PriceId::from_str("price_pro").unwrap(),
                    delta: 1,
                },
            ],
            ItemProration::InvoiceNow,
            "purchase-3",
        )
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    let updates = subscription_update(&requests);
    assert_eq!(updates.len(), 1);
    let update = form(updates[0]);
    assert_eq!(update["items[0][price]"], "price_computer");
    assert_eq!(update["items[0][quantity]"], "1");
    assert_eq!(update["items[1][id]"], "si_pro");
    assert_eq!(update["items[1][quantity]"], "3");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_item_reaching_zero_is_deleted_without_crediting_unused_time(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.items
        .data
        .push(item("si_computer", "price_computer", 1));
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;

    repo(&server, pool)
        .change_item_quantities(
            &sub.id,
            vec![computer(-1)],
            ItemProration::NoProration,
            "release-1",
        )
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    let update = form(subscription_update(&requests)[0]);
    assert_eq!(update["items[0][id]"], "si_computer");
    assert_eq!(update["items[0][deleted]"], "true");
    assert!(update.get("items[0][quantity]").is_none());
    assert_eq!(update["proration_behavior"], "none");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_change_below_zero_is_rejected_before_stripe(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.items
        .data
        .push(item("si_computer", "price_computer", 1));
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;

    let result = repo(&server, pool)
        .change_item_quantities(
            &sub.id,
            vec![computer(-2)],
            ItemProration::NoProration,
            "release-2",
        )
        .await;

    assert!(
        matches!(&result, Err(CustomerError::QuantityBelowZero(price)) if price == "price_computer"),
        "{result:?}"
    );
    let requests = server.received_requests().await.unwrap();
    assert!(subscription_update(&requests).is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_retried_item_change_is_not_applied_twice(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.metadata
        .insert(ITEM_CHANGE_KEY.into(), "purchase-4".into());
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;

    repo(&server, pool)
        .change_item_quantities(
            &sub.id,
            vec![computer(1)],
            ItemProration::InvoiceNow,
            "purchase-4",
        )
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    assert!(subscription_update(&requests).is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_declined_item_change_is_a_payment_failure(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let sub = subscription();
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    Mock::given(method("POST"))
        .and(path("/v1/subscriptions/sub_team"))
        .respond_with(ResponseTemplate::new(402).set_body_json(json!({
            "error": {
                "type": "card_error",
                "code": "card_declined",
                "message": "Your card was declined."
            }
        })))
        .mount(&server)
        .await;

    let result = repo(&server, pool)
        .change_item_quantities(
            &sub.id,
            vec![computer(1)],
            ItemProration::InvoiceNow,
            "purchase-5",
        )
        .await;

    assert!(
        matches!(result, Err(CustomerError::PaymentFailed)),
        "{result:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subscription_terms_and_prices_are_read_from_stripe(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.items.data[0].price.as_mut().unwrap().recurring = Some(stripe::Recurring {
        interval: stripe::RecurringInterval::Year,
        interval_count: 1,
        usage_type: stripe::RecurringUsageType::Licensed,
        ..Default::default()
    });
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    let price = stripe::Price {
        id: "price_computer".parse().unwrap(),
        unit_amount: Some(20000),
        currency: Some(stripe::Currency::USD),
        recurring: sub.items.data[0].price.as_ref().unwrap().recurring.clone(),
        ..Default::default()
    };
    mount(&server, "GET", "/v1/prices/price_computer", &price, 1).await;
    let repo = repo(&server, pool);

    assert_eq!(
        repo.subscription_terms(&sub.id).await.unwrap(),
        SubscriptionTerms {
            current_period_end: chrono::DateTime::from_timestamp(1_802_678_400, 0).unwrap(),
            interval: BillingCadence::Year,
            currency: "usd".into(),
            trialing: false,
        }
    );
    assert_eq!(
        repo.price(&stripe::PriceId::from_str("price_computer").unwrap())
            .await
            .unwrap(),
        PriceInfo {
            amount: 20000,
            currency: "usd".into(),
            interval: Some(BillingCadence::Year),
        }
    );
}
