#![expect(
    clippy::disallowed_methods,
    reason = "tests seed and inspect Connect's own database with runtime-checked queries"
)]

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::{body::Body, http::Request};
use base64::engine::general_purpose::STANDARD;
use http_body_util::BodyExt as _;
use sqlx::Row as _;
use tower::ServiceExt as _;
use uuid::Uuid;

use super::*;
use crate::test_support::TestDatabase;
use crate::{
    AppState,
    domain::{Service, oauth::OAuthService},
    outbound::{
        EnvelopeCipher, LocalKeyWrapper, PostgresRepository, mcp::VendorMcp, oauth::VendorOAuth,
    },
};

const SEEDED_USER: &str = "seeded-user-77";
const SEEDED_CUSTOMER: &str = "Seeded Customer Inc";
const CIPHERTEXT_MARKER: &str = "CIPHERTEXT-MARKER";
const OAUTH_CLIENT_MARKER: &str = "OAUTH-CLIENT-MARKER";
const IP: &str = "203.0.113.9";
/// The test deployment's authenticator secret (RFC 6238's own).
const TOTP_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

fn totp() -> Arc<connect_platform::Totp> {
    Arc::new(connect_platform::Totp::from_base32(TOTP_SECRET).unwrap())
}

/// The authenticator's code right now.
fn totp_now() -> String {
    totp().code_at(connect_platform::now_secs())
}

/// A well-formed authenticator code that is none of the ones accepted now.
fn wrong_totp() -> String {
    let totp = totp();
    let now = connect_platform::now_secs();
    (0..1000_u32)
        .map(|n| format!("{n:06}"))
        .find(|code| !totp.verify(code, now))
        .unwrap()
}

#[derive(Default)]
struct FakeMailer {
    delivered: Mutex<Vec<(String, String)>>,
    fail: bool,
}

#[async_trait]
impl Mailer for FakeMailer {
    async fn deliver_code(&self, to: &str, code: &str) -> Result<(), MailError> {
        self.delivered
            .lock()
            .unwrap()
            .push((to.to_owned(), code.to_owned()));
        if self.fail {
            return Err(MailError("refused".to_owned()));
        }
        Ok(())
    }

    async fn deliver_verification(&self, _to: &str, _link: &str) -> Result<(), MailError> {
        Err(MailError("not for admin".to_owned()))
    }
}

impl FakeMailer {
    fn count(&self) -> usize {
        self.delivered.lock().unwrap().len()
    }

    fn last(&self) -> (String, String) {
        self.delivered.lock().unwrap().last().unwrap().clone()
    }
}

struct Harness {
    database: TestDatabase,
    mailer: Arc<FakeMailer>,
    app: Router,
}

fn app(pool: PgPool, admin: Option<Arc<Admin>>) -> Router {
    let apps = connect_registry::all_apps().unwrap();
    let wrapper = Arc::new(LocalKeyWrapper::from_base64(&STANDARD.encode([7_u8; 32])).unwrap());
    let repository = Arc::new(PostgresRepository::new(pool));
    let service = Arc::new(Service::new(repository.clone()));
    let oauth = Arc::new(OAuthService::new(
        repository,
        Arc::new(EnvelopeCipher::new(wrapper)),
        Arc::new(VendorOAuth::new().unwrap()),
        apps,
        url::Url::parse("http://localhost:8080").unwrap(),
        std::collections::HashMap::new(),
    ));
    crate::router(AppState {
        apps,
        service,
        oauth,
        mcp_http: VendorMcp::new().unwrap(),
        google_drive: crate::outbound::google_drive::GoogleDriveApi::new().unwrap(),
        google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
        slack: crate::outbound::slack::SlackApi::new().unwrap(),
        autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
        highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
        admin,
        mailer: None,
        signup_daily_limit: None,
    })
}

impl Harness {
    async fn new() -> Self {
        Self::with_mailer(FakeMailer::default()).await
    }

    async fn with_mailer(mailer: FakeMailer) -> Self {
        let database = TestDatabase::new().await;
        let mailer = Arc::new(mailer);
        let apps = connect_registry::all_apps().unwrap();
        let admin = Arc::new(Admin::new(
            database.pool().clone(),
            apps,
            mailer.clone() as Arc<dyn Mailer>,
            totp(),
        ));
        let app = app(database.pool().clone(), Some(admin));
        Self {
            database,
            mailer,
            app,
        }
    }

    fn pool(&self) -> &PgPool {
        self.database.pool()
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, HeaderMap, String) {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        (
            parts.status,
            parts.headers,
            String::from_utf8(body.to_vec()).unwrap(),
        )
    }

    async fn post(&self, path: &str, fields: &[(&str, &str)]) -> (StatusCode, HeaderMap, String) {
        self.post_from(IP, path, fields).await
    }

    async fn post_from(
        &self,
        ip: &str,
        path: &str,
        fields: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap, String) {
        // A verify carries the current authenticator code unless the test
        // gives its own (or `("totp", "")` for none), so each test is about
        // the factor it names.
        let totp = totp_now();
        let mut fields: Vec<(&str, &str)> = fields.to_vec();
        if path == "/admin/verify" && !fields.iter().any(|(name, _)| *name == "totp") {
            fields.push(("totp", &totp));
        }
        let form = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(
                fields
                    .iter()
                    .filter(|(name, value)| !(*name == "totp" && value.is_empty())),
            )
            .finish();
        self.send(
            Request::post(path)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header("x-forwarded-for", ip)
                .body(Body::from(form))
                .unwrap(),
        )
        .await
    }

