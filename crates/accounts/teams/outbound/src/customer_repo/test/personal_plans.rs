//! Ending a person's own plan when they join a team: an active plan is
//! cancelled with proration and its unused time refunded to the card; a
//! trial just ends; a team's subscription is never touched.

use super::*;

type Request = (String, String, Vec<(String, String)>, bool);

/// Every request the mock received: method, path with query, form fields,
/// and whether it carried an idempotency key.
async fn sent(server: &MockServer) -> Vec<Request> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| {
            let path = match request.url.query() {
                Some(query) if !query.is_empty() => format!("{}?{query}", request.url.path()),
                _ => request.url.path().to_string(),
            };
            (
                request.method.to_string(),
                path,
                url::form_urlencoded::parse(&request.body)
                    .into_owned()
                    .collect(),
                request.headers.contains_key("Idempotency-Key"),
            )
        })
        .collect()
}

fn fields(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

fn plan(id: &str, status: stripe::SubscriptionStatus, team: Option<&str>) -> stripe::Subscription {
    stripe::Subscription {
        id: id.parse().unwrap(),
        customer: stripe::Expandable::Id("cus_joiner".parse().unwrap()),
        status,
        metadata: team
            .map(|team| HashMap::from([("team_id".to_owned(), team.to_owned())]))
            .unwrap_or_default(),
        ..Default::default()
    }
}

fn listing<T>(data: Vec<T>) -> stripe::List<T> {
    stripe::List {
        data,
        has_more: false,
        total_count: None,
        url: "/v1/list".into(),
    }
}

const CANCELED_AT: i64 = 1_800_000_000;

/// `id` as the cancellation leaves it: cancelled now, its latest invoice the
/// cancellation's.
fn cancelled(id: &str) -> stripe::Subscription {
    stripe::Subscription {
        latest_invoice: Some(stripe::Expandable::Id("in_final".parse().unwrap())),
        canceled_at: Some(CANCELED_AT),
        ..plan(id, stripe::SubscriptionStatus::Canceled, None)
    }
}

/// The cancellation's invoice, crediting `credit` cents.
fn final_invoice(status: stripe::InvoiceStatus, credit: i64) -> stripe::Invoice {
    stripe::Invoice {
        id: "in_final".parse().unwrap(),
        subscription: Some(stripe::Expandable::Id("sub_personal".parse().unwrap())),
        created: Some(CANCELED_AT),
        status: Some(status),
        total: Some(-credit),
        currency: Some(stripe::Currency::USD),
        ..Default::default()
    }
}

/// A paid invoice of the plan, charged `amount` cents on `charge`.
fn paid(charge: &str, amount: i64) -> stripe::Invoice {
    stripe::Invoice {
        id: format!("in_{charge}").parse().unwrap(),
        charge: Some(stripe::Expandable::Object(Box::new(stripe::Charge {
            id: charge.parse().unwrap(),
            amount,
            amount_refunded: 0,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

async fn credit_balance(server: &MockServer, credit: i64) {
    let customer = stripe::Customer {
        id: "cus_joiner".parse().unwrap(),
        balance: Some(-credit),
        ..Default::default()
    };
    mount(server, "GET", "/v1/customers/cus_joiner", &customer, 1).await;
}

async fn balance_debits(server: &MockServer) {
    let debit = stripe::CustomerBalanceTransaction {
        id: "cbtxn_refund".parse().unwrap(),
        customer: stripe::Expandable::Id("cus_joiner".parse().unwrap()),
        ..Default::default()
    };
    mount(
        server,
        "POST",
        "/v1/customers/cus_joiner/balance_transactions",
        &debit,
        1,
    )
    .await;
}

/// The joiner's customer has `subscriptions`; each is cancelled as `ended`.
async fn customer_with(server: &MockServer, subscriptions: Vec<stripe::Subscription>) {
    // Each is read again under its guard before it ends.
    for subscription in &subscriptions {
        let route = format!("/v1/subscriptions/{}", subscription.id);
        mount(server, "GET", &route, subscription, 1).await;
    }
    mount(
        server,
        "GET",
        "/v1/subscriptions",
        &listing(subscriptions),
        1,
    )
    .await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_active_plan_ends_with_its_unused_time_refunded_to_the_card(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    customer_with(
        &server,
        vec![plan(
            "sub_personal",
            stripe::SubscriptionStatus::Active,
            None,
        )],
    )
    .await;
    mount(
        &server,
        "DELETE",
        "/v1/subscriptions/sub_personal",
        &cancelled("sub_personal"),
        1,
    )
    .await;
    // Half of the $40 period was unused: Stripe credits $20 once the
    // cancellation's draft invoice is finalized.
    let draft = final_invoice(stripe::InvoiceStatus::Draft, 2000);
    mount(&server, "GET", "/v1/invoices/in_final", &draft, 1).await;
    let finalized = final_invoice(stripe::InvoiceStatus::Paid, 2000);
    mount(
        &server,
        "POST",
        "/v1/invoices/in_final/finalize",
        &finalized,
        1,
    )
    .await;
    credit_balance(&server, 2000).await;
    mount(
        &server,
        "GET",
        "/v1/invoices",
        &listing(vec![paid("ch_paid", 4000)]),
        1,
    )
    .await;
    let refund = stripe::Refund {
        id: "re_unused".parse().unwrap(),
        amount: 2000,
        ..Default::default()
    };
    mount(&server, "POST", "/v1/refunds", &refund, 1).await;
    balance_debits(&server).await;

    let ended = repo(&server, pool)
        .end_personal_subscriptions(&"cus_joiner".parse().unwrap())
        .await
        .unwrap();

    assert_eq!(ended, vec!["sub_personal"]);
    let requests = sent(&server).await;
    let writes: Vec<&Request> = requests.iter().filter(|(verb, ..)| verb != "GET").collect();
    assert_eq!(
        writes,
        vec![
            &(
                "DELETE".to_string(),
                "/v1/subscriptions/sub_personal?invoice_now=true&prorate=true".to_string(),
                vec![],
                true,
            ),
            &(
                "POST".to_string(),
                "/v1/invoices/in_final/finalize".to_string(),
                vec![],
                true,
            ),
            &(
                "POST".to_string(),
                "/v1/refunds".to_string(),
                fields(&[
                    ("amount", "2000"),
                    ("charge", "ch_paid"),
                    ("metadata[personal_plan_ended]", "sub_personal"),
                ]),
                true,
            ),
            &(
                "POST".to_string(),
                "/v1/customers/cus_joiner/balance_transactions".to_string(),
                fields(&[
                    ("amount", "2000"),
                    ("currency", "usd"),
                    ("description", "Unused plan time refunded to card"),
                    ("metadata[personal_plan_ended]", "sub_personal"),
                ]),
                true,
            ),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_trial_ends_without_a_refund_and_a_team_subscription_is_left_alone(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    customer_with(
        &server,
        vec![
            plan("sub_trial", stripe::SubscriptionStatus::Trialing, None),
            plan(
                "sub_team",
                stripe::SubscriptionStatus::Active,
                Some("00000000-0000-0000-0000-000000000001"),
            ),
        ],
    )
    .await;
    mount(
        &server,
        "DELETE",
        "/v1/subscriptions/sub_trial",
        &plan("sub_trial", stripe::SubscriptionStatus::Canceled, None),
        1,
    )
    .await;

    let ended = repo(&server, pool)
        .end_personal_subscriptions(&"cus_joiner".parse().unwrap())
        .await
        .unwrap();

    assert_eq!(ended, vec!["sub_trial"]);
    let writes: Vec<Request> = sent(&server)
        .await
        .into_iter()
        .filter(|(verb, ..)| verb != "GET")
        .collect();
    assert_eq!(
        writes,
        vec![(
            "DELETE".to_string(),
            "/v1/subscriptions/sub_trial".to_string(),
            vec![],
            true,
        )]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_refund_that_fails_part_way_still_takes_what_was_refunded_off_the_balance(
    pool: sqlx::PgPool,
) {
    let server = MockServer::start().await;
    customer_with(
        &server,
        vec![plan(
            "sub_personal",
            stripe::SubscriptionStatus::Active,
            None,
        )],
    )
    .await;
    mount(
        &server,
        "DELETE",
        "/v1/subscriptions/sub_personal",
        &cancelled("sub_personal"),
        1,
    )
    .await;
    let finalized = final_invoice(stripe::InvoiceStatus::Paid, 3000);
    mount(&server, "GET", "/v1/invoices/in_final", &finalized, 1).await;
    credit_balance(&server, 3000).await;
    // $30 owed over two charges; the second refund fails.
    mount(
        &server,
        "GET",
        "/v1/invoices",
        &listing(vec![paid("ch_newer", 2000), paid("ch_older", 4000)]),
        1,
    )
    .await;
    let refund = stripe::Refund {
        id: "re_newer".parse().unwrap(),
        amount: 2000,
        ..Default::default()
    };
    Mock::given(method("POST"))
        .and(path("/v1/refunds"))
        .and(wiremock::matchers::body_string_contains("ch_older"))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .mount(&server)
        .await;
    mount(&server, "POST", "/v1/refunds", &refund, 2).await;
    balance_debits(&server).await;

    let ended = repo(&server, pool)
        .end_personal_subscriptions(&"cus_joiner".parse().unwrap())
        .await
        .unwrap();

    assert_eq!(ended, vec!["sub_personal"]);
    let debits: Vec<Request> = sent(&server)
        .await
        .into_iter()
        .filter(|(_, path, ..)| path.ends_with("/balance_transactions"))
        .collect();
    assert_eq!(debits.len(), 1);
    assert!(
        debits[0]
            .2
            .contains(&("amount".to_string(), "2000".to_string()))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_older_invoice_is_never_refunded_as_the_unused_time(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    customer_with(
        &server,
        vec![plan(
            "sub_personal",
            stripe::SubscriptionStatus::Active,
            None,
        )],
    )
    .await;
    mount(
        &server,
        "DELETE",
        "/v1/subscriptions/sub_personal",
        &cancelled("sub_personal"),
        1,
    )
    .await;
    // The cancellation invoiced nothing: the latest invoice is from before it.
    let older = stripe::Invoice {
        created: Some(CANCELED_AT - 86_400),
        ..final_invoice(stripe::InvoiceStatus::Paid, 2000)
    };
    mount(&server, "GET", "/v1/invoices/in_final", &older, 1).await;

    let ended = repo(&server, pool)
        .end_personal_subscriptions(&"cus_joiner".parse().unwrap())
        .await
        .unwrap();

    assert_eq!(ended, vec!["sub_personal"]);
    let writes: Vec<Request> = sent(&server)
        .await
        .into_iter()
        .filter(|(verb, ..)| verb != "GET")
        .collect();
    assert_eq!(writes.len(), 1, "only the cancellation: {writes:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_another_join_already_ended_is_not_ended_or_refunded_again(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    // The listing still shows it active, but by the time this call holds
    // the plan's guard, another join has ended it.
    mount(
        &server,
        "GET",
        "/v1/subscriptions",
        &listing(vec![plan(
            "sub_personal",
            stripe::SubscriptionStatus::Active,
            None,
        )]),
        1,
    )
    .await;
    mount(
        &server,
        "GET",
        "/v1/subscriptions/sub_personal",
        &cancelled("sub_personal"),
        1,
    )
    .await;

    repo(&server, pool)
        .end_personal_subscriptions(&"cus_joiner".parse().unwrap())
        .await
        .unwrap();

    let writes: Vec<Request> = sent(&server)
        .await
        .into_iter()
        .filter(|(verb, ..)| verb != "GET")
        .collect();
    assert!(writes.is_empty(), "{writes:?}");
}
