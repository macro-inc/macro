use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

use async_trait::async_trait;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use connect_registry::ClientRegistration;
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tower::ServiceExt as _;

use crate::{
    AppState,
    admin::{MailError, Mailer},
    domain::{
        GrantCipher, Service,
        oauth::{Client, OAuthService},
    },
    oauth_test::{fixture, vendor_server},
    outbound::{EnvelopeCipher, LocalKeyWrapper, oauth::VendorOAuth},
    test_support::TestDatabase,
};

const OPERATOR_KEY: &str = "cop_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

/// Records each verification link it's asked to mail, and fails them all when
/// `fail` is set.
#[derive(Default)]
struct RecordingMailer {
    links: Mutex<Vec<(String, String)>>,
    fail: bool,
}

#[async_trait]
impl Mailer for RecordingMailer {
    async fn deliver_code(&self, _to: &str, _code: &str) -> Result<(), MailError> {
        Err(MailError("not for signup".to_owned()))
    }

    async fn deliver_verification(&self, to: &str, link: &str) -> Result<(), MailError> {
        if self.fail {
            return Err(MailError("refused".to_owned()));
        }
        self.links
            .lock()
            .unwrap()
            .push((to.to_owned(), link.to_owned()));
        Ok(())
    }
}

impl RecordingMailer {
    fn links(&self) -> Vec<(String, String)> {
        self.links.lock().unwrap().clone()
    }

    /// The path and query of the last link mailed to `to`.
    fn last_path(&self, to: &str) -> String {
        let (_, link) = self
            .links()
            .into_iter()
            .rev()
            .find(|(address, _)| address == to)
            .unwrap();
        link.strip_prefix("https://connect.example")
            .unwrap()
            .to_owned()
    }
}

struct Harness {
    app: Router,
    database: TestDatabase,
    mailer: Arc<RecordingMailer>,
    _vendor: wiremock::MockServer,
    /// Each `json` call comes from its own client IP, so only the per-IP test
    /// meets the per-IP limit.
    next_ip: AtomicU32,
}

const FORM: &str = "application/x-www-form-urlencoded";

impl Harness {
    async fn new(limit: Option<u32>) -> Self {
        Self::with_mailer(limit, RecordingMailer::default()).await
    }