    async fn get(&self, uri: &str, cookie: Option<&str>) -> (StatusCode, HeaderMap, String) {
        let mut request = Request::get(uri);
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, format!("{COOKIE}={cookie}"));
        }
        self.send(request.body(Body::empty()).unwrap()).await
    }

    /// Requests a code and waits for it to reach the fake.
    async fn request_code(&self, email: &str) -> String {
        let before = self.mailer.count();
        self.post("/admin/login", &[("email", email)]).await;
        self.wait_for_deliveries(before + 1).await;
        self.mailer.last().1
    }

    async fn wait_for_deliveries(&self, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.mailer.count() < count {
            assert!(Instant::now() < deadline, "no delivery arrived");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Signs in and returns the session token.
    async fn sign_in(&self, email: &str) -> String {
        let code = self.request_code(email).await;
        let (status, headers, _) = self
            .post("/admin/verify", &[("email", email), ("code", &code)])
            .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        cookie_value(&headers)
    }

    async fn seed_connection(&self, customer: Uuid, user: &str, app_id: &str, status: &str) {
        let connection = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO connections \
             (id, customer_id, external_user_id, app_id, status, scopes, oauth_client_id) \
             VALUES ($1, $2, $3, $4, $5, '{}', $6)",
        )
        .bind(connection)
        .bind(customer)
        .bind(user)
        .bind(app_id)
        .bind(status)
        .bind(OAUTH_CLIENT_MARKER)
        .execute(self.pool())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO grants (connection_id, ciphertext, nonce, encrypted_data_key, \
             kms_key_id, encryption_version, access_token_expires_at) \
             VALUES ($1, $2, $3, $4, $5, 1, '2031-02-03 04:05:00+00')",
        )
        .bind(connection)
        .bind(CIPHERTEXT_MARKER.as_bytes())
        .bind([0_u8; 12].as_slice())
        .bind(CIPHERTEXT_MARKER.as_bytes())
        .bind(CIPHERTEXT_MARKER)
        .execute(self.pool())
        .await
        .unwrap();
    }

    async fn seed_customer(&self, name: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query("INSERT INTO customers (id, name) VALUES ($1, $2)")
            .bind(id)
            .bind(name)
            .execute(self.pool())
            .await
            .unwrap();
        id
    }

    async fn seed(&self) {
        let customer = self.seed_customer(SEEDED_CUSTOMER).await;
        self.seed_connection(customer, SEEDED_USER, "notion", "active")
            .await;
        self.seed_connection(customer, "second-user", "not_in_registry", "needs_reauth")
            .await;
    }

    async fn scalar_count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(self.pool())
            .await
            .unwrap()
    }
}

