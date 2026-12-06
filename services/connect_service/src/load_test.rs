//! Cutover load: hundreds of users refresh rotating grants while using the MCP gateway.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::Utc;
use connect_registry::{App, Status, all_apps};
use connect_vendor_mock::{MockVendor, load_profile};
use futures::{StreamExt as _, stream};
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use sqlx::Row as _;
use tower::ServiceExt as _;
use url::Url;
use uuid::Uuid;

use crate::{
    AppState,
    domain::{Envelope, GrantCipher, Repository as _, Service, oauth::OAuthService},
    outbound::{
        EnvelopeCipher, LocalKeyWrapper, PostgresRepository, google_drive::GoogleDriveApi,
        mcp::VendorMcp, oauth::VendorOAuth,
    },
    router,
    test_support::TestDatabase,
};

// A cutover-sized sample exercises contention without needing thousands of test databases.
const USERS: usize = 300;
// Fifty simultaneous consent flows keep setup bounded before the refresh burst.
const CONNECT_BATCH: usize = 50;
// Five requests per user overlap an export of the same expiring grant.
const GATEWAY_CALLS_PER_USER: usize = 5;
// One third disconnect while the remaining users continue using the gateway.
const DISCONNECT_USERS: usize = 100;
// A stalled three-connection pool must fail within the cutover latency budget.
const BURST_LIMIT: Duration = Duration::from_secs(30);
// Ninety-second tokens are short lived but start outside Connect's refresh window.
const TOKEN_LIFETIME: Duration = Duration::from_secs(90);
const APP_ID: &str = "attio";
const PUBLIC_URL: &str = "https://connect.example";
const CUSTOMER_ORIGIN: &str = "https://customer.example";
const REDIRECT_URL: &str = "https://customer.example/done";