    async fn with_mailer(limit: Option<u32>, mailer: RecordingMailer) -> Self {
        let mailer = Arc::new(mailer);
        let database = TestDatabase::new().await;
        let vendor = vendor_server(ClientRegistration::OwnApp, 3600, false, 0).await;
        let (_, repository, apps) = fixture(
            database.pool().clone(),
            &vendor,
            ClientRegistration::OwnApp,
            "https://connect.example",
        );
        let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
            LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
        )));
        let oauth = Arc::new(OAuthService::new(
            repository.clone(),
            cipher,
            Arc::new(VendorOAuth::new().unwrap()),
            apps,
            url::Url::parse("https://connect.example").unwrap(),
            HashMap::from([(
                "testapp".to_owned(),
                Client {
                    id: "own-client".into(),
                    secret: Some("own-secret".to_owned().into()),
                    kind: ClientRegistration::OwnApp,
                },
            )]),
        ));
        let app = crate::router(AppState {
            apps,
            service: Arc::new(
                Service::new(repository)
                    .with_operator_key_hashes(vec![Sha256::digest(OPERATOR_KEY).into()])
                    .with_operator_totp(crate::test_support::operator_totp()),
            ),
            oauth,
            mcp_http: crate::outbound::mcp::VendorMcp::new().unwrap(),
            google_drive: crate::outbound::google_drive::GoogleDriveApi::new().unwrap(),
            google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
            slack: crate::outbound::slack::SlackApi::new().unwrap(),
            autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
            highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
            admin: None,
            mailer: Some(mailer.clone()),
            signup_daily_limit: limit,
        });
        Self {
            app,
            database,
            mailer,
            _vendor: vendor,
            next_ip: AtomicU32::new(1),
        }
    }

    fn fresh_ip(&self) -> String {
        format!("10.0.0.{}", self.next_ip.fetch_add(1, Ordering::Relaxed))
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: String,
    ) -> (StatusCode, String) {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    async fn api(&self, content_type: &str, ip: &str, body: String) -> (StatusCode, Value) {
        let (status, text) = self
            .send(
                Method::POST,
                "/v1/signup",
                &[
                    (header::CONTENT_TYPE.as_str(), content_type),
                    ("x-forwarded-for", ip),
                ],
                body,
            )
            .await;
        (status, serde_json::from_str(&text).unwrap())
    }

    async fn json(&self, body: Value) -> (StatusCode, Value) {
        self.api("application/json", &self.fresh_ip(), body.to_string())
            .await
    }

    async fn form(&self, body: &str) -> (StatusCode, Value) {
        self.api(FORM, &self.fresh_ip(), body.to_owned()).await
    }

    async fn page(&self, body: &str) -> (StatusCode, String) {
        self.send(
            Method::POST,
            "/signup",
            &[
                (header::CONTENT_TYPE.as_str(), FORM),
                ("x-forwarded-for", &self.fresh_ip()),
            ],
            body.to_owned(),
        )
        .await
    }

    async fn get(&self, path: &str, key: &str) -> (StatusCode, Value) {
        let bearer = format!("Bearer {key}");
        let (status, text) = self
            .send(
                Method::GET,
                path,
                &[(header::AUTHORIZATION.as_str(), &bearer)],
                String::new(),
            )
            .await;
        (status, serde_json::from_str(&text).unwrap())
    }

    /// A JSON request with `key`; the body is `Null` when it isn't JSON.
    async fn call(
        &self,
        method: Method,
        path: &str,
        key: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let bearer = format!("Bearer {key}");
        let otp = crate::test_support::operator_otp();
        let mut headers = vec![(header::AUTHORIZATION.as_str(), bearer.as_str())];
        if key == OPERATOR_KEY {
            headers.push((crate::accounts::OPERATOR_OTP_HEADER, otp.as_str()));
        }
        if body.is_some() {
            headers.push((header::CONTENT_TYPE.as_str(), "application/json"));
        }
        let (status, text) = self
            .send(
                method,
                path,
                &headers,
                body.map_or_else(String::new, |body| body.to_string()),
            )
            .await;
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn connect_session(&self, key: &str) -> (StatusCode, Value) {
        self.call(
            Method::POST,
            "/v1/connect-sessions",
            key,
            Some(json!({"external_user_id": "u1", "app_id": "testapp"})),
        )
        .await
    }

    async fn email_verified(&self, key: &str) -> bool {
        let (status, account) = self.get("/v1/account", key).await;
        assert_eq!(status, StatusCode::OK);
        account["email_verified"].as_bool().unwrap()
    }

    /// Opens a mailed link's page: its status, body, and whether it was
    /// answered `no-store` with no referrer.
    async fn follow(&self, path: &str) -> (StatusCode, String, bool) {
        let response = self
            .app
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers();
        let private = headers.get(header::CACHE_CONTROL).unwrap() == "no-store"
            && headers.get(header::REFERRER_POLICY).unwrap() == "no-referrer";
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(bytes.to_vec()).unwrap(), private)
    }

    async fn resend(&self, key: &str) -> (StatusCode, Value) {
        self.call(Method::POST, "/v1/account/email/verification", key, None)
            .await
    }

    /// Signs up `email` and returns its key.
    async fn signed_up(&self, email: &str) -> String {
        let (status, signed) = self.json(json!({"email": email})).await;
        assert_eq!(status, StatusCode::CREATED);
        signed["secret"].as_str().unwrap().to_owned()
    }
}