fn cookie_value(headers: &HeaderMap) -> String {
    let cookie = headers[header::SET_COOKIE].to_str().unwrap();
    cookie
        .strip_prefix(&format!("{COOKIE}="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

fn assert_security_headers(headers: &HeaderMap) {
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
    assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
    assert_eq!(
        headers["content-security-policy"],
        "default-src 'none'; img-src 'self'; style-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'"
    );
}

#[test]
fn only_the_operator_address_may_sign_in() {
    for (input, expected) in [
        ("connect@macro.com", "connect@macro.com"),
        ("CONNECT@MACRO.COM", "connect@macro.com"),
        (" connect@macro.com ", "connect@macro.com"),
    ] {
        assert_eq!(allowed_email(input).as_deref(), Some(expected), "{input}");
    }
    let too_long = "a".repeat(300);
    let long_local = format!("{}@macro.com", "a".repeat(300));
    let long_domain = format!("a@{}.macro.com", "a".repeat(300));
    for input in [
        "a@macro.com",
        "someone.else@macro.com",
        "connect+tag@macro.com",
        "first.last@macro.com",
        "connect@macro.com.evil.example",
        OPERATOR_EMAIL.replace('@', "@sub.").as_str(),
        "connect@evil.example",
        "<connect@macro.com>",
        "a@macro.com.evil.example",
        "a@evil.example",
        OPERATOR_EMAIL.replace("connect@", "a@sub.").as_str(),
        OPERATOR_EMAIL
            .replace("connect@", "a@")
            .replace(".com", ".co")
            .as_str(),
        "a@macro.com.",
        "\"a@b\"@macro.com",
        "\"a\"@macro.com",
        "a@b@macro.com",
        "Name <a@macro.com>",
        "<a@macro.com>",
        " <a@macro.com>",
        "a@macro.com>",
        "a@macro.com\n",
        "\na@macro.com",
        "a@macro.com \n",
        "\ta@macro.com",
        "a @macro.com",
        "a\r\nBcc: b@evil.example@macro.com",
        "a@evil.example,b@macro.com",
        "a%evil.com@macro.com",
        "a!b@macro.com",
        "\u{e9}@macro.com",
        "a@[1.2.3.4]",
        "a@macro\u{2024}com",
        "@macro.com",
        "a@",
        "macro.com",
        "",
        " ",
        too_long.as_str(),
        long_local.as_str(),
        long_domain.as_str(),
    ] {
        assert_eq!(allowed_email(input), None, "{input:?}");
    }
}

#[test]
fn codes_come_from_the_unambiguous_alphabet() {
    for _ in 0..200 {
        let code = new_code();
        assert_eq!(code.len(), CODE_LENGTH);
        assert!(
            code.bytes()
                .all(|byte| CODE_ALPHABET.contains(&byte) && !b"ILOU".contains(&byte)),
            "{code}"
        );
    }
    assert_eq!(normalize_code(" abcd-2345 "), "ABCD2345");
}

#[test]
fn client_ip_is_the_last_forwarded_entry() {
    let bucket = |values: &[&str]| {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append("x-forwarded-for", HeaderValue::from_str(value).unwrap());
        }
        client_ip_bucket(&headers)
    };
    assert_eq!(bucket(&["1.1.1.1"]), "ip:1.1.1.1");
    assert_eq!(bucket(&["6.6.6.6, 1.1.1.1"]), "ip:1.1.1.1");
    assert_eq!(bucket(&["6.6.6.6", "1.1.1.1"]), "ip:1.1.1.1");
    assert_eq!(bucket(&["2001:db8::1"]), "ip:2001:db8::1");
    assert_eq!(bucket(&[]), "ip:unknown");
    assert_eq!(bucket(&["1.1.1.1, nonsense"]), "ip:unknown");
}

#[tokio::test]
async fn admin_is_not_routed_when_unconfigured() {
    let database = TestDatabase::new().await;
    let router = app(database.pool().clone(), None);
    let response = router
        .oneshot(Request::get("/admin").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn logged_out_dashboard_is_401_with_no_data() {
    let harness = Harness::new().await;
    harness.seed().await;
    for cookie in [None, Some("not-a-real-session")] {
        let (status, headers, body) = harness.get("/admin?app=notion", cookie).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_security_headers(&headers);
        assert!(body.contains("action=\"/admin/login\""));
        assert!(!body.contains(SEEDED_USER));
        assert!(!body.contains(SEEDED_CUSTOMER));
        assert!(!body.contains("<table"));
    }
    // Duplicate filters can't trip an extractor into answering before the check.
    let (status, _, _) = harness.get("/admin?app=a&app=b&page=x", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn disallowed_address_gets_the_identical_response_and_no_delivery() {
    let harness = Harness::new().await;
    let (allowed_status, allowed_headers, allowed_body) = harness
        .post("/admin/login", &[("email", "connect@macro.com")])
        .await;
    harness.wait_for_deliveries(1).await;
    let (status, headers, body) = harness
        .post("/admin/login", &[("email", "connec@macr0.test")])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(status, allowed_status);
    assert_eq!(headers, allowed_headers);
    assert_eq!(
        body,
        allowed_body.replace("connect@macro.com", "connec@macr0.test")
    );
    assert!(body.contains(SENT_MESSAGE));
    assert_security_headers(&headers);

    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(harness.mailer.count(), 1);
    assert_eq!(harness.mailer.last().0, "connect@macro.com");
    assert_eq!(
        harness
            .scalar_count("SELECT count(*) FROM admin_login_codes WHERE email LIKE '%macr0%'")
            .await,
        0
    );
    assert_eq!(
        harness
            .scalar_count(
                "SELECT count(*) FROM admin_login_throttle WHERE bucket LIKE 'email:%macr0%'"
            )
            .await,
        0
    );
}

#[tokio::test]
async fn login_echoes_the_input_escaped() {
    let harness = Harness::new().await;
    let (status, _, body) = harness
        .post("/admin/login", &[("email", "\"><script>x</script>")])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body.contains("<script>"));
    assert!(body.contains("&quot;&gt;&lt;script&gt;"));
}

#[tokio::test]
async fn a_failed_delivery_changes_nothing_in_the_response() {
    let harness = Harness::with_mailer(FakeMailer {
        fail: true,
        ..FakeMailer::default()
    })
    .await;
    let (status, _, body) = harness
        .post("/admin/login", &[("email", "connect@macro.com")])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(SENT_MESSAGE));
    harness.wait_for_deliveries(1).await;
}

#[tokio::test]
async fn code_signs_in_with_a_strict_cookie_and_the_dashboard_shows_no_secrets() {
    let harness = Harness::new().await;
    harness.seed().await;
    let code = harness.request_code("CONNECT@MACRO.COM").await;
    assert_eq!(harness.mailer.last().0, "connect@macro.com");

    // Lowercase with a dash and spaces still counts.
    let typed = format!(
        " {}-{} ",
        code[..4].to_ascii_lowercase(),
        code[4..].to_ascii_lowercase()
    );
    let (status, headers, _) = harness
        .post(
            "/admin/verify",
            &[("email", "connect@macro.com"), ("code", &typed)],
        )
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(headers[header::LOCATION], "/admin");
    assert_security_headers(&headers);
    let cookie = headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.starts_with("connect_admin_session="), "{cookie}");
    assert!(
        cookie.ends_with("; Path=/admin; HttpOnly; Secure; SameSite=Strict; Max-Age=28800"),
        "{cookie}"
    );
    let token = cookie_value(&headers);
    assert_eq!(URL_SAFE_NO_PAD.decode(&token).unwrap().len(), 32);

    let (status, headers, body) = harness.get("/admin", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_security_headers(&headers);
    assert!(body.contains("Signed in as connect@macro.com"));
    assert!(body.contains("action=\"/admin/logout\""));
    assert!(body.contains(SEEDED_USER));
    assert!(body.contains(SEEDED_CUSTOMER));
    assert!(body.contains("Customers <b>1</b>"));
    assert!(body.contains("Users <b>2</b>"));
    assert!(body.contains("Connections <b>2</b>"));
    assert!(body.contains("Needs re-auth <b>1</b>"));
    // Registry name for a known app, the id for an unknown one.
    assert!(body.contains(">Notion</a></td><td>1</td><td>0</td>"));
    assert!(body.contains(">not_in_registry</a></td><td>0</td><td>1</td>"));
    assert!(body.contains(&format!(
        "<tr><td>{SEEDED_CUSTOMER}</td><td>2</td><td>2</td></tr>"
    )));
    assert!(body.contains("2031-02-03 04:05 UTC"));
    assert!(!body.contains(CIPHERTEXT_MARKER));
    assert!(!body.contains(&STANDARD.encode(CIPHERTEXT_MARKER)));
    assert!(!body.contains(OAUTH_CLIENT_MARKER));
    assert!(!body.contains(&token));
}

#[tokio::test]
async fn a_code_works_only_once() {
    let harness = Harness::new().await;
    let code = harness.request_code("connect@macro.com").await;
    let form = [("email", "connect@macro.com"), ("code", code.as_str())];
    let (status, _, _) = harness.post("/admin/verify", &form).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let (status, headers, body) = harness.post("/admin/verify", &form).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!headers.contains_key(header::SET_COOKIE));
    assert!(body.contains(FAILED_MESSAGE));
    assert!(body.contains("action=\"/admin/verify\""));
}

#[tokio::test]
async fn the_emailed_code_alone_never_signs_in() {
    let harness = Harness::new().await;
    let code = harness.request_code("connect@macro.com").await;
    let wrong = wrong_totp();
    for totp in ["", wrong.as_str(), "12345", "abcdef"] {
        let form = [
            ("email", "connect@macro.com"),
            ("code", code.as_str()),
            ("totp", totp),
        ];
        let (status, headers, body) = harness.post("/admin/verify", &form).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "totp {totp:?}");
        assert!(!headers.contains_key(header::SET_COOKIE));
        assert!(body.contains(FAILED_MESSAGE));
    }
    // Each miss spent an attempt on the emailed code, which is still good for
    // the one left: with both factors it signs in.
    let form = [("email", "connect@macro.com"), ("code", code.as_str())];
    let (status, headers, _) = harness.post("/admin/verify", &form).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert!(headers.contains_key(header::SET_COOKIE));
}

#[tokio::test]
async fn the_authenticator_code_alone_never_signs_in() {
    let harness = Harness::new().await;
    let code = harness.request_code("connect@macro.com").await;
    let form = [("email", "connect@macro.com"), ("code", wrong_code(&code))];
    let (status, headers, _) = harness.post("/admin/verify", &form).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!headers.contains_key(header::SET_COOKIE));
}

#[tokio::test]
async fn the_sign_in_form_asks_for_both_factors() {
    let harness = Harness::new().await;
    let (_, _, body) = harness
        .post("/admin/login", &[("email", "connect@macro.com")])
        .await;
    assert!(body.contains("name=\"code\""));
    assert!(body.contains("name=\"totp\""));
}

/// A well-formed guess that is not the code.
fn wrong_code(code: &str) -> &'static str {
    if code == "00000000" {
        "11111111"
    } else {
        "00000000"
    }
}