struct Answer {
    status: StatusCode,
    body: String,
    location: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

struct Harness {
    mock: MockVendor,
    router: axum::Router,
    key: String,
    customer_id: Uuid,
    cipher: Arc<dyn GrantCipher>,
    database: TestDatabase,
}

impl Harness {
    async fn start() -> Self {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/connect_vendor_mock/tests/fixtures/profiles/acme_dcr.toml");
        let mut profile = load_profile(&path).unwrap();
        profile.token.access_token_lifetime_seconds = Some(TOKEN_LIFETIME.as_secs());
        let mock = MockVendor::start(profile).await.without_rate_limit();
        let mut app: App = all_apps()
            .unwrap()
            .iter()
            .find(|entry| entry.id.as_str() == APP_ID)
            .unwrap()
            .clone();
        app.status = Status::Live;
        app.mcp_url = mock.mcp_url();
        let apps: &'static [App] = Box::leak(vec![app].into_boxed_slice());
        let database = TestDatabase::new().await;
        let repository = Arc::new(PostgresRepository::new(database.pool().clone()));
        let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
            LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
        )));
        let oauth = Arc::new(OAuthService::new(
            repository.clone(),
            cipher.clone(),
            Arc::new(VendorOAuth::new().unwrap()),
            apps,
            Url::parse(PUBLIC_URL).unwrap(),
            HashMap::new(),
        ));
        let router = router(AppState {
            apps,
            service: Arc::new(Service::new(repository.clone())),
            oauth,
            mcp_http: VendorMcp::new().unwrap(),
            google_drive: GoogleDriveApi::with_base_url(Url::parse(&mock.uri()).unwrap()).unwrap(),
            google_apis: crate::outbound::google_rest::GoogleApis::with_base_url(
                Url::parse(&mock.uri()).unwrap(),
            )
            .unwrap(),
            slack: crate::outbound::slack::SlackApi::with_base_url(
                Url::parse(&mock.uri()).unwrap(),
            )
            .unwrap(),
            autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
            highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
            admin: None,
            mailer: None,
            signup_daily_limit: None,
        });
        let key = repository
            .create_customer_with_origins("Macro", &[CUSTOMER_ORIGIN.to_owned()])
            .await
            .unwrap();
        let customer_id = repository.authenticate(&key).await.unwrap();
        Self {
            mock,
            router,
            key: key.as_str().to_owned(),
            customer_id,
            cipher,
            database,
        }
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        Answer {
            status: parts.status,
            body: String::from_utf8_lossy(&body.collect().await.unwrap().to_bytes()).into_owned(),
            location: parts
                .headers
                .get(header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned(),
        }
    }

    fn customer(&self, method: Method, uri: &str) -> axum::http::request::Builder {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
    }

    async fn browse(&self, uri: &str) -> Answer {
        self.send(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
    }

    async fn connect_user(&self, user: usize) {
        let session = self
            .send(
                self.customer(Method::POST, "/v1/connect-sessions")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "external_user_id": format!("user-{user}"),
                            "app_id": APP_ID,
                            "redirect_url": REDIRECT_URL,
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await;
        assert_eq!(
            session.status,
            StatusCode::OK,
            "user-{user} session: {}",
            session.body
        );
        let connect_url = session.json()["connect_url"].as_str().unwrap().to_owned();
        let path = Url::parse(&connect_url).unwrap().path().to_owned();
        let page = self.browse(&path).await;
        assert_eq!(
            page.status,
            StatusCode::SEE_OTHER,
            "user-{user} connect: {}",
            page.body
        );
        let callback = self.mock.consent(&page.location, None).await;
        let callback = Url::parse(&callback).unwrap();
        let answer = self
            .browse(&format!(
                "{}?{}",
                callback.path(),
                callback.query().unwrap()
            ))
            .await;
        assert_eq!(
            answer.status,
            StatusCode::SEE_OTHER,
            "user-{user} callback: {}",
            answer.body
        );
        assert!(
            answer.location.starts_with(REDIRECT_URL)
                && answer.location.contains("status=connected"),
            "user-{user}: {}",
            answer.location
        );
    }

    async fn gateway(&self, user: usize) -> Answer {
        self.send(
            self.customer(Method::POST, &format!("/v1/users/user-{user}/mcp/{APP_ID}"))
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .body(Body::from(
                    json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
                ))
                .unwrap(),
        )
        .await
    }

    async fn export(&self, user: usize) -> Answer {
        self.send(
            self.customer(
                Method::GET,
                &format!("/v1/users/user-{user}/connections/{APP_ID}/token"),
            )
            .body(Body::empty())
            .unwrap(),
        )
        .await
    }

    async fn disconnect(&self, user: usize) -> Answer {
        self.send(
            self.customer(
                Method::DELETE,
                &format!("/v1/users/user-{user}/connections/{APP_ID}"),
            )
            .body(Body::empty())
            .unwrap(),
        )
        .await
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the test ages encrypted grants in its own database"
    )]
    async fn expire_grants(&self) {
        let rows = sqlx::query("SELECT g.connection_id, g.ciphertext, g.nonce, g.encrypted_data_key, g.kms_key_id, g.encryption_version, g.access_token_expires_at FROM grants g JOIN connections c ON c.id = g.connection_id WHERE c.customer_id = $1")
            .bind(self.customer_id).fetch_all(self.database.pool()).await.unwrap();
        assert_eq!(rows.len(), USERS);
        for row in rows {
            let connection_id: Uuid = row.get("connection_id");
            let envelope = Envelope {
                ciphertext: row.get("ciphertext"),
                nonce: row.get("nonce"),
                encrypted_data_key: row.get("encrypted_data_key"),
                kms_key_id: row.get("kms_key_id"),
                encryption_version: row.get("encryption_version"),
                access_token_expires_at: row.get("access_token_expires_at"),
                refresh_by: None,
            };
            let mut grant = self
                .cipher
                .open(self.customer_id, connection_id, &envelope)
                .await
                .unwrap();
            grant.expires_at = Some(Utc::now() - chrono::Duration::seconds(1));
            let envelope = self
                .cipher
                .seal(self.customer_id, connection_id, &grant)
                .await
                .unwrap();
            sqlx::query("UPDATE grants SET ciphertext = $2, nonce = $3, encrypted_data_key = $4, kms_key_id = $5, encryption_version = $6, access_token_expires_at = $7 WHERE connection_id = $1")
                .bind(connection_id).bind(&envelope.ciphertext).bind(&envelope.nonce)
                .bind(&envelope.encrypted_data_key).bind(&envelope.kms_key_id)
                .bind(envelope.encryption_version).bind(envelope.access_token_expires_at)
                .execute(self.database.pool()).await.unwrap();
        }
        self.mock.advance(TOKEN_LIFETIME);
    }
}