/// A signed-up account is self-serve, named after its email, with no redirect
/// origins, and its secret authenticates.
async fn assert_email_only_account(harness: &Harness, signed: &Value, email: &str) {
    assert_eq!(signed["account"]["self_serve"], true);
    assert_eq!(signed["account"]["billing_email"], email);
    assert_eq!(signed["account"]["name"], email);
    assert_eq!(signed["account"]["redirect_origins"], json!([]));
    assert!(signed["key"]["id"].as_str().is_some());
    let secret = signed["secret"].as_str().unwrap();
    assert!(secret.starts_with("ck_"));
    let (status, account) = harness.get("/v1/account", secret).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(account["id"], signed["account"]["id"]);
}

#[tokio::test]
async fn closed_signup_answers_404_on_all_routes() {
    let harness = Harness::new(None).await;
    let (status, body) = harness.json(json!({"email": "a@example.com"})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "not_found");
    let (status, body) = harness.form("email=a%40example.com").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "not_found");
    let (status, _) = harness
        .send(Method::GET, "/signup", &[], String::new())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = harness.page("email=a%40example.com").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_email_alone_signs_up_as_json_or_form() {
    let harness = Harness::new(Some(10)).await;
    let (status, signed) = harness
        .json(json!({"email": " account@example.com "}))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_email_only_account(&harness, &signed, "account@example.com").await;

    // What `curl -d email=... URL` sends.
    let (status, signed) = harness.form("email=agent%40example.com").await;
    assert_eq!(status, StatusCode::CREATED);
    assert_email_only_account(&harness, &signed, "agent@example.com").await;

    // curl sends a plus as it is, and a form body reads that as a space.
    let (status, signed) = harness.form("email=agent+tag@example.com").await;
    assert_eq!(status, StatusCode::CREATED);
    assert_email_only_account(&harness, &signed, "agent+tag@example.com").await;

    let (status, signed) = harness
        .json(json!({"email": "blank@example.com", "name": "  "}))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(signed["account"]["name"], "blank@example.com");
}