#[tokio::test]
async fn five_wrong_guesses_lock_the_code_for_the_right_one() {
    let harness = Harness::new().await;
    let code = harness.request_code("connect@macro.com").await;
    let mut pages = Vec::new();
    for _ in 0..5 {
        let (status, _, body) = harness
            .post(
                "/admin/verify",
                &[("email", "connect@macro.com"), ("code", wrong_code(&code))],
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        pages.push(body);
    }
    let (status, headers, body) = harness
        .post(
            "/admin/verify",
            &[("email", "connect@macro.com"), ("code", &code)],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!headers.contains_key(header::SET_COOKIE));
    // A locked code reads exactly like a wrong one.
    assert_eq!(body, pages[0]);
    assert_eq!(
        harness
            .scalar_count("SELECT count(*) FROM admin_sessions")
            .await,
        0
    );
}

#[tokio::test]
async fn the_fifth_guess_may_still_be_right() {
    let harness = Harness::new().await;
    let code = harness.request_code("connect@macro.com").await;
    for _ in 0..4 {
        harness
            .post(
                "/admin/verify",
                &[("email", "connect@macro.com"), ("code", wrong_code(&code))],
            )
            .await;
    }
    let (status, _, _) = harness
        .post(
            "/admin/verify",
            &[("email", "connect@macro.com"), ("code", &code)],
        )
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn concurrent_guesses_cannot_exceed_the_attempt_limit() {
    let harness = Harness::new().await;
    harness.request_code("connect@macro.com").await;
    let store = Arc::new(AdminStore::new(harness.pool().clone()));
    let guesses = (0..20).map(|index| {
        let store = store.clone();
        tokio::spawn(async move {
            let token_hash = sha256(index.to_string().as_bytes());
            store
                .consume_code(
                    "connect@macro.com",
                    MAX_CODE_ATTEMPTS,
                    |_, _| false,
                    NewSession {
                        token_hash: &token_hash,
                        lifetime_secs: 60.0,
                    },
                )
                .await
                .unwrap()
        })
    });
    for result in futures::future::join_all(guesses).await {
        assert!(!result.unwrap());
    }
    assert_eq!(
        harness
            .scalar_count("SELECT attempts::bigint FROM admin_login_codes")
            .await,
        i64::from(MAX_CODE_ATTEMPTS)
    );
}

#[tokio::test]
async fn an_expired_code_fails() {
    let harness = Harness::new().await;
    let code = harness.request_code("connect@macro.com").await;
    sqlx::query("UPDATE admin_login_codes SET expires_at = now() - interval '1 second'")
        .execute(harness.pool())
        .await
        .unwrap();
    let (status, _, body) = harness
        .post(
            "/admin/verify",
            &[("email", "connect@macro.com"), ("code", &code)],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains(FAILED_MESSAGE));
}

#[tokio::test]
async fn codes_live_ten_minutes_and_sessions_eight_hours() {
    let harness = Harness::new().await;
    harness.sign_in("connect@macro.com").await;
    assert_eq!(
        harness
            .scalar_count(
                "SELECT count(*) FROM admin_login_codes \
                 WHERE expires_at BETWEEN now() + interval '9 minutes' AND now() + interval '10 minutes'"
            )
            .await,
        1
    );
    assert_eq!(
        harness
            .scalar_count(
                "SELECT count(*) FROM admin_sessions \
                 WHERE expires_at BETWEEN now() + interval '7 hours 59 minutes' AND now() + interval '8 hours'"
            )
            .await,
        1
    );
}

#[tokio::test]
async fn a_new_code_invalidates_the_earlier_one() {
    let harness = Harness::new().await;
    let first = harness.request_code("connect@macro.com").await;
    let second = harness.request_code("connect@macro.com").await;
    assert_ne!(first, second);
    let (status, _, _) = harness
        .post(
            "/admin/verify",
            &[("email", "connect@macro.com"), ("code", &first)],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = harness
        .post(
            "/admin/verify",
            &[("email", "connect@macro.com"), ("code", &second)],
        )
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn verify_treats_a_disallowed_address_like_a_wrong_code() {
    let harness = Harness::new().await;
    let code = harness.request_code("connect@macro.com").await;
    let (_, wrong_headers, wrong_body) = harness
        .post(
            "/admin/verify",
            &[("email", "ab@macro.com"), ("code", wrong_code(&code))],
        )
        .await;
    let (status, headers, body) = harness
        .post(
            "/admin/verify",
            &[("email", "b@macr0.test"), ("code", &code)],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers, wrong_headers);
    assert_eq!(body, wrong_body.replace("ab@macro.com", "b@macr0.test"));
}

#[tokio::test]
async fn an_expired_session_is_refused_and_later_cleaned_up() {
    let harness = Harness::new().await;
    let token = harness.sign_in("connect@macro.com").await;
    sqlx::query("UPDATE admin_sessions SET expires_at = now() - interval '1 second'")
        .execute(harness.pool())
        .await
        .unwrap();
    let (status, _, body) = harness.get("/admin", Some(&token)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!body.contains("Signed in"));

    let token = harness.sign_in("connect@macro.com").await;
    let (status, _, _) = harness.get("/admin", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        harness
            .scalar_count("SELECT count(*) FROM admin_sessions")
            .await,
        1
    );
}

#[tokio::test]
async fn the_address_throttle_silently_withholds_the_fourth_code() {
    let harness = Harness::new().await;
    for _ in 0..4 {
        let (status, _, body) = harness
            .post("/admin/login", &[("email", "CONNECT@macro.com")])
            .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(SENT_MESSAGE));
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness
        .scalar_count(
            "SELECT count(*) FROM admin_login_throttle WHERE bucket = 'email:connect@macro.com'",
        )
        .await
        < 4
    {
        assert!(Instant::now() < deadline, "tasks did not finish");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    harness.wait_for_deliveries(3).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(harness.mailer.count(), 3);
}

#[tokio::test]
async fn another_macro_address_gets_no_code_and_no_way_in() {
    let harness = Harness::new().await;
    let code = harness.request_code("connect@macro.com").await;
    for email in ["someone.else@macro.com", "connect+tag@macro.com"] {
        let (status, _, body) = harness.post("/admin/login", &[("email", email)]).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(SENT_MESSAGE));
        let (status, headers, _) = harness
            .post("/admin/verify", &[("email", email), ("code", &code)])
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(headers.get(header::SET_COOKIE).is_none());
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(harness.mailer.count(), 1);
    assert_eq!(
        harness
            .scalar_count(
                "SELECT count(*) FROM admin_login_codes WHERE email <> 'connect@macro.com'"
            )
            .await,
        0
    );
}

#[tokio::test]
async fn a_session_for_another_macro_address_is_refused() {
    let harness = Harness::new().await;
    let token = "left-over-session-from-before-the-operator-only-rule";
    sqlx::query(
        "INSERT INTO admin_sessions (token_hash, email, expires_at) \
         VALUES ($1, 'someone.else@macro.com', now() + interval '1 hour')",
    )
    .bind(sha256(token.as_bytes()))
    .execute(harness.pool())
    .await
    .unwrap();
    let path = "/admin";
    let (status, _, body) = harness.get(path, Some(token)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    assert!(!body.contains(SEEDED_CUSTOMER), "{path}");
    assert!(!body.contains("Signed in"), "{path}");

    let token = harness.sign_in("connect@macro.com").await;
    let (status, _, _) = harness.get(path, Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{path}");
}

#[tokio::test]
async fn the_ip_throttle_covers_login_and_verify_for_every_address_alike() {
    let harness = Harness::new().await;
    for index in 0..IP_LIMIT {
        let path = if index % 2 == 0 {
            "/admin/login"
        } else {
            "/admin/verify"
        };
        let (status, _, _) = harness
            .post(
                path,
                &[("email", "nobody@evil.example"), ("code", "00000000")],
            )
            .await;
        assert_ne!(status, StatusCode::TOO_MANY_REQUESTS);
    }
    let mut pages = Vec::new();
    for (path, email) in [
        ("/admin/login", "connect@macro.com"),
        ("/admin/login", "a@evil.example"),
        ("/admin/verify", "connect@macro.com"),
    ] {
        let (status, headers, body) = harness
            .post(path, &[("email", email), ("code", "00000000")])
            .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_security_headers(&headers);
        pages.push(body);
    }
    assert_eq!(pages[0], pages[1]);
    assert_eq!(pages[0], pages[2]);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(harness.mailer.count(), 0);

    // The bucket is the ALB's entry, not whatever the client put before it.
    let (status, _, _) = harness
        .post_from(
            &format!("198.51.100.1, {IP}"),
            "/admin/login",
            &[("email", "connect@macro.com")],
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let (status, _, _) = harness
        .post_from(
            &format!("{IP}, 198.51.100.1"),
            "/admin/login",
            &[("email", "connect@macro.com")],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn logout_kills_the_session_on_the_server() {
    let harness = Harness::new().await;
    let token = harness.sign_in("connect@macro.com").await;
    let (status, _, _) = harness.get("/admin", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);

    let (status, headers, _) = harness
        .send(
            Request::post("/admin/logout")
                .header(header::COOKIE, format!("{COOKIE}={token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(headers[header::LOCATION], "/admin");
    assert_security_headers(&headers);
    let cleared = headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
    assert_eq!(cookie_value(&headers), "");

    // Replaying the old cookie gets nothing.
    let (status, _, _) = harness.get("/admin", Some(&token)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        harness
            .scalar_count("SELECT count(*) FROM admin_sessions")
            .await,
        0
    );
}

#[tokio::test]
async fn dashboard_escapes_stored_values_and_filters() {
    let harness = Harness::new().await;
    let customer = harness.seed_customer("<b>Evil Inc</b>").await;
    harness
        .seed_connection(
            customer,
            "<script>alert(1)</script>",
            "<i>app</i>",
            "active",
        )
        .await;
    let token = harness.sign_in("connect@macro.com").await;
    for uri in [
        "/admin",
        "/admin?app=%22%3E%3Cscript%3Ealert(2)%3C/script%3E",
        "/admin?user=%22%3E%3Cscript%3Ealert(3)%3C/script%3E",
    ] {
        let (status, _, body) = harness.get(uri, Some(&token)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(!body.contains("<script>"), "{uri}");
        assert!(!body.contains("<b>Evil"), "{uri}");
        assert!(!body.contains("<i>app"), "{uri}");
    }
    let (_, _, body) = harness.get("/admin", Some(&token)).await;
    assert!(body.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(body.contains("&lt;b&gt;Evil Inc&lt;/b&gt;"));
}

#[tokio::test]
async fn users_filter_by_app_and_status() {
    let harness = Harness::new().await;
    harness.seed().await;
    let token = harness.sign_in("connect@macro.com").await;
    let (_, _, body) = harness.get("/admin?app=notion", Some(&token)).await;
    assert!(body.contains(SEEDED_USER));
    assert!(!body.contains("second-user"));
    assert!(body.contains("<option value=\"notion\" selected>"));
    let (_, _, body) = harness
        .get("/admin?status=needs_reauth", Some(&token))
        .await;
    assert!(!body.contains(SEEDED_USER));
    assert!(body.contains("second-user"));
    let (_, _, body) = harness
        .get("/admin?app=notion&status=needs_reauth", Some(&token))
        .await;
    assert!(!body.contains(SEEDED_USER));
    assert!(!body.contains("second-user"));
    // Bad page numbers read as the first page.
    let (status, _, body) = harness.get("/admin?page=-1&app=", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(SEEDED_USER));
}

#[tokio::test]
async fn users_page_through_a_more_link() {
    let harness = Harness::new().await;
    let customer = harness.seed_customer("Big Customer").await;
    sqlx::query(
        "INSERT INTO connections (id, customer_id, external_user_id, app_id, status, scopes) \
         SELECT gen_random_uuid(), $1, 'bulk-' || n, 'notion', 'active', '{}' \
         FROM generate_series(1, 201) AS n",
    )
    .bind(customer)
    .execute(harness.pool())
    .await
    .unwrap();
    let token = harness.sign_in("connect@macro.com").await;

    let (_, _, first) = harness.get("/admin?app=notion", Some(&token)).await;
    assert_eq!(first.matches("<td>bulk-").count(), 200);
    assert!(first.contains("<a href=\"/admin?app=notion&amp;page=1#connections\">More</a>"));

    let (_, _, second) = harness.get("/admin?app=notion&page=1", Some(&token)).await;
    assert_eq!(second.matches("<td>bulk-").count(), 1);
    assert!(!second.contains(">More</a>"));
}

#[tokio::test]
async fn stored_rows_hold_no_raw_code_or_session_token() {
    let harness = Harness::new().await;
    let code = harness.request_code("connect@macro.com").await;
    let row = sqlx::query(
        "SELECT row_to_json(c)::text AS json, salt, code_hash FROM admin_login_codes c",
    )
    .fetch_one(harness.pool())
    .await
    .unwrap();
    let json: String = row.get("json");
    let salt: Vec<u8> = row.get("salt");
    let stored: Vec<u8> = row.get("code_hash");
    assert!(!json.contains(&code));
    assert!(!json.contains(&hex(code.as_bytes())));
    assert_eq!(stored, code_hash(&salt, &code));

    let (_, headers, _) = harness
        .post(
            "/admin/verify",
            &[("email", "connect@macro.com"), ("code", &code)],
        )
        .await;
    let token = cookie_value(&headers);
    let row = sqlx::query("SELECT row_to_json(s)::text AS json, token_hash FROM admin_sessions s")
        .fetch_one(harness.pool())
        .await
        .unwrap();
    let json: String = row.get("json");
    let stored: Vec<u8> = row.get("token_hash");
    assert!(!json.contains(&token));
    assert!(!json.contains(&hex(token.as_bytes())));
    assert_eq!(stored, sha256(token.as_bytes()));
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test]
async fn users_filter_by_username_as_a_case_insensitive_substring() {
    let harness = Harness::new().await;
    harness.seed().await;
    let token = harness.sign_in("connect@macro.com").await;
    let (_, _, body) = harness.get("/admin?user=+SECOND+", Some(&token)).await;
    assert!(body.contains("<td>second-user</td>"));
    assert!(!body.contains(SEEDED_USER));
    assert!(body.contains("value=\"SECOND\""));
    assert!(body.contains("<a href=\"/admin#connections\">Clear</a>"));

    // Taken literally, so a percent sign is no wildcard.
    let (_, _, body) = harness.get("/admin?user=%25", Some(&token)).await;
    assert!(!body.contains(SEEDED_USER));
    assert!(body.contains("No connections match."));

    let (_, _, body) = harness
        .get("/admin?user=seeded&app=notion", Some(&token))
        .await;
    assert!(body.contains(SEEDED_USER));
    let (_, _, body) = harness
        .get("/admin?user=second&app=notion", Some(&token))
        .await;
    assert!(!body.contains("<td>second-user</td>"));

    let (_, _, body) = harness.get("/admin", Some(&token)).await;
    assert!(!body.contains(">Clear</a>"));
}

#[tokio::test]
async fn paging_and_connector_links_keep_the_username_filter() {
    let harness = Harness::new().await;
    let customer = harness.seed_customer("Big Customer").await;
    sqlx::query(
        "INSERT INTO connections (id, customer_id, external_user_id, app_id, status, scopes) \
         SELECT gen_random_uuid(), $1, 'a&b-' || n, 'notion', 'active', '{}' \
         FROM generate_series(1, 201) AS n",
    )
    .bind(customer)
    .execute(harness.pool())
    .await
    .unwrap();
    let token = harness.sign_in("connect@macro.com").await;

    let (_, _, first) = harness
        .get("/admin?user=a%26b&status=active&page=0", Some(&token))
        .await;
    assert!(first.contains("value=\"a&amp;b\""));
    assert!(first.contains(
        "<a href=\"/admin?status=active&amp;user=a%26b&amp;page=1#connections\">More</a>"
    ));
    assert!(
        first.contains("href=\"/admin?app=notion&amp;status=active&amp;user=a%26b#connections\"")
    );

    let (_, _, second) = harness
        .get("/admin?status=active&user=a%26b&page=1", Some(&token))
        .await;
    assert_eq!(second.matches("<td>a&amp;b-").count(), 1);
}

#[tokio::test]
async fn connections_show_the_catalog_icon_or_a_letter() {
    let harness = Harness::new().await;
    let customer = harness.seed_customer("Icons").await;
    for (user, app) in [
        ("with-icon", "notion"),
        ("api-row", "notion:api"),
        ("no-icon", "dialpad"),
        ("unknown", "<i>app</i>"),
    ] {
        harness.seed_connection(customer, user, app, "active").await;
    }
    let token = harness.sign_in("connect@macro.com").await;
    let (_, _, body) = harness.get("/admin", Some(&token)).await;

    let apps = connect_registry::all_apps().unwrap();
    assert!(
        apps.iter()
            .any(|app| app.id.as_str() == "dialpad" && app.icon_svg.is_none())
    );
    let notion = apps.iter().find(|app| app.id.as_str() == "notion").unwrap();
    let icon = format!(
        "src=\"/v1/catalog/notion/icon.svg?v={}\"",
        crate::icon_version(notion.icon_svg.unwrap())
    );
    assert!(body.contains(&icon));
    assert!(body.contains(">Notion API</span>"));
    assert!(body.contains("aria-hidden=\"true\">D</span>Dialpad"));
    assert!(body.contains("aria-hidden=\"true\">&lt;</span>&lt;i&gt;app&lt;/i&gt;"));

    // The browser can only load it if the page's policy allows it.
    let (status, _, _) = harness.get(icon_path(&icon), None).await;
    assert_eq!(status, StatusCode::OK);
}

fn icon_path(attribute: &str) -> &str {
    attribute
        .strip_prefix("src=\"")
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap()
}

#[tokio::test]
async fn the_demo_sign_in_is_gone() {
    let harness = Harness::new().await;
    let (_, headers, body) = harness.get("/admin?next=demo", None).await;
    assert!(!body.contains("name=\"next\""));
    assert!(headers.get(header::SET_COOKIE).is_none());
    let token = harness.sign_in("connect@macro.com").await;
    let (status, _, _) = harness.get("/admin?next=demo", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness.get("/admin/session", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_demo_migration_revokes_only_the_demo_customers_key() {
    let harness = Harness::new().await;
    let insert = async |name: &str| {
        let customer = harness.seed_customer(name).await;
        sqlx::query(
            "INSERT INTO customer_api_keys (id, customer_id, key_hash, prefix) \
             VALUES ($1, $1, $2, 'ck_test')",
        )
        .bind(customer)
        .bind(&[0_u8; 32][..])
        .execute(harness.pool())
        .await
        .unwrap();
    };
    insert("Connect demo").await;
    insert("Macro").await;
    harness
        .seed_connection(
            sqlx::query_scalar("SELECT id FROM customers WHERE name = 'Connect demo'")
                .fetch_one(harness.pool())
                .await
                .unwrap(),
            "anon",
            "notion",
            "active",
        )
        .await;

    sqlx::raw_sql(include_str!(
        "../../migrations/20261105040000_revoke_demo_customer_key.sql"
    ))
    .execute(harness.pool())
    .await
    .unwrap();

    let revoked: Vec<String> = sqlx::query_scalar(
        "SELECT customers.name FROM customer_api_keys \
         JOIN customers ON customers.id = customer_api_keys.customer_id \
         WHERE revoked_at IS NOT NULL",
    )
    .fetch_all(harness.pool())
    .await
    .unwrap();
    assert_eq!(revoked, ["Connect demo"]);
    assert_eq!(
        harness
            .scalar_count("SELECT count(*) FROM connections")
            .await,
        1
    );
}

async fn seed_live_key(harness: &Harness, customer: Uuid, revoked: bool) {
    sqlx::query(
        "INSERT INTO customer_api_keys (id, customer_id, key_hash, prefix, revoked_at) \
         VALUES ($1, $2, $3, 'k', CASE WHEN $4 THEN now() END)",
    )
    .bind(Uuid::now_v7())
    .bind(customer)
    .bind([0_u8; 32].as_slice())
    .bind(revoked)
    .execute(harness.pool())
    .await
    .unwrap();
}

#[tokio::test]
async fn dashboard_counts_each_customer_for_the_month_without_reading_keys() {
    let harness = Harness::new().await;
    let acme = harness.seed_customer("Acme <b>").await;
    harness.seed_customer("Quiet").await;
    sqlx::query("UPDATE customers SET status = 'suspended' WHERE id = $1")
        .bind(acme)
        .execute(harness.pool())
        .await
        .unwrap();
    let key = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customer_api_keys (id, customer_id, key_hash, prefix) VALUES ($1, $2, $3, $4)",
    )
    .bind(key)
    .bind(acme)
    .bind([0x4b_u8; 32].as_slice())
    .bind("ck_PREFIX-MARKER")
    .execute(harness.pool())
    .await
    .unwrap();
    seed_live_key(&harness, acme, true).await;
    sqlx::query(
        "INSERT INTO usage_users (customer_id, period, external_user_id) VALUES \
             ($1, date_trunc('month', now() AT TIME ZONE 'utc')::date, 'a'), \
             ($1, date_trunc('month', now() AT TIME ZONE 'utc')::date, 'b'), \
             ($1, (date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 month')::date, 'c')",
    )
    .bind(acme)
    .execute(harness.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO usage_daily (customer_id, api_key_id, day, kind, count) VALUES \
             ($1, $2, (now() AT TIME ZONE 'utc')::date, 'mcp_request', 40), \
             ($1, $2, (now() AT TIME ZONE 'utc')::date, 'api_request', 2), \
             ($1, $2, (date_trunc('month', now() AT TIME ZONE 'utc') - interval '1 day')::date, \
                 'mcp_request', 1000)",
    )
    .bind(acme)
    .bind(key)
    .execute(harness.pool())
    .await
    .unwrap();

    let token = harness.sign_in("connect@macro.com").await;
    let (status, _, body) = harness.get("/admin", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(&format!("Customers, {}</h2>", Utc::now().format("%Y-%m"))));
    assert!(body.contains(
        "<tr><td>Acme &lt;b&gt;</td><td><span class=\"status warn\">Suspended</span></td>\
         <td>1</td><td>2</td><td>42</td></tr>"
    ));
    assert!(body.contains(
        "<tr><td>Quiet</td><td><span class=\"status\">Active</span></td>\
         <td>0</td><td>0</td><td>0</td></tr>"
    ));
    assert!(!body.contains("PREFIX-MARKER"));
    assert!(!body.contains(&STANDARD.encode([0x4b_u8; 32])));
    assert!(!body.contains(&"4b".repeat(32)));
}
