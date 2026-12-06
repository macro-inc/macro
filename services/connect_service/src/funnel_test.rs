//! The connect funnel end to end: a Slack-shaped install through the router,
//! counted step by step and read back by the operator.

use std::{collections::HashMap, sync::Arc};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::NaiveDate;
use connect_registry::{
    Access, ApiOAuth, ApiTokenRequest, ApiTokenResponse, App, AppId, ClientRegistration, Connector,
    Revocation, Status,
};
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tower::ServiceExt as _;
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use crate::{
    AppState,
    domain::{
        GrantCipher, Service,
        oauth::{Client, OAuthService},
    },
    oauth_test::callback,
    outbound::{EnvelopeCipher, LocalKeyWrapper, PostgresRepository, oauth::VendorOAuth},
    router,
    test_support::{TestDatabase, operator_otp, operator_totp},
};

const OPERATOR_KEY: &str = "cop_FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF";
const REDIRECT_URL: &str = "https://customer.example/done";

struct Harness {
    router: axum::Router,
    key: String,
    /// Slack, for as long as the harness lives.
    _vendor: MockServer,
    database: TestDatabase,
}

impl Harness {
    async fn start() -> Self {
        let database = TestDatabase::new().await;
        let vendor = MockServer::start().await;
        // Slack's answer to a live install, tokens and ids replaced.
        Mock::given(path("/api/oauth.v2.access"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "ok": true,
                "authed_user": {
                    "id": "U0MOCKUSER", "scope": "search:read",
                    "access_token": "xoxp-user", "token_type": "user"
                },
                "scope": "team:read", "token_type": "bot", "access_token": "xoxb-bot",
                "team": {"id": "T0MOCKTEAM", "name": "Mock"}
            })))
            .mount(&vendor)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/search.messages"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "ok": true, "messages": {"total": 0, "matches": []}
            })))
            .mount(&vendor)
            .await;
        let scopes = vec!["search:read".to_owned()];
        let app = App {
            id: AppId::parse("slack").unwrap(),
            name: "Slack".into(),
            description: "Slack".into(),
            access: vec![Access::Mcp, Access::Api],
            connector: Connector::Api,
            mcp_url: String::new(),
            client_registration: ClientRegistration::OwnApp,
            customer_app: false,
            scopes: scopes.clone(),
            authorize_params: Default::default(),
            api: Some(ApiOAuth {
                authorization_url: format!("{}/oauth/v2/authorize", vendor.uri()),
                token_url: format!("{}/api/oauth.v2.access", vendor.uri()),
                scopes,
                scope_separator: ",".into(),
                scope_param: "user_scope".into(),
                authorize_params: [("scope".to_owned(), "team:read".to_owned())].into(),
                token_request: ApiTokenRequest::FormPost,
                token_response: ApiTokenResponse::SlackV2,
                legacy_scopes: Default::default(),
                serves_mcp: true,
                revocation_url: None,
                revocation: Revocation::Token,
                revokes: None,
            }),
            revocation_url: None,
            revocation: Revocation::Token,
            revokes: None,
            consent_revokes: None,
            api_key: None,
            org_setup: None,
            tenant: None,
            superseded_by: None,
            pipedream_app_slugs: vec![],
            status: Status::Live,
            probed: NaiveDate::from_ymd_opt(2026, 11, 11).unwrap(),
            icon_svg: None,
            refresh_token_expires_in: None,
        };
        let apps: &'static [App] = Box::leak(vec![app].into_boxed_slice());
        let repository = Arc::new(PostgresRepository::new(database.pool().clone()));
        let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
            LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
        )));
        let oauth = Arc::new(OAuthService::new(
            repository.clone(),
            cipher,
            Arc::new(VendorOAuth::new().unwrap()),
            apps,
            Url::parse("https://connect.example").unwrap(),
            HashMap::from([(
                "slack".into(),
                Client {
                    id: "own-client".into(),
                    secret: Some("own-secret".to_owned().into()),
                    kind: ClientRegistration::OwnApp,
                },
            )]),
        ));
        let service = Service::new(repository.clone())
            .with_operator_key_hashes(vec![Sha256::digest(OPERATOR_KEY).into()])
            .with_operator_totp(operator_totp());
        let router = router(AppState {
            apps,
            service: Arc::new(service),
            oauth,
            mcp_http: crate::outbound::mcp::VendorMcp::new().unwrap(),
            google_drive: crate::outbound::google_drive::GoogleDriveApi::new().unwrap(),
            google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
            slack: crate::outbound::slack::SlackApi::with_base_url(
                Url::parse(&vendor.uri()).unwrap(),
            )
            .unwrap(),
            autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
            highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
            admin: None,
            mailer: None,
            signup_daily_limit: None,
        });
        let key = repository
            .create_customer_with_origins("customer", &["https://customer.example".into()])
            .await
            .unwrap();
        Self {
            router,
            key: key.as_str().to_owned(),
            _vendor: vendor,
            database,
        }
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, Option<String>, Value) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let location = response
            .headers()
            .get(header::LOCATION)
            .map(|value| value.to_str().unwrap().to_owned());
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            location,
            serde_json::from_slice(&body).unwrap_or(Value::Null),
        )
    }

    /// Creates a connect session for `user`: its link's path.
    async fn session(&self, user: &str) -> String {
        let (status, _, body) = self
            .send(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/connect-sessions")
                    .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({"external_user_id": user, "app_id": "slack", "redirect_url": REDIRECT_URL})
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        Url::parse(body["connect_url"].as_str().unwrap())
            .unwrap()
            .path()
            .to_owned()
    }

    /// Opens a connect link as the user's browser does: the state Slack
    /// would send back.
    async fn open(&self, link: &str) -> String {
        let (status, location, _) = self
            .send(Request::builder().uri(link).body(Body::empty()).unwrap())
            .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let authorize = Url::parse(&location.unwrap()).unwrap();
        assert_eq!(authorize.path(), "/oauth/v2/authorize");
        authorize
            .query_pairs()
            .find(|(name, _)| name == "state")
            .unwrap()
            .1
            .into_owned()
    }

    async fn tool_call(&self, user: &str, tool: &str) {
        let (status, _, body) = self
            .send(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/v1/users/{user}/mcp/slack"))
                    .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
                            "name": tool, "arguments": {"query": "launch"},
                        }})
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn funnel(&self, query: &str, otp: Option<String>) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .uri(format!("/v1/operator/funnel{query}"))
            .header(header::AUTHORIZATION, format!("Bearer {OPERATOR_KEY}"));
        if let Some(otp) = otp {
            request = request.header(crate::accounts::OPERATOR_OTP_HEADER, otp);
        }
        let (status, _, body) = self.send(request.body(Body::empty()).unwrap()).await;
        (status, body)
    }

    async fn report(&self) -> Value {
        let (status, body) = self.funnel("?app_id=slack", Some(operator_otp())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }
}