#[tokio::test]
async fn name_and_redirect_origins_are_honoured_when_given() {
    let harness = Harness::new(Some(10)).await;
    let (status, signed) = harness
        .json(
            json!({"email": "account@example.com", "name": "New company",
            "redirect_origins": ["https://customer.example", "http://localhost:3000"]}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(signed["account"]["name"], "New company");
    assert_eq!(
        signed["account"]["redirect_origins"],
        json!(["https://customer.example", "http://localhost:3000"])
    );

    let (status, signed) = harness
        .form("email=form%40example.com&name=Form+co&redirect_origin=https%3A%2F%2Fa.example&redirect_origin=https%3A%2F%2Fb.example")
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(signed["account"]["name"], "Form co");
    assert_eq!(
        signed["account"]["redirect_origins"],
        json!(["https://a.example", "https://b.example"])
    );

    let (status, bad) = harness
        .json(json!({"email": "account@example.com", "redirect_origins": ["http://customer.example"]}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(bad["error"], "invalid_redirect_origin");
    let (status, bad) = harness
        .form("email=account%40example.com&redirect_origin=https%3A%2F%2Fa.example%2Fpath")
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(bad["error"], "invalid_redirect_origin");
}

#[tokio::test]
async fn bad_bodies_and_emails_are_refused() {
    let harness = Harness::new(Some(10)).await;
    let (status, bad) = harness.json(json!({"email": "invalid"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(bad["error"], "invalid_billing_email");
    let (status, bad) = harness.form("email=").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(bad["error"], "invalid_billing_email");

    for (content_type, body) in [
        ("application/json", r#"{"name":"No email"}"#),
        ("application/json", "not json"),
        (FORM, "name=No+email"),
        ("text/plain", "email=a@example.com"),
    ] {
        let (status, bad) = harness
            .api(content_type, &harness.fresh_ip(), body.to_owned())
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{content_type} {body}");
        assert_eq!(bad["error"], "invalid_request");
    }
    let (status, _) = harness
        .send(
            Method::POST,
            "/v1/signup",
            &[],
            "email=a@example.com".to_owned(),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_daily_cap_counts_every_signup() {
    let harness = Harness::new(Some(1)).await;
    assert_eq!(
        harness.json(json!({"email": "first@example.com"})).await.0,
        StatusCode::CREATED
    );
    let (status, second) = harness.json(json!({"email": "second@example.com"})).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(second["error"], "signup_limit");
}

#[tokio::test]
async fn one_email_signs_up_three_times_a_day_whatever_its_case() {
    let harness = Harness::new(Some(100)).await;
    for email in ["same@example.com", "Same@Example.com", "SAME@example.com"] {
        assert_eq!(
            harness.json(json!({"email": email})).await.0,
            StatusCode::CREATED,
            "{email}"
        );
    }
    let (status, fourth) = harness.form("email=same%40EXAMPLE.COM").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(fourth["error"], "signup_limit");
    assert_eq!(
        harness.json(json!({"email": "other@example.com"})).await.0,
        StatusCode::CREATED
    );
}

#[tokio::test]
async fn one_client_ip_signs_up_five_times_an_hour() {
    let harness = Harness::new(Some(100)).await;
    let body = |n: u32| json!({"email": format!("u{n}@example.com")}).to_string();
    // The load balancer appends the client, so the last entry is the one that counts.
    for n in 0..5 {
        let forwarded = format!("198.51.100.{n}, 203.0.113.7");
        assert_eq!(
            harness.api("application/json", &forwarded, body(n)).await.0,
            StatusCode::CREATED
        );
    }
    let (status, sixth) = harness
        .api("application/json", "198.51.100.99, 203.0.113.7", body(5))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(sixth["error"], "signup_limit");
    let (status, page) = harness
        .send(
            Method::POST,
            "/signup",
            &[
                (header::CONTENT_TYPE.as_str(), FORM),
                ("x-forwarded-for", "203.0.113.7"),
            ],
            "email=u6%40example.com".to_owned(),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(page.contains(r#"role="alert""#));
    assert_eq!(
        harness
            .api("application/json", "203.0.113.7, 198.51.100.1", body(7))
            .await
            .0,
        StatusCode::CREATED
    );
}

#[tokio::test]
async fn refused_signups_do_not_count_against_an_ip() {
    let harness = Harness::new(Some(100)).await;
    for _ in 0..6 {
        let (status, _) = harness
            .api(
                "application/json",
                "203.0.113.8",
                json!({"email": "bad"}).to_string(),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    assert_eq!(
        harness
            .api(
                "application/json",
                "203.0.113.8",
                json!({"email": "ok@example.com"}).to_string()
            )
            .await
            .0,
        StatusCode::CREATED
    );
}

#[tokio::test]
async fn form_page_has_one_field_and_shows_the_key_once() {
    let harness = Harness::new(Some(10)).await;
    let (status, form) = harness
        .send(Method::GET, "/signup", &[], String::new())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(form.matches(r#"name="email""#).count(), 1);
    // The only other input is the honeypot, hidden from people.
    assert_eq!(form.matches("<input").count(), 2);
    assert!(form.contains(r#"aria-hidden="true"><label>Website<input name="website""#));
    assert!(form.contains(r#"href="/terms""#));
    assert!(form.contains(r#"href="/privacy""#));

    let (status, page) = harness.page("email=person%40example.com&website=").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("ck_"));
    assert!(page.contains("person@example.com"));

    let (status, page) = harness.page("email=%22%3E%3Cscript%3Ex").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(page.contains(r#"role="alert""#));
    assert!(!page.contains("\"><script>"));
    assert!(page.contains("&quot;"));
    assert!(!page.contains("ck_"));
}

#[tokio::test]
async fn a_filled_honeypot_creates_nothing() {
    let harness = Harness::new(Some(10)).await;
    let (status, page) = harness
        .page("email=bot%40example.com&website=https%3A%2F%2Fspam.example")
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(page.contains(r#"value="bot@example.com""#));
    assert!(!page.contains("ck_"));
    // The same address is unused: it still has all its signups.
    for _ in 0..3 {
        assert_eq!(
            harness.json(json!({"email": "bot@example.com"})).await.0,
            StatusCode::CREATED
        );
    }
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn a_new_account_creates_a_session_without_a_redirect_url() {
    let harness = Harness::new(Some(10)).await;
    let (_, signed) = harness.json(json!({"email": "account@example.com"})).await;
    let secret = signed["secret"].as_str().unwrap();
    let link = harness.mailer.last_path("account@example.com");
    assert_eq!(harness.follow(&link).await.0, StatusCode::OK);
    let session = || async {
        let bearer = format!("Bearer {secret}");
        let (status, text) = harness
            .send(
                Method::POST,
                "/v1/connect-sessions",
                &[
                    (header::AUTHORIZATION.as_str(), &bearer),
                    (header::CONTENT_TYPE.as_str(), "application/json"),
                ],
                json!({"external_user_id": "u1", "app_id": "testapp"}).to_string(),
            )
            .await;
        (status, serde_json::from_str::<Value>(&text).unwrap())
    };
    // `testapp` is Connect's own app, which a self-serve account cannot use.
    let (status, body) = session().await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "own_client_required");
    sqlx::query("UPDATE customers SET self_serve = false")
        .execute(harness.database.pool())
        .await
        .unwrap();
    let (status, body) = session().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["connect_url"]
            .as_str()
            .unwrap()
            .starts_with("https://connect.example/")
    );
}

#[tokio::test]
async fn signup_mails_one_link_and_gates_the_key_until_it_is_followed() {
    let harness = Harness::new(Some(10)).await;
    let (status, signed) = harness.json(json!({"email": "new@example.com"})).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(signed["account"]["email_verified"], false);
    let key = signed["secret"].as_str().unwrap();
    let links = harness.mailer.links();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].0, "new@example.com");
    assert!(
        links[0]
            .1
            .starts_with("https://connect.example/verify?token=")
    );

    let (status, body) = harness.connect_session(key).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "email_unverified");
    let (status, body) = harness
        .call(
            Method::POST,
            "/v1/users/u1/mcp/testapp",
            key,
            Some(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "email_unverified");
    assert!(!harness.email_verified(key).await);

    let link = harness.mailer.last_path("new@example.com");
    let (status, page, private) = harness.follow(&link).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Email confirmed"));
    assert!(private);
    assert!(harness.email_verified(key).await);
    let (status, body) = harness.connect_session(key).await;
    assert_ne!(body["error"], "email_unverified", "{status}");

    let (status, page, private) = harness.follow(&link).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(page.contains("used or expired"));
    assert!(page.contains("/v1/account/email/verification"));
    assert!(private);
}

#[tokio::test]
async fn a_missing_or_unknown_token_gets_the_expired_page() {
    let harness = Harness::new(Some(10)).await;
    for path in [
        "/verify",
        "/verify?token=",
        "/verify?token=nope",
        "/verify?x=1",
    ] {
        let (status, page, private) = harness.follow(path).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
        assert!(page.contains("used or expired"), "{path}");
        assert!(private, "{path}");
    }
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect tests use runtime-checked SQLx queries against their own test database"
)]
async fn an_expired_link_does_not_verify() {
    let harness = Harness::new(Some(10)).await;
    let key = harness.signed_up("late@example.com").await;
    sqlx::query("UPDATE email_verifications SET expires_at = now() - interval '1 minute'")
        .execute(harness.database.pool())
        .await
        .unwrap();
    let link = harness.mailer.last_path("late@example.com");
    assert_eq!(harness.follow(&link).await.0, StatusCode::BAD_REQUEST);
    assert!(!harness.email_verified(&key).await);
    assert_eq!(harness.connect_session(&key).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn resend_mails_another_link_three_an_hour_and_stops_once_proven() {
    let harness = Harness::new(Some(10)).await;
    let key = harness.signed_up("again@example.com").await;
    // Signup sent the first; two more fit in the hour.
    for sent in 2..=3 {
        let (status, body) = harness.resend(&key).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(body["status"], "sent");
        assert_eq!(harness.mailer.links().len(), sent);
    }
    let (status, body) = harness.resend(&key).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["error"], "verification_limit");
    assert_eq!(harness.mailer.links().len(), 3);

    let link = harness.mailer.last_path("again@example.com");
    assert_eq!(harness.follow(&link).await.0, StatusCode::OK);
    let (status, body) = harness.resend(&key).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "email_verified");
}

#[tokio::test]
async fn resend_with_no_billing_email_is_refused() {
    let harness = Harness::new(Some(10)).await;
    let key = harness.signed_up("gone@example.com").await;
    let (status, _) = harness
        .call(
            Method::PATCH,
            "/v1/account",
            &key,
            Some(json!({"billing_email": null})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = harness.resend(&key).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "billing_email_required");
}

#[tokio::test]
async fn changing_the_billing_email_rearms_and_mails_the_new_address() {
    let harness = Harness::new(Some(10)).await;
    let key = harness.signed_up("old@example.com").await;
    let unused = harness.mailer.last_path("old@example.com");
    let (status, _) = harness
        .call(Method::POST, "/v1/account/email/verification", &key, None)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let first = harness.mailer.last_path("old@example.com");
    assert_eq!(harness.follow(&first).await.0, StatusCode::OK);
    assert!(harness.email_verified(&key).await);

    // The same address in other letters changes nothing and mails nothing.
    let (status, account) = harness
        .call(
            Method::PATCH,
            "/v1/account",
            &key,
            Some(json!({"billing_email": "OLD@example.com"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(account["email_verified"], true);
    assert_eq!(harness.mailer.links().len(), 2);

    let (status, account) = harness
        .call(
            Method::PATCH,
            "/v1/account",
            &key,
            Some(json!({"billing_email": "new@example.com"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(account["email_verified"], false);
    let (status, body) = harness.connect_session(&key).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "email_unverified");
    assert_eq!(harness.mailer.links().len(), 3);

    // A link for the old address no longer proves anything.
    assert_eq!(harness.follow(&unused).await.0, StatusCode::BAD_REQUEST);
    assert!(!harness.email_verified(&key).await);
    let link = harness.mailer.last_path("new@example.com");
    assert_eq!(harness.follow(&link).await.0, StatusCode::OK);
    assert!(harness.email_verified(&key).await);
}

#[tokio::test]
async fn an_operator_made_customer_is_never_gated() {
    let harness = Harness::new(None).await;
    let (status, created) = harness
        .call(
            Method::POST,
            "/v1/operator/customers",
            OPERATOR_KEY,
            Some(json!({"name": "Managed", "redirect_origins": ["https://managed.example"], "billing_email": "ops@example.com"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let key = created["secret"].as_str().unwrap();
    assert!(harness.email_verified(key).await);
    let (_, body) = harness.connect_session(key).await;
    assert_ne!(body["error"], "email_unverified");
    let (status, _) = harness
        .call(
            Method::PATCH,
            "/v1/account",
            key,
            Some(json!({"billing_email": "other@example.com"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(harness.email_verified(key).await);
    assert!(harness.mailer.links().is_empty());
}

#[tokio::test]
async fn signup_succeeds_when_the_link_cannot_be_mailed() {
    let harness = Harness::with_mailer(
        Some(10),
        RecordingMailer {
            fail: true,
            ..RecordingMailer::default()
        },
    )
    .await;
    let (status, signed) = harness.json(json!({"email": "nomail@example.com"})).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(signed["account"]["email_verified"], false);
    let key = signed["secret"].as_str().unwrap();
    let (status, body) = harness.resend(key).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(body["error"], "mail_failed");

    let (status, page) = harness.page("email=page%40example.com").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("ck_"));
}

#[tokio::test]
async fn the_created_page_says_a_link_was_mailed() {
    let harness = Harness::new(Some(10)).await;
    let (status, page) = harness.page("email=person%40example.com").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("We mailed a link to <strong>person@example.com</strong>"));
    assert!(page.contains("email_unverified"));
    assert_eq!(harness.mailer.links().len(), 1);
}
