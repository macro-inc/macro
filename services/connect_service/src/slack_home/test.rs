use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use http_body_util::BodyExt as _;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt as _;
use url::Url;
use uuid::Uuid;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header as header_matcher, method, path},
};
use zeroize::Zeroizing;

use super::{
    Bots, SlackHomes, link_hash, store::test::seed_connection, store::test::seed_customer,
};
use crate::{
    AppState,
    domain::{
        Error, GrantCipher, Service,
        oauth::{OAuthService, SlackBot, SlackHome as _},
    },
    outbound::{EnvelopeCipher, LocalKeyWrapper, PostgresRepository, slack::SlackApi},
    router,
    test_support::TestDatabase,
};

const WINDOW: Duration = Duration::from_millis(400);

/// A bot source that hands out one bot per connection it was given, and
/// remembers what it was told to forget.
#[derive(Default)]
struct FakeBots {
    bots: Mutex<HashMap<(Uuid, String), Uuid>>,
    forgotten: Mutex<Vec<Uuid>>,
}

impl FakeBots {
    fn add(&self, customer_id: Uuid, user_id: &str, connection_id: Uuid) {
        self.bots
            .lock()
            .unwrap()
            .insert((customer_id, user_id.to_owned()), connection_id);
    }
}

fn bot(connection_id: Uuid) -> SlackBot {
    SlackBot {
        connection_id,
        team_id: "T1".into(),
        slack_user_id: "U1".into(),
        token: Zeroizing::new("xoxb-test".into()),
    }
}

#[async_trait::async_trait]
impl Bots for FakeBots {
    async fn slack_bot(&self, customer_id: Uuid, user_id: &str) -> Result<Option<SlackBot>, Error> {
        Ok(self
            .bots
            .lock()
            .unwrap()
            .get(&(customer_id, user_id.to_owned()))
            .copied()
            .map(bot))
    }

    async fn forget_slack_bot(&self, connection_id: Uuid) -> Result<(), Error> {
        self.forgotten.lock().unwrap().push(connection_id);
        Ok(())
    }
}

struct Fixture {
    database: TestDatabase,
    slack: MockServer,
    bots: Arc<FakeBots>,
    homes: SlackHomes,
    customer: Uuid,
    connection: Uuid,
}

impl Fixture {
    async fn new(answer: Value) -> Self {
        let database = TestDatabase::new().await;
        let slack = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/views.publish"))
            .and(header_matcher("authorization", "Bearer xoxb-test"))
            .respond_with(ResponseTemplate::new(200).set_body_json(answer))
            .mount(&slack)
            .await;
        let bots = Arc::new(FakeBots::default());
        let homes = SlackHomes::with_window(
            database.pool().clone(),
            SlackApi::with_base_url(Url::parse(&slack.uri()).unwrap()).unwrap(),
            bots.clone(),
            &Url::parse("https://connect.example/").unwrap(),
            WINDOW,
        );
        let customer = seed_customer(database.pool(), "Macro <&>").await;
        let connection = seed_connection(database.pool(), customer, "user-a", "slack").await;
        bots.add(customer, "user-a", connection);
        Self {
            database,
            slack,
            bots,
            homes,
            customer,
            connection,
        }
    }

    fn pool(&self) -> &PgPool {
        self.database.pool()
    }

    /// The `views.publish` calls Slack got, as their form fields.
    async fn publishes(&self) -> Vec<HashMap<String, String>> {
        self.slack
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .map(|request| {
                url::form_urlencoded::parse(&request.body)
                    .into_owned()
                    .collect()
            })
            .collect()
    }

    async fn wait_for_publishes(&self, count: usize) -> Vec<HashMap<String, String>> {
        for _ in 0..100 {
            let publishes = self.publishes().await;
            if publishes.len() >= count {
                return publishes;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("Slack got fewer than {count} publishes");
    }
}

fn view(fields: &HashMap<String, String>) -> Value {
    serde_json::from_str(&fields["view"]).unwrap()
}

#[expect(
    clippy::disallowed_methods,
    reason = "tests read Connect's own database with runtime-checked queries"
)]
async fn stored_link_hash(pool: &PgPool, connection_id: Uuid) -> Option<Vec<u8>> {
    sqlx::query_scalar("SELECT disconnect_link_hash FROM slack_homes WHERE connection_id = $1")
        .bind(connection_id)
        .fetch_optional(pool)
        .await
        .unwrap()
}

