use super::*;
use crate::customer_repo::test::{form, item, mount, repo, subscription, subscription_update};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use serde_json::json;
use std::str::FromStr;
use wiremock::MockServer;

fn items_page(data: Vec<stripe::SubscriptionItem>) -> stripe::List<stripe::SubscriptionItem> {
    stripe::List {
        data,
        has_more: false,
        total_count: None,
        url: "/v1/subscription_items".into(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_computer_item_bills_its_own_price_with_the_computer_id(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let sub = subscription();
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;

    repo(&server, pool)
        .add_computer_item(
            &sub.id,
            &stripe::PriceId::from_str("price_c1").unwrap(),
            "computer-1",
            vec![ItemQuantityChange {
                price_id: stripe::PriceId::from_str("price_pro").unwrap(),
                delta: 1,
            }],
            ItemProration::InvoiceNow,
            "computer-add:computer-1",
        )
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    let updates = subscription_update(&requests);
    assert_eq!(updates.len(), 1);
    assert_eq!(
        form(updates[0]),
        HashMap::from([
            ("items[0][price]".to_string(), "price_c1".to_string()),
            ("items[0][quantity]".to_string(), "1".to_string()),
            (
                "items[0][metadata][computer_id]".to_string(),
                "computer-1".to_string()
            ),
            ("items[1][id]".to_string(), "si_pro".to_string()),
            ("items[1][quantity]".to_string(), "3".to_string()),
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
                "computer-add:computer-1".to_string()
            ),
        ])
    );
    assert_eq!(
        updates[0].headers.get("Idempotency-Key").unwrap(),
        "computer-add:computer-1"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_computer_price_copies_the_catalog_price_with_the_computer_id(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let base = stripe::Price {
        id: "price_standard".parse().unwrap(),
        currency: Some(stripe::Currency::USD),
        product: Some(stripe::Expandable::Id("prod_computer".parse().unwrap())),
        unit_amount: Some(4900),
        nickname: Some("Standard computer".to_owned()),
        recurring: Some(stripe::Recurring {
            interval: stripe::RecurringInterval::Month,
            interval_count: 1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let created = stripe::Price {
        id: "price_c1".parse().unwrap(),
        ..base.clone()
    };
    mount(&server, "GET", "/v1/prices/price_standard", &base, 1).await;
    mount(&server, "POST", "/v1/prices", &created, 1).await;

    let price = repo(&server, pool)
        .create_computer_price(
            &stripe::PriceId::from_str("price_standard").unwrap(),
            "computer-1",
            "computer-price:computer-1",
        )
        .await
        .unwrap();

    assert_eq!(price.as_str(), "price_c1");
    let requests = server.received_requests().await.unwrap();
    let post = requests
        .iter()
        .find(|request| request.method.as_str() == "POST")
        .unwrap();
    assert_eq!(
        form(post),
        HashMap::from([
            ("currency".to_string(), "usd".to_string()),
            ("product".to_string(), "prod_computer".to_string()),
            ("unit_amount".to_string(), "4900".to_string()),
            ("recurring[interval]".to_string(), "month".to_string()),
            ("recurring[interval_count]".to_string(), "1".to_string()),
            ("nickname".to_string(), "Standard computer".to_string()),
            (
                "metadata[computer_id]".to_string(),
                "computer-1".to_string()
            ),
        ])
    );
    assert_eq!(
        post.headers.get("Idempotency-Key").unwrap(),
        "computer-price:computer-1"
    );
}

/// Catalog prices never change, so the second computer's price is copied
/// from the one read for the first, without reading it again.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_catalog_price_is_read_once_per_process(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let base = stripe::Price {
        id: "price_standard".parse().unwrap(),
        currency: Some(stripe::Currency::USD),
        product: Some(stripe::Expandable::Id("prod_computer".parse().unwrap())),
        unit_amount: Some(4900),
        recurring: Some(stripe::Recurring {
            interval: stripe::RecurringInterval::Month,
            interval_count: 1,
            ..Default::default()
        }),
        ..Default::default()
    };
    mount(&server, "GET", "/v1/prices/price_standard", &base, 1).await;
    mount(
        &server,
        "POST",
        "/v1/prices",
        &stripe::Price {
            id: "price_c1".parse().unwrap(),
            ..base.clone()
        },
        1,
    )
    .await;
    let repo = repo(&server, pool);

    for computer in ["computer-1", "computer-2"] {
        repo.create_computer_price(
            &stripe::PriceId::from_str("price_standard").unwrap(),
            computer,
            &format!("computer-price:{computer}"),
        )
        .await
        .unwrap();
    }
    let info =
        crate::sdk_domain::customer_repo::CustomerRepository::<stripe_sdk_types::StripeSdk>::price(
            &repo,
            &stripe::PriceId::from_str("price_standard").unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(info.amount, 4900);
    let requests = server.received_requests().await.unwrap();
    let reads = requests
        .iter()
        .filter(|request| request.url.path() == "/v1/prices/price_standard")
        .count();
    assert_eq!(reads, 1);
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.method.as_str() == "POST")
            .count(),
        2
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn removing_a_computer_item_deletes_it_without_proration(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    let mut computer_item = item("si_c1", "price_c1", 1);
    computer_item.metadata = Some(HashMap::from([(
        COMPUTER_ID_KEY.to_owned(),
        "computer-1".to_owned(),
    )]));
    sub.items.data.push(computer_item);
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(&server, "POST", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(
        &server,
        "POST",
        "/v1/prices/price_c1",
        &stripe::Price {
            id: "price_c1".parse().unwrap(),
            ..Default::default()
        },
        1,
    )
    .await;
    mount(
        &server,
        "GET",
        "/v1/subscription_items",
        &items_page(sub.items.data.clone()),
        1,
    )
    .await;

    let removal = repo(&server, pool)
        .remove_subscription_item(&sub.id, &"si_c1".parse().unwrap(), "computer-remove:7")
        .await
        .unwrap();

    assert_eq!(removal, ItemRemoval::Removed);
    let requests = server.received_requests().await.unwrap();
    let update = form(subscription_update(&requests)[0]);
    assert_eq!(update["items[0][id]"], "si_c1");
    assert_eq!(update["items[0][deleted]"], "true");
    assert_eq!(update["proration_behavior"], "none");
    // The computer's own price bills nothing any more: it is archived.
    let archive = requests
        .iter()
        .find(|request| request.url.path() == "/v1/prices/price_c1")
        .expect("the computer's price is archived");
    assert_eq!(form(archive)["active"], "false");
}

/// Edge case (e): an item, or a whole subscription, that is already gone
/// counts as removed instead of failing forever.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn removing_an_item_that_is_already_gone_succeeds_without_an_update(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let sub = subscription();
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    mount(
        &server,
        "GET",
        "/v1/subscription_items",
        &items_page(sub.items.data.clone()),
        1,
    )
    .await;
    let repo = repo(&server, pool);

    let removal = repo
        .remove_subscription_item(&sub.id, &"si_gone".parse().unwrap(), "computer-remove:8")
        .await
        .unwrap();
    assert_eq!(removal, ItemRemoval::AlreadyGone);

    let ended_server = MockServer::start().await;
    let mut ended = subscription();
    ended.status = stripe::SubscriptionStatus::Canceled;
    mount(
        &ended_server,
        "GET",
        "/v1/subscriptions/sub_team",
        &ended,
        1,
    )
    .await;
    let ended_repo = CustomerRepositoryImpl {
        client: Arc::new(stripe::Client::from_url(
            ended_server.uri().as_str(),
            "sk_test",
        )),
        ..repo.clone()
    };
    assert_eq!(
        ended_repo
            .remove_subscription_item(&sub.id, &"si_max".parse().unwrap(), "computer-remove:9")
            .await
            .unwrap(),
        ItemRemoval::AlreadyGone
    );

    let requests = server.received_requests().await.unwrap();
    assert!(subscription_update(&requests).is_empty());
    let requests = ended_server.received_requests().await.unwrap();
    assert!(subscription_update(&requests).is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subscription_items_name_their_computer_from_item_or_price_metadata(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut tagged = item("si_c1", "price_c1", 1);
    tagged.metadata = Some(HashMap::from([(
        COMPUTER_ID_KEY.to_owned(),
        "computer-1".to_owned(),
    )]));
    let mut priced = item("si_c2", "price_c2", 1);
    if let Some(price) = priced.price.as_mut() {
        price.metadata = Some(HashMap::from([(
            COMPUTER_ID_KEY.to_owned(),
            "computer-2".to_owned(),
        )]));
    }
    mount(
        &server,
        "GET",
        "/v1/subscription_items",
        &items_page(vec![tagged, priced, item("si_pro", "price_pro", 2)]),
        1,
    )
    .await;

    let items = repo(&server, pool)
        .subscription_items(&"sub_team".parse().unwrap())
        .await
        .unwrap();

    assert_eq!(
        items
            .iter()
            .map(|item| (item.id.as_str(), item.computer_id.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            ("si_c1", Some("computer-1")),
            ("si_c2", Some("computer-2")),
            ("si_pro", None),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_empty_page_that_claims_more_items_is_an_error(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut empty = items_page(vec![]);
    empty.has_more = true;
    mount(&server, "GET", "/v1/subscription_items", &empty, 1).await;

    let listed = repo(&server, pool)
        .subscription_items(&"sub_team".parse().unwrap())
        .await;

    assert!(listed.is_err());
    // Read once, never looped on.
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

/// A change whose outcome stayed unknown is applied when its marker landed,
/// and abandoned otherwise, so no later replay can charge it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn settling_an_unknown_change_abandons_it_unless_its_marker_landed(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.metadata
        .insert(ITEM_CHANGE_KEY.to_owned(), "computer-add:landed".to_owned());
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;
    let repo = repo(&server, pool.clone());
    // One pending change per subscription at a time, as in production.
    for (key, expected) in [
        ("computer-add:landed", ItemChangeSettlement::Applied),
        ("computer-add:lost", ItemChangeSettlement::NotApplied),
    ] {
        sqlx::query!(
            "INSERT INTO subscription_item_change (idempotency_key, subscription_id, path, request) VALUES ($1, 'sub_team', '/subscriptions/sub_team', $2)",
            key,
            json!({"items": [{"price": "price_c1", "quantity": 1}], "metadata": {"macro_item_change": key}}),
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            repo.settle_item_change(key, None).await.unwrap(),
            expected,
            "{key}"
        );
    }
    assert_eq!(
        repo.settle_item_change("computer-add:never-sent", None)
            .await
            .unwrap(),
        ItemChangeSettlement::NotApplied
    );

    assert!(matches!(
        repo.replay_item_change("computer-add:lost").await,
        Err(CustomerError::ItemChangeAbandoned)
    ));
    let requests = server.received_requests().await.unwrap();
    assert!(subscription_update(&requests).is_empty());
}

/// Computers are for paying teams: a trialing subscription never gains a
/// computer item, so nothing is sent to Stripe.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_trialing_subscription_refuses_a_computer_item(pool: sqlx::PgPool) {
    let server = MockServer::start().await;
    let mut sub = subscription();
    sub.status = stripe::SubscriptionStatus::Trialing;
    mount(&server, "GET", "/v1/subscriptions/sub_team", &sub, 1).await;

    let result = repo(&server, pool)
        .add_computer_item(
            &sub.id,
            &stripe::PriceId::from_str("price_c1").unwrap(),
            "computer-1",
            vec![],
            ItemProration::InvoiceNow,
            "computer-add:trial",
        )
        .await;

    assert!(
        matches!(result, Err(CustomerError::SubscriptionTrialing)),
        "{result:?}"
    );
    let requests = server.received_requests().await.unwrap();
    assert!(subscription_update(&requests).is_empty());
}

#[test]
fn the_items_own_computer_id_wins_over_its_prices() {
    let on_both = stripe::SubscriptionItem {
        metadata: Some(HashMap::from([(
            "computer_id".to_owned(),
            "computer-item".to_owned(),
        )])),
        price: Some(stripe::Price {
            metadata: Some(HashMap::from([(
                "computer_id".to_owned(),
                "computer-price".to_owned(),
            )])),
            ..Default::default()
        }),
        ..Default::default()
    };
    let on_price = stripe::SubscriptionItem {
        price: Some(stripe::Price {
            metadata: Some(HashMap::from([(
                "computer_id".to_owned(),
                "computer-price".to_owned(),
            )])),
            ..Default::default()
        }),
        ..Default::default()
    };
    let on_neither = stripe::SubscriptionItem {
        metadata: Some(HashMap::from([("other".to_owned(), "x".to_owned())])),
        price: Some(stripe::Price::default()),
        ..Default::default()
    };

    assert_eq!(item_computer_id(&on_both), Some("computer-item"));
    assert_eq!(item_computer_id(&on_price), Some("computer-price"));
    assert_eq!(item_computer_id(&on_neither), None);
}