/// Each step's (attempts, workspaces), in funnel order.
fn counts(report: &Value) -> Vec<(String, u64, u64)> {
    report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| {
            (
                step["step"].as_str().unwrap().to_owned(),
                step["attempts"].as_u64().unwrap(),
                step["workspaces"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn steps(pairs: [(&str, u64, u64); 6]) -> Vec<(String, u64, u64)> {
    pairs
        .into_iter()
        .map(|(step, attempts, workspaces)| (step.to_owned(), attempts, workspaces))
        .collect()
}

#[tokio::test]
async fn a_slack_install_counts_every_step_by_workspace_through_the_first_tool_call() {
    let harness = Harness::start().await;
    let link = harness.session("tester-1").await;
    let state = harness.open(&link).await;
    let back = callback(&harness.router, &state, "").await;
    assert!(back.contains("status=connected"), "{back}");
    harness.tool_call("tester-1", "search_messages").await;
    harness.tool_call("tester-1", "search_messages").await;

    let report = harness.report().await;
    assert_eq!(
        counts(&report),
        steps([
            ("started", 1, 1),
            ("sent_to_vendor", 1, 1),
            ("returned", 1, 1),
            ("installed", 1, 1),
            ("failed", 0, 0),
            ("first_tool_call", 1, 1),
        ])
    );
    let attempt = &report["attempts"][0];
    assert_eq!(attempt["external_user_id"], "tester-1");
    assert_eq!(attempt["workspace_id"], "T0MOCKTEAM");
    assert_eq!(attempt["last_step"], "first_tool_call");
    assert_eq!(attempt["connected_now"], true);
    let recorded: Vec<(&str, Option<&str>)> = attempt["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| (step["step"].as_str().unwrap(), step["detail"].as_str()))
        .collect();
    assert_eq!(
        recorded,
        [
            ("started", None),
            ("sent_to_vendor", None),
            ("returned", None),
            ("installed", None),
            ("first_tool_call", Some("search_messages")),
        ]
    );
    // The token is a bearer link: the attempt names it by digest only.
    assert!(!link.contains(attempt["attempt"].as_str().unwrap()));
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn a_denied_an_abandoned_and_an_unopened_attempt_each_show_where_they_stopped() {
    let harness = Harness::start().await;
    let denied = harness.session("tester-denied").await;
    let state = harness.open(&denied).await;
    let back = callback(&harness.router, &state, "access_denied").await;
    assert!(back.contains("reason=access_denied"), "{back}");
    let abandoned = harness.session("tester-abandoned").await;
    harness.open(&abandoned).await;
    harness.session("tester-unopened").await;

    let report = harness.report().await;
    assert_eq!(
        counts(&report),
        steps([
            ("started", 3, 0),
            ("sent_to_vendor", 2, 0),
            ("returned", 1, 0),
            ("installed", 0, 0),
            ("failed", 1, 0),
            ("first_tool_call", 0, 0),
        ])
    );
    assert_eq!(report["steps"][2]["details"]["access_denied"], 1);
    assert_eq!(report["steps"][4]["details"]["access_denied"], 1);
    let stopped: Vec<(&str, &str)> = report["attempts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|attempt| {
            (
                attempt["external_user_id"].as_str().unwrap(),
                attempt["last_step"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        stopped,
        [
            ("tester-unopened", "started"),
            ("tester-abandoned", "sent_to_vendor"),
            ("tester-denied", "failed"),
        ]
    );

    // Older than the window, or another customer's: not in it.
    sqlx::query("UPDATE funnel_events SET at = at - interval '40 days' WHERE external_user_id = 'tester-unopened'")
        .execute(harness.database.pool())
        .await
        .unwrap();
    let report = harness.report().await;
    assert_eq!(report["attempts"].as_array().unwrap().len(), 2);
    let (status, body) = harness
        .funnel(
            &format!("?customer_id={}", uuid::Uuid::now_v7()),
            Some(operator_otp()),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["attempts"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn the_funnel_is_the_operators_alone_and_takes_a_sane_window() {
    let harness = Harness::start().await;
    let (status, _) = harness.funnel("", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = harness
        .funnel("?from=2026-12-02&to=2026-12-01", Some(operator_otp()))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "invalid_window");
    let (status, body) = harness.funnel("", Some(operator_otp())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["app_id"], "slack");
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn a_funnel_that_cannot_record_never_stops_a_connect_or_a_tool_call() {
    let harness = Harness::start().await;
    sqlx::query("DROP TABLE funnel_events")
        .execute(harness.database.pool())
        .await
        .unwrap();
    let link = harness.session("tester-1").await;
    let state = harness.open(&link).await;
    let back = callback(&harness.router, &state, "").await;
    assert!(back.contains("status=connected"), "{back}");
    harness.tool_call("tester-1", "search_messages").await;
}