fn disconnect_url(view: &Value) -> String {
    view["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|block| block["type"] == "actions")
        .unwrap()["elements"][0]["url"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn connected_publishes_the_home_with_a_fresh_disconnect_link() {
    let fixture = Fixture::new(serde_json::json!({"ok": true})).await;
    fixture.homes.connected(fixture.customer, "user-a".into());
    let publishes = fixture.wait_for_publishes(1).await;
    assert_eq!(publishes[0]["user_id"], "U1");
    let view = view(&publishes[0]);
    assert_eq!(view["type"], "home");
    assert!(view.to_string().contains("Macro &lt;&amp;&gt;"));
    let url = disconnect_url(&view);
    let link = url
        .strip_prefix("https://connect.example/v1/slack/home/")
        .unwrap();
    assert_eq!(link.len(), 43);
    for _ in 0..50 {
        if stored_link_hash(fixture.pool(), fixture.connection)
            .await
            .is_some()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        stored_link_hash(fixture.pool(), fixture.connection).await,
        Some(link_hash(link).to_vec())
    );
}

#[tokio::test]
async fn a_burst_of_calls_publishes_at_most_twice_and_ends_on_the_latest() {
    let fixture = Fixture::new(serde_json::json!({"ok": true})).await;
    for tool in [
        "list_channels",
        "read_channel",
        "read_thread",
        "send_message",
    ] {
        fixture
            .homes
            .store()
            .record_call(fixture.customer, "user-a", "slack", tool, true)
            .await
            .unwrap();
        fixture.homes.refresh(fixture.customer, "user-a".into());
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    tokio::time::sleep(WINDOW * 3).await;
    let publishes = fixture.publishes().await;
    assert!(
        (1..=2).contains(&publishes.len()),
        "{} publishes",
        publishes.len()
    );
    let last = view(publishes.last().unwrap()).to_string();
    assert!(last.contains("Send message"), "{last}");
    assert!(last.contains("List channels"), "{last}");
}

#[tokio::test]
async fn a_slack_call_is_recorded_and_refreshes_the_home() {
    let fixture = Fixture::new(serde_json::json!({"ok": true})).await;
    fixture
        .homes
        .record_call(fixture.customer, "user-a", "slack", "send_message", false);
    let publishes = fixture.wait_for_publishes(1).await;
    let view = view(&publishes[0]).to_string();
    assert!(view.contains("*Send message*: failed"), "{view}");
}

#[tokio::test]
async fn calls_to_other_apps_are_recorded_without_a_publish() {
    let fixture = Fixture::new(serde_json::json!({"ok": true})).await;
    seed_connection(fixture.pool(), fixture.customer, "user-a", "google_drive").await;
    fixture
        .homes
        .record_call(fixture.customer, "user-a", "google_drive", "get_file", true);
    tokio::time::sleep(WINDOW).await;
    assert!(fixture.publishes().await.is_empty());
}

#[tokio::test]
async fn an_uninstalled_app_forgets_the_bot() {
    let fixture = Fixture::new(serde_json::json!({"ok": false, "error": "token_revoked"})).await;
    fixture.homes.refresh(fixture.customer, "user-a".into());
    fixture.wait_for_publishes(1).await;
    for _ in 0..50 {
        if !fixture.bots.forgotten.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        *fixture.bots.forgotten.lock().unwrap(),
        [fixture.connection]
    );
    assert_eq!(
        stored_link_hash(fixture.pool(), fixture.connection).await,
        None
    );
}

#[tokio::test]
async fn without_a_bot_there_is_no_home() {
    let fixture = Fixture::new(serde_json::json!({"ok": true})).await;
    fixture.homes.refresh(fixture.customer, "user-b".into());
    tokio::time::sleep(WINDOW).await;
    assert!(fixture.publishes().await.is_empty());
}

#[tokio::test]
async fn disconnecting_publishes_the_disconnected_home_before_it_returns() {
    let fixture = Fixture::new(serde_json::json!({"ok": true})).await;
    fixture
        .homes
        .disconnecting(fixture.customer, &bot(fixture.connection))
        .await;
    // Done when it returns: the disconnect deletes the bot after this.
    let publishes = fixture.publishes().await;
    assert_eq!(publishes.len(), 1);
    assert_eq!(publishes[0]["user_id"], "U1");
    let view = view(&publishes[0]).to_string();
    assert!(
        view.contains("Disconnected from *Macro &lt;&amp;&gt;*"),
        "{view}"
    );
    assert!(!view.contains("actions"));
}

async fn pages_router(pool: PgPool, homes: SlackHomes) -> axum::Router {
    let repository = Arc::new(PostgresRepository::new(pool));
    let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
    )));
    let oauth = Arc::new(
        OAuthService::new(
            repository.clone(),
            cipher,
            Arc::new(crate::outbound::oauth::VendorOAuth::new().unwrap()),
            &[],
            Url::parse("https://connect.example").unwrap(),
            HashMap::new(),
        )
        .with_slack_home(Arc::new(homes.clone())),
    );
    router(AppState {
        apps: &[],
        service: Arc::new(Service::new(repository)),
        oauth,
        mcp_http: crate::outbound::mcp::VendorMcp::new().unwrap(),
        google_drive: crate::outbound::google_drive::GoogleDriveApi::new().unwrap(),
        google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
        slack: SlackApi::new().unwrap(),
        autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
        highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
        admin: None,
        mailer: None,
        signup_daily_limit: None,
    })
    .layer(axum::Extension(homes))
}

async fn page(router: &axum::Router, method: Method, uri: &str) -> (StatusCode, String) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[expect(
    clippy::disallowed_methods,
    reason = "tests read Connect's own database with runtime-checked queries"
)]
async fn connection_exists(pool: &PgPool, connection_id: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM connections WHERE id = $1)")
        .bind(connection_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_disconnect_link_confirms_on_get_and_disconnects_on_post() {
    let fixture = Fixture::new(serde_json::json!({"ok": true})).await;
    let router = pages_router(fixture.pool().clone(), fixture.homes.clone()).await;
    let link = "a".repeat(43);
    fixture
        .homes
        .store()
        .set_link(fixture.connection, &link_hash(&link))
        .await
        .unwrap();
    let uri = format!("/v1/slack/home/{link}");

    let (status, body) = page(&router, Method::GET, &uri).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains("Disconnect Slack from Macro &lt;&amp;&gt;?"),
        "{body}"
    );
    assert!(body.contains(r#"<form method="post">"#));
    assert!(connection_exists(fixture.pool(), fixture.connection).await);

    let (status, body) = page(&router, Method::POST, &uri).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains("Slack is no longer connected to Macro &lt;&amp;&gt;"),
        "{body}"
    );
    assert!(!connection_exists(fixture.pool(), fixture.connection).await);

    let (status, body) = page(&router, Method::POST, &uri).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.contains("This link is no longer valid"));
}

#[tokio::test]
async fn an_unknown_link_is_a_404_that_disconnects_nothing() {
    let fixture = Fixture::new(serde_json::json!({"ok": true})).await;
    let router = pages_router(fixture.pool().clone(), fixture.homes.clone()).await;
    fixture
        .homes
        .store()
        .set_link(fixture.connection, &link_hash(&"a".repeat(43)))
        .await
        .unwrap();
    for uri in [
        format!("/v1/slack/home/{}", "b".repeat(43)),
        "/v1/slack/home/short".to_owned(),
    ] {
        for method in [Method::GET, Method::POST] {
            let (status, body) = page(&router, method, &uri).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            assert!(body.contains("This link is no longer valid"));
        }
    }
    assert!(connection_exists(fixture.pool(), fixture.connection).await);
}