/// Proves a small pool serves a cutover burst with one refresh per rotating grant.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn cutover_load() {
    let harness = Harness::start().await;
    let harness = &harness;
    stream::iter(0..USERS)
        .map(|user| harness.connect_user(user))
        .buffer_unordered(CONNECT_BATCH)
        .collect::<Vec<_>>()
        .await;
    assert_eq!(harness.mock.recorded().code_exchanges as usize, USERS);
    harness.expire_grants().await;

    let started = Instant::now();
    let results = tokio::time::timeout(
        BURST_LIMIT,
        stream::iter(0..USERS * (GATEWAY_CALLS_PER_USER + 1))
            .map(|index| async move {
                let user = index / (GATEWAY_CALLS_PER_USER + 1);
                let export = index % (GATEWAY_CALLS_PER_USER + 1) == GATEWAY_CALLS_PER_USER;
                let answer = if export {
                    harness.export(user).await
                } else {
                    harness.gateway(user).await
                };
                (user, export, answer)
            })
            .buffer_unordered(USERS * (GATEWAY_CALLS_PER_USER + 1))
            .collect::<Vec<_>>(),
    )
    .await
    .expect("cutover burst exceeded 30 seconds");
    let elapsed = started.elapsed();
    let failures: Vec<_> = results
        .iter()
        .filter(|(_, _, answer)| answer.status != StatusCode::OK)
        .map(|(user, export, answer)| {
            format!(
                "user-{user} {}: {} {}",
                if *export { "export" } else { "gateway" },
                answer.status,
                answer.body
            )
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} burst requests failed:\n{}",
        failures.len(),
        results.len(),
        failures.join("\n")
    );
    assert_eq!(results.len(), USERS * (GATEWAY_CALLS_PER_USER + 1));
    assert!(elapsed <= BURST_LIMIT, "burst took {elapsed:?}");
    let recorded = harness.mock.recorded();
    assert_eq!(
        recorded
            .token_requests
            .iter()
            .filter(|(kind, _)| kind == "refresh_token")
            .count(),
        USERS
    );
    assert_eq!(recorded.refreshes as usize, USERS);
    let statuses = stream::iter(0..USERS)
        .map(|user| async move {
            let answer = harness
                .send(
                    harness
                        .customer(Method::GET, &format!("/v1/users/user-{user}/connections"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await;
            assert_eq!(
                answer.status,
                StatusCode::OK,
                "user-{user}: {}",
                answer.body
            );
            assert_ne!(answer.json()[0]["status"], "needs_reauth", "user-{user}");
        })
        .buffer_unordered(CONNECT_BATCH)
        .collect::<Vec<_>>()
        .await;
    assert_eq!(statuses.len(), USERS);

    let (disconnected, active) = tokio::join!(
        stream::iter(0..DISCONNECT_USERS)
            .map(|user| harness.disconnect(user))
            .buffer_unordered(DISCONNECT_USERS)
            .collect::<Vec<_>>(),
        stream::iter(DISCONNECT_USERS..USERS)
            .map(|user| harness.gateway(user))
            .buffer_unordered(USERS - DISCONNECT_USERS)
            .collect::<Vec<_>>(),
    );
    assert!(
        disconnected
            .iter()
            .all(|answer| answer.status == StatusCode::OK),
        "disconnect failures: {:?}",
        disconnected
            .iter()
            .filter(|answer| answer.status != StatusCode::OK)
            .map(|answer| (answer.status, &answer.body))
            .collect::<Vec<_>>()
    );
    assert!(
        active.iter().all(|answer| answer.status == StatusCode::OK),
        "active gateway failures: {:?}",
        active
            .iter()
            .filter(|answer| answer.status != StatusCode::OK)
            .map(|answer| (answer.status, &answer.body))
            .collect::<Vec<_>>()
    );
    let gone = stream::iter(0..DISCONNECT_USERS)
        .map(|user| harness.gateway(user))
        .buffer_unordered(DISCONNECT_USERS)
        .collect::<Vec<_>>()
        .await;
    assert!(
        gone.iter()
            .all(|answer| answer.status == StatusCode::NOT_FOUND),
        "disconnected gateway failures: {:?}",
        gone.iter()
            .filter(|answer| answer.status != StatusCode::NOT_FOUND)
            .map(|answer| (answer.status, &answer.body))
            .collect::<Vec<_>>()
    );
}
