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

/// The joiner's customer has `subscriptions`; each is cancelled as `ended`.
async fn customer_with(server: &MockServer, subscriptions: Vec<stripe::Subscription>) {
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
    let ended = stripe::Subscription {
        latest_invoice: Some(stripe::Expandable::Id("in_final".parse().unwrap())),
        ..plan("sub_personal", stripe::SubscriptionStatus::Canceled, None)
    };
    mount(
        &server,
        "DELETE",
        "/v1/subscriptions/sub_personal",
        &ended,
        1,
    )
    .await;
    // Half of the $40 period was unused: Stripe credits $20.
    let final_invoice = stripe::Invoice {
        id: "in_final".parse().unwrap(),
        total: Some(-2000),
        currency: Some(stripe::Currency::USD),
        ..Default::default()
    };
    mount(&server, "GET", "/v1/invoices/in_final", &final_invoice, 1).await;
    let customer = stripe::Customer {
        id: "cus_joiner".parse().unwrap(),
        balance: Some(-2000),
        ..Default::default()
    };
    mount(&server, "GET", "/v1/customers/cus_joiner", &customer, 1).await;
    let paid = stripe::Invoice {
        id: "in_paid".parse().unwrap(),
        charge: Some(stripe::Expandable::Object(Box::new(stripe::Charge {
            id: "ch_paid".parse().unwrap(),
            amount: 4000,
            amount_refunded: 0,
            ..Default::default()
        }))),
        ..Default::default()
    };
    mount(&server, "GET", "/v1/invoices", &listing(vec![paid]), 1).await;
    let refund = stripe::Refund {
        id: "re_unused".parse().unwrap(),
        amount: 2000,
        ..Default::default()
    };
    mount(&server, "POST", "/v1/refunds", &refund, 1).await;
    let debit = stripe::CustomerBalanceTransaction {
        id: "cbtxn_refund".parse().unwrap(),
        amount: 2000,
        customer: stripe::Expandable::Id("cus_joiner".parse().unwrap()),
        ..Default::default()
    };
    mount(
        &server,
        "POST",
        "/v1/customers/cus_joiner/balance_transactions",
        &debit,
        1,
    )
    .await;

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
async fn a_failed_refund_still_ends_the_plan(pool: sqlx::PgPool) {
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
    let ended = stripe::Subscription {
        latest_invoice: Some(stripe::Expandable::Id("in_final".parse().unwrap())),
        ..plan("sub_personal", stripe::SubscriptionStatus::Canceled, None)
    };
    mount(
        &server,
        "DELETE",
        "/v1/subscriptions/sub_personal",
        &ended,
        1,
    )
    .await;
    // Reading the final invoice fails: the credit stays on the balance.
    Mock::given(method("GET"))
        .and(path("/v1/invoices/in_final"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    let ended = repo(&server, pool)
        .end_personal_subscriptions(&"cus_joiner".parse().unwrap())
        .await
        .unwrap();

    assert_eq!(ended, vec!["sub_personal"]);
}
