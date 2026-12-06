#![expect(
    clippy::disallowed_methods,
    reason = "tests seed and inspect Connect's own database with runtime-checked queries"
)]

use std::{collections::HashMap, sync::Arc};

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{Datelike as _, Utc};
use connect_registry::ClientRegistration;
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tower::ServiceExt as _;
use uuid::Uuid;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use crate::{
    AppState,
    domain::{
        CustomerApiKey, GrantCipher, Service,
        oauth::{Client, OAuthService},
    },
    oauth_test::{callback, fixture, start, vendor_server},
    outbound::{EnvelopeCipher, LocalKeyWrapper, PostgresRepository, oauth::VendorOAuth},
    test_support::TestDatabase,
};

const OPERATOR_KEY: &str = "cop_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const ORIGIN: &str = "https://customer.example";
const REDIRECT_URL: &str = "https://customer.example/done";

/// Connect with the fixture's `testapp`, whose vendor is `vendor`.
struct Harness {
    app: Router,
    repository: Arc<PostgresRepository>,
    vendor: MockServer,
    database: TestDatabase,
}

impl Harness {
    async fn start() -> Self {
        Self::build(vec![Sha256::digest(OPERATOR_KEY).into()]).await
    }

    async fn build(operator_key_hashes: Vec<[u8; 32]>) -> Self {
        let database = TestDatabase::new().await;
        let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
        let public_url = "https://connect.example";
        let (_, repository, apps) = fixture(
            database.pool().clone(),
            &vendor,
            ClientRegistration::OwnApp,
            public_url,
        );
        let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
            LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
        )));
        let own_apps = HashMap::from([(
            "testapp".to_owned(),
            Client {
                id: "own-client".into(),
                secret: Some("own-secret".to_owned().into()),
                kind: ClientRegistration::OwnApp,
            },
        )]);
        let oauth = Arc::new(OAuthService::new(
            repository.clone(),
            cipher,
            Arc::new(VendorOAuth::new().unwrap()),
            apps,
            url::Url::parse(public_url).unwrap(),
            own_apps,
        ));
        let service = Arc::new(
            Service::new(repository.clone())
                .with_operator_key_hashes(operator_key_hashes)
                .with_operator_totp(crate::test_support::operator_totp()),
        );
        let app = crate::router(AppState {
            apps,
            service,
            oauth,
            mcp_http: crate::outbound::mcp::VendorMcp::new().unwrap(),
            google_drive: crate::outbound::google_drive::GoogleDriveApi::new().unwrap(),
            google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
            slack: crate::outbound::slack::SlackApi::new().unwrap(),
            autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
            highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
            admin: None,
            mailer: None,
            signup_daily_limit: None,
        });
        Self {
            app,
            repository,
            vendor,
            database,
        }
    }

    /// The status and JSON body, or `Null` for a body that isn't JSON.
    async fn send(
        &self,
        method: Method,
        uri: &str,
        key: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send_with_otp(method, uri, key, None, body).await
    }

    /// `send`, with `otp` in the operator's second-factor header.
    async fn send_with_otp(
        &self,
        method: Method,
        uri: &str,
        key: Option<&str>,
        otp: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(uri);
        if let Some(key) = key {
            request = request.header(header::AUTHORIZATION, format!("Bearer {key}"));
        }
        if let Some(otp) = otp {
            request = request.header(crate::accounts::OPERATOR_OTP_HEADER, otp);
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let response = self
            .app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn operator(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let otp = crate::test_support::operator_otp();
        self.send_with_otp(method, uri, Some(OPERATOR_KEY), Some(&otp), body)
            .await
    }

    async fn get(&self, uri: &str, key: &str) -> Value {
        let (status, body) = self.send(Method::GET, uri, Some(key), None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        body
    }

    /// A customer made by the operator: its id, first key's id, and secret.
    async fn customer(&self, name: &str) -> (String, String, String) {
        let (status, body) = self
            .operator(
                Method::POST,
                "/v1/operator/customers",
                Some(json!({"name": name, "redirect_origins": [ORIGIN]})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        (
            body["customer"]["id"].as_str().unwrap().to_owned(),
            body["customer"]["keys"][0]["id"]
                .as_str()
                .unwrap()
                .to_owned(),
            body["secret"].as_str().unwrap().to_owned(),
        )
    }

    async fn patch_customer(&self, id: &str, body: Value) -> Value {
        let (status, body) = self
            .operator(
                Method::PATCH,
                &format!("/v1/operator/customers/{id}"),
                Some(body),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn connect_session(&self, key: &str, user_id: &str) -> StatusCode {
        self.send(
            Method::POST,
            "/v1/connect-sessions",
            Some(key),
            Some(json!({
                "external_user_id": user_id,
                "app_id": "testapp",
                "redirect_url": REDIRECT_URL,
            })),
        )
        .await
        .0
    }

    async fn active_user_rows(&self, customer_id: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM usage_users WHERE customer_id = $1")
            .bind(Uuid::parse_str(customer_id).unwrap())
            .fetch_one(self.database.pool())
            .await
            .unwrap()
    }
}

fn current_period() -> String {
    Utc::now().format("%Y-%m").to_string()
}

#[tokio::test]
async fn operator_creates_a_customer_whose_secret_authenticates() {
    let harness = Harness::start().await;
    let (status, created) = harness
        .operator(
            Method::POST,
            "/v1/operator/customers",
            Some(json!({
                "name": " Acme ",
                "redirect_origins": [ORIGIN],
                "billing_email": "account@acme.example",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let customer = &created["customer"];
    let id = customer["id"].as_str().unwrap();
    assert_eq!(customer["name"], "Acme");
    assert_eq!(customer["status"], "active");
    assert_eq!(customer["redirect_origins"], json!([ORIGIN]));
    assert_eq!(customer["billing_email"], "account@acme.example");
    assert_eq!(customer["active_keys"], 1);
    assert_eq!(
        customer["current_period"],
        json!({"period": current_period(), "active_users": 0, "requests": 0})
    );
    assert_eq!(customer["keys"].as_array().unwrap().len(), 1);
    assert_eq!(customer["keys"][0]["current"], false);
    assert!(customer["keys"][0].get("key_hash").is_none());

    let secret = created["secret"].as_str().unwrap();
    assert!(CustomerApiKey::new(secret.to_owned()).is_ok());
    assert!(secret.starts_with(customer["keys"][0]["prefix"].as_str().unwrap()));
    let account = harness.get("/v1/account", secret).await;
    assert_eq!(account["id"], id);
    assert_eq!(account["name"], "Acme");

    let (status, list) = harness
        .operator(Method::GET, "/v1/operator/customers", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], id);
    assert_eq!(list[0]["current_period"]["requests"], 1);
    assert!(list[0].get("keys").is_none());
    let (status, detail) = harness
        .operator(Method::GET, &format!("/v1/operator/customers/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(detail["keys"][0]["last_used_at"].is_string());

    for (body, error) in [
        (
            json!({"name": " ", "redirect_origins": [ORIGIN]}),
            "invalid_name",
        ),
        (
            json!({"name": "A", "redirect_origins": []}),
            "redirect_origin_required",
        ),
        (
            json!({"name": "A", "redirect_origins": ["http://evil.example"]}),
            "invalid_redirect_origin",
        ),
        (
            json!({"name": "A", "redirect_origins": [ORIGIN], "billing_email": "nope"}),
            "invalid_billing_email",
        ),
    ] {
        let (status, response) = harness
            .operator(Method::POST, "/v1/operator/customers", Some(body))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
        assert_eq!(response["error"], error);
    }
    let (status, _) = harness
        .operator(
            Method::GET,
            &format!("/v1/operator/customers/{}", Uuid::now_v7()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn operator_routes_need_an_operator_key() {
    let harness = Harness::start().await;
    let (_, _, customer_key) = harness.customer("Acme").await;
    let routes = [
        (Method::GET, "/v1/operator/customers".to_owned()),
        (Method::POST, "/v1/operator/customers".to_owned()),
        (
            Method::GET,
            format!("/v1/operator/customers/{}/usage", Uuid::now_v7()),
        ),
    ];
    for (method, uri) in &routes {
        for key in [
            None,
            Some("cop_BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB"),
            Some(customer_key.as_str()),
            Some(""),
        ] {
            let (status, _) = harness.send(method.clone(), uri, key, None).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri} {key:?}");
        }
    }
    // The key alone, or with a wrong or malformed code, is one factor: refused.
    let totp = crate::test_support::operator_totp();
    let now = connect_platform::now_secs();
    let wrong = (0..1000_u32)
        .map(|n| format!("{n:06}"))
        .find(|code| !totp.verify(code, now))
        .unwrap();
    let stale = totp.code_at(now - 300);
    let current = crate::test_support::operator_otp();
    for (method, uri) in &routes {
        for otp in [
            None,
            Some(""),
            Some(wrong.as_str()),
            Some(stale.as_str()),
            Some("abcdef"),
        ] {
            let (status, _) = harness
                .send_with_otp(method.clone(), uri, Some(OPERATOR_KEY), otp, None)
                .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri} {otp:?}");
        }
        // The code alone is the other factor: refused too.
        for key in [None, Some(customer_key.as_str())] {
            let (status, _) = harness
                .send_with_otp(method.clone(), uri, key, Some(&current), None)
                .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri} {key:?}");
        }
    }
    let (status, _) = harness
        .operator(Method::GET, "/v1/operator/customers", None)
        .await;
    assert_eq!(status, StatusCode::OK);

    // An operator key is no customer key.
    let (status, _) = harness
        .send(Method::GET, "/v1/account", Some(OPERATOR_KEY), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let unset = Harness::build(Vec::new()).await;
    for (method, uri) in &routes {
        for key in [None, Some(OPERATOR_KEY)] {
            let (status, _) = unset.send(method.clone(), uri, key, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri} {key:?}");
        }
    }
}

#[tokio::test]
async fn gateway_requests_and_token_exports_are_metered_by_kind_and_key() {
    let harness = Harness::start().await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"jsonrpc":"2.0","id":1,"result":{"tools":[]}})),
        )
        .mount(&harness.vendor)
        .await;
    let (id, first_key_id, first_key) = harness.customer("Acme").await;

    // The session counts the user, and so does the callback that connects them.
    let (_, state) = start(&harness.app, &first_key, REDIRECT_URL).await;
    assert_eq!(harness.active_user_rows(&id).await, 1);
    sqlx::query("DELETE FROM usage_users")
        .execute(harness.database.pool())
        .await
        .unwrap();
    callback(&harness.app, &state, "").await;
    assert_eq!(harness.active_user_rows(&id).await, 1);
    sqlx::query("DELETE FROM usage_users")
        .execute(harness.database.pool())
        .await
        .unwrap();

    let mcp = |key: &str, user: &str| {
        let request = Request::builder()
            .method(Method::POST)
            .uri(format!("/v1/users/{user}/mcp/testapp"))
            .header(header::AUTHORIZATION, format!("Bearer {key}"))
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string(),
            ))
            .unwrap();
        let app = harness.app.clone();
        async move { app.oneshot(request).await.unwrap().status() }
    };
    assert_eq!(mcp(&first_key, "user-a").await, StatusCode::OK);
    assert_eq!(harness.active_user_rows(&id).await, 1);
    assert_eq!(mcp(&first_key, "user-a").await, StatusCode::OK);
    // A request that fails counts for nothing, and neither does its user.
    assert_eq!(mcp(&first_key, "user-b").await, StatusCode::NOT_FOUND);
    assert_eq!(mcp("ck_nope", "user-a").await, StatusCode::UNAUTHORIZED);
    harness
        .get("/v1/users/user-a/connections/testapp/token", &first_key)
        .await;
    let (status, _) = harness
        .send(
            Method::GET,
            "/v1/users/user-b/connections/testapp/token",
            Some(&first_key),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, second) = harness
        .send(
            Method::POST,
            "/v1/account/keys",
            Some(&first_key),
            Some(json!({"name": "agents"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let second_key = second["secret"].as_str().unwrap();
    let second_key_id = second["key"]["id"].as_str().unwrap();
    harness
        .get("/v1/users/user-a/connections/testapp/token", second_key)
        .await;

    let today = Utc::now().date_naive();
    let usage = harness.get("/v1/account/usage", &first_key).await;
    assert_eq!(usage["period"], current_period());
    assert_eq!(
        usage["period_start"],
        format!("{}-01T00:00:00Z", current_period())
    );
    assert_eq!(usage["active_users"], 1);
    // The key creation is the one `api_request`; this read counts after it answers.
    assert_eq!(
        usage["totals"],
        json!({"api_request": 1, "connect_session": 1, "mcp_request": 2, "token_export": 2})
    );
    assert_eq!(
        usage["keys"],
        json!([
            {
                "key_id": first_key_id,
                "prefix": &first_key[..8],
                "name": null,
                "totals": {"api_request": 1, "connect_session": 1, "mcp_request": 2, "token_export": 1},
            },
            {
                "key_id": second_key_id,
                "prefix": &second_key[..8],
                "name": "agents",
                "totals": {"token_export": 1},
            },
        ])
    );
    assert_eq!(
        usage["days"],
        json!([{"day": today.to_string(), "totals": usage["totals"]}])
    );
    assert_eq!(harness.active_user_rows(&id).await, 1);

    let (status, operator_view) = harness
        .operator(
            Method::GET,
            &format!("/v1/operator/customers/{id}/usage"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(operator_view["totals"]["api_request"], 2);
    assert_eq!(operator_view["totals"]["mcp_request"], 2);

    // The month before has nothing, and the user is not carried into it.
    let before = today.with_day(1).unwrap().pred_opt().unwrap();
    let earlier = harness
        .get(
            &format!("/v1/account/usage?period={}", before.format("%Y-%m")),
            &first_key,
        )
        .await;
    assert_eq!(earlier["active_users"], 0);
    assert_eq!(earlier["totals"], json!({}));
    assert_eq!(earlier["keys"], json!([]));
    assert_eq!(earlier["days"], json!([]));

    // A count that can't be written is not the request's failure.
    sqlx::query("DROP TABLE usage_daily")
        .execute(harness.database.pool())
        .await
        .unwrap();
    harness.get("/v1/connections", &first_key).await;
    assert_eq!(mcp(&first_key, "user-a").await, StatusCode::OK);
}

#[tokio::test]
async fn connect_sessions_count_each_user_once_a_month() {
    let harness = Harness::start().await;
    let (id, _, key) = harness.customer("Acme").await;
    for user in ["user-a", "user-b", "user-a"] {
        assert_eq!(harness.connect_session(&key, user).await, StatusCode::OK);
    }
    assert_eq!(
        harness.connect_session(&key, "user-c").await,
        StatusCode::OK
    );
    sqlx::query("DELETE FROM usage_users WHERE external_user_id = 'user-c'")
        .execute(harness.database.pool())
        .await
        .unwrap();

    let usage = harness.get("/v1/account/usage", &key).await;
    assert_eq!(usage["period"], current_period());
    assert_eq!(usage["active_users"], 2);
    let (status, customer) = harness
        .operator(Method::GET, &format!("/v1/operator/customers/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(customer["current_period"]["active_users"], 2);
    let past = harness.get("/v1/account/usage?period=2020-01", &key).await;
    assert_eq!(past["period_start"], "2020-01-01T00:00:00Z");
    assert_eq!(past["period_end"], "2020-02-01T00:00:00Z");
    assert_eq!(past["active_users"], 0);
}

#[tokio::test]
async fn a_bad_period_is_refused() {
    let harness = Harness::start().await;
    let (id, _, key) = harness.customer("Acme").await;
    for period in ["2026-13", "2026", "2026-1", "last-month", ""] {
        let uri = "/v1/account/usage";
        let (status, body) = harness
            .send(
                Method::GET,
                &format!("{uri}?period={period}"),
                Some(&key),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} {period}");
        assert_eq!(body, json!({"error": "invalid_period"}));
        let uri = format!("/v1/operator/customers/{id}/usage");
        let (status, body) = harness
            .operator(Method::GET, &format!("{uri}?period={period}"), None)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} {period}");
        assert_eq!(body, json!({"error": "invalid_period"}));
    }
}

#[tokio::test]
async fn a_customer_rotates_its_own_keys() {
    let harness = Harness::start().await;
    let (id, first_id, first) = harness.customer("Acme").await;
    let (_, other_key_id, other) = harness.customer("Other").await;
    let revoke = |key_id: String, key: String| {
        let harness = &harness;
        async move {
            harness
                .send(
                    Method::DELETE,
                    &format!("/v1/account/keys/{key_id}"),
                    Some(&key),
                    None,
                )
                .await
        }
    };

    let (status, body) = revoke(first_id.clone(), first.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body, json!({"error": "last_key"}));

    let (status, created) = harness
        .send(
            Method::POST,
            "/v1/account/keys",
            Some(&first),
            Some(json!({"name": "  rotation  "})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let second = created["secret"].as_str().unwrap().to_owned();
    let second_id = created["key"]["id"].as_str().unwrap().to_owned();
    assert_eq!(created["key"]["name"], "rotation");
    assert_eq!(created["key"]["revoked_at"], Value::Null);
    assert_eq!(created["key"]["current"], false);
    assert!(second.starts_with(created["key"]["prefix"].as_str().unwrap()));

    let keys = harness.get("/v1/account/keys", &second).await;
    let keys = keys.as_array().unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0]["id"], second_id);
    assert_eq!(keys[0]["current"], true);
    assert!(keys[0]["last_used_at"].is_string());
    assert_eq!(keys[1]["id"], first_id);
    assert_eq!(keys[1]["current"], false);
    assert!(keys.iter().all(|key| key.get("key_hash").is_none()));

    // Another customer's key, or no key at all, is not found.
    for missing in [
        other_key_id.clone(),
        Uuid::now_v7().to_string(),
        "nope".to_owned(),
    ] {
        let (status, body) = revoke(missing, second.clone()).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, json!({"error": "not_found"}));
    }
    harness.get("/v1/account", &other).await;

    // A key may revoke itself while another one works.
    let (status, revoked) = revoke(first_id.clone(), first.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(revoked["id"], first_id);
    assert!(revoked["revoked_at"].is_string());
    assert_eq!(revoked["current"], true);
    let (status, _) = harness
        .send(Method::GET, "/v1/account", Some(&first), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let keys = harness.get("/v1/account/keys", &second).await;
    assert_eq!(keys.as_array().unwrap().len(), 2);
    assert!(keys[1]["revoked_at"].is_string());
    // Revoking it again changes nothing, and the last active key stays.
    let (status, again) = revoke(first_id.clone(), second.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["revoked_at"], revoked["revoked_at"]);
    let (status, body) = revoke(second_id.clone(), second.clone()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "last_key");

    // The operator may take the last one, and hand out another.
    let (status, _) = harness
        .operator(
            Method::DELETE,
            &format!("/v1/operator/customers/{id}/keys/{other_key_id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, revoked) = harness
        .operator(
            Method::DELETE,
            &format!("/v1/operator/customers/{id}/keys/{second_id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(revoked["revoked_at"].is_string());
    assert_eq!(revoked["current"], false);
    let (status, _) = harness
        .send(Method::GET, "/v1/account", Some(&second), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, detail) = harness
        .operator(Method::GET, &format!("/v1/operator/customers/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["active_keys"], 0);
    let (status, created) = harness
        .operator(
            Method::POST,
            &format!("/v1/operator/customers/{id}/keys"),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let third = created["secret"].as_str().unwrap();
    assert_eq!(harness.get("/v1/account", third).await["id"], id);
    let (status, _) = harness
        .operator(
            Method::POST,
            &format!("/v1/operator/customers/{}/keys", Uuid::now_v7()),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_suspended_customer_is_refused_until_reactivated() {
    let harness = Harness::start().await;
    let (id, _, key) = harness.customer("Acme").await;
    let (_, _, other) = harness.customer("Other").await;
    let suspended = harness
        .patch_customer(&id, json!({"status": "suspended"}))
        .await;
    assert_eq!(suspended["status"], "suspended");
    for (method, uri) in [
        (Method::GET, "/v1/account"),
        (Method::GET, "/v1/connections"),
        (Method::POST, "/v1/users/user-a/mcp/testapp"),
        (Method::GET, "/v1/users/user-a/connections/testapp/token"),
    ] {
        let (status, body) = harness.send(method, uri, Some(&key), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
        assert_eq!(body, json!({"error": "customer_suspended"}));
    }
    harness.get("/v1/account", &other).await;

    let active = harness
        .patch_customer(&id, json!({"status": "active"}))
        .await;
    assert_eq!(active["status"], "active");
    assert_eq!(harness.get("/v1/account", &key).await["status"], "active");
}

#[tokio::test]
async fn a_customer_edits_its_own_account() {
    let harness = Harness::start().await;
    let (id, _, key) = harness.customer("Acme").await;
    let patch = |body: Value| {
        let (harness, key) = (&harness, &key);
        async move {
            harness
                .send(Method::PATCH, "/v1/account", Some(key), Some(body))
                .await
        }
    };

    let (status, account) = patch(json!({
        "name": "Acme Two",
        "redirect_origins": ["https://two.example", "http://localhost:3000"],
        "billing_email": "pay@acme.example",
    }))
    .await;
    assert_eq!(status, StatusCode::OK, "{account}");
    assert_eq!(account["id"], id);
    assert_eq!(account["name"], "Acme Two");
    assert_eq!(
        account["redirect_origins"],
        json!(["https://two.example", "http://localhost:3000"])
    );
    assert_eq!(account["billing_email"], "pay@acme.example");

    // A field left out stays; null clears the address.
    let (status, account) = patch(json!({"name": "Acme Three"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(account["billing_email"], "pay@acme.example");
    assert_eq!(account["redirect_origins"][0], "https://two.example");
    let (status, account) = patch(json!({"billing_email": null})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(account["billing_email"], Value::Null);
    assert_eq!(account["name"], "Acme Three");

    for (body, error) in [
        (json!({"name": ""}), "invalid_name"),
        (json!({"redirect_origins": []}), "redirect_origin_required"),
        (
            json!({"redirect_origins": ["https://two.example/path"]}),
            "invalid_redirect_origin",
        ),
        (
            json!({"billing_email": "not an address"}),
            "invalid_billing_email",
        ),
    ] {
        let (status, response) = patch(body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
        assert_eq!(response["error"], error);
    }
    // What only the operator sets is not the customer's to change.
    let (status, account) = patch(json!({"status": "suspended"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(account["status"], "active");
    assert_eq!(harness.get("/v1/account", &key).await["name"], "Acme Three");

    let cleared = harness
        .patch_customer(&id, json!({"billing_email": "ops@acme.example"}))
        .await;
    assert_eq!(cleared["billing_email"], "ops@acme.example");
    let cleared = harness
        .patch_customer(&id, json!({"billing_email": null}))
        .await;
    assert_eq!(cleared["billing_email"], Value::Null);
    let (status, _) = harness
        .operator(
            Method::PATCH,
            &format!("/v1/operator/customers/{}", Uuid::now_v7()),
            Some(json!({"name": "Ghost"})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn seeding_an_existing_customer_leaves_its_settings_alone() {
    let harness = Harness::start().await;
    let text = format!("ck_{}_{}", Uuid::now_v7(), "b".repeat(43));
    let key = CustomerApiKey::new(text.clone()).unwrap();
    harness
        .repository
        .seed_customer("Macro", &key, &[ORIGIN.to_owned()])
        .await
        .unwrap();
    let account = harness.get("/v1/account", &text).await;
    assert_eq!(account["status"], "active");
    let id = account["id"].as_str().unwrap().to_owned();

    harness
        .patch_customer(
            &id,
            json!({
                "status": "suspended",
                "billing_email": "ap@macro.example",
            }),
        )
        .await;
    harness
        .repository
        .seed_customer("Macro Inc", &key, &["https://new.example".to_owned()])
        .await
        .unwrap();
    let (status, seeded) = harness
        .operator(Method::GET, &format!("/v1/operator/customers/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(seeded["name"], "Macro Inc");
    assert_eq!(seeded["redirect_origins"], json!(["https://new.example"]));
    assert_eq!(seeded["status"], "suspended");
    assert_eq!(seeded["billing_email"], "ap@macro.example");

    harness
        .patch_customer(&id, json!({"status": "active"}))
        .await;
    harness
        .repository
        .seed_customer("Macro Inc", &key, &["https://new.example".to_owned()])
        .await
        .unwrap();
    assert_eq!(harness.get("/v1/account", &text).await["name"], "Macro Inc");
}

#[tokio::test]
async fn operator_key_hashes_come_from_config() {
    let (key, hash) = crate::new_operator_key();
    assert!(key.starts_with("cop_"));
    assert_eq!(key.len(), 47);
    assert_eq!(hash.len(), 64);
    let (other, other_hash) = crate::new_operator_key();
    assert_ne!(key.as_str(), other.as_str());

    let hashes = crate::parse_operator_key_hashes(&format!(" {hash} ,,{other_hash}")).unwrap();
    assert_eq!(hashes.len(), 2);
    assert_eq!(crate::hex(&hashes[0]), hash);
    assert!(crate::parse_operator_key_hashes("").unwrap().is_empty());
    for bad in [
        &hash[1..],
        &hash
            .to_uppercase()
            .replace(|c: char| c.is_ascii_digit(), "A"),
        &format!("{hash}00"),
        &format!("{}zz", &hash[2..]),
    ] {
        assert!(crate::parse_operator_key_hashes(bad).is_err(), "{bad}");
    }

    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://localhost/connect_test")
        .unwrap();
    let repository = Arc::new(PostgresRepository::new(pool));
    // Keys without the second factor are no operator API: it fails closed.
    let one_factor = Service::new(repository.clone()).with_operator_key_hashes(hashes.clone());
    assert!(!one_factor.has_operator_api());
    assert!(!one_factor.is_operator(&key, &crate::test_support::operator_otp()));
    let service = Service::new(repository)
        .with_operator_key_hashes(hashes)
        .with_operator_totp(crate::test_support::operator_totp());
    assert!(service.has_operator_api());
    assert!(service.is_operator(&key, &crate::test_support::operator_otp()));
    assert!(!service.is_operator(&key, ""));
    assert!(!service.is_operator("", &crate::test_support::operator_otp()));
    assert!(service.is_operator_key(&key));
    assert!(service.is_operator_key(&other));
    assert!(!service.is_operator_key(&hash));
    assert!(!service.is_operator_key(""));
}

#[tokio::test]
async fn openapi_documents_the_account_and_operator_routes() {
    let harness = Harness::build(Vec::new()).await;
    let (status, spec) = harness.send(Method::GET, "/openapi.json", None, None).await;
    assert_eq!(status, StatusCode::OK);
    for (route, methods) in [
        ("/v1/account", &["get", "patch"][..]),
        ("/v1/account/keys", &["get", "post"]),
        ("/v1/account/keys/{key_id}", &["delete"]),
        ("/v1/account/usage", &["get"]),
        ("/v1/operator/customers", &["get", "post"]),
        ("/v1/operator/customers/{id}", &["get", "patch"]),
        ("/v1/operator/customers/{id}/keys", &["post"]),
        ("/v1/operator/customers/{id}/keys/{key_id}", &["delete"]),
        ("/v1/operator/customers/{id}/usage", &["get"]),
    ] {
        for method in methods {
            let operation = &spec["paths"][route][method];
            let scheme = if route.starts_with("/v1/operator") {
                "operator_key"
            } else {
                "customer_key"
            };
            assert!(
                operation["security"][0].get(scheme).is_some(),
                "{method} {route}"
            );
        }
    }
    assert_eq!(
        spec["components"]["securitySchemes"]["operator_key"]["scheme"],
        "bearer"
    );
    for schema in [
        "Account",
        "ApiKey",
        "CreatedApiKey",
        "Usage",
        "OperatorCustomer",
        "OperatorCustomerDetail",
        "CreatedCustomer",
    ] {
        assert!(
            spec["components"]["schemas"][schema].is_object(),
            "{schema}"
        );
    }
}
