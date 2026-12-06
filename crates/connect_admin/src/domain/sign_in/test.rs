use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use connect_core::domain::MailError;

use super::*;
use crate::domain::{
    models::{AppCounts, CustomerCounts, CustomerMonth, Totals, UserRow},
    totp::now_secs,
};

/// The test deployment's authenticator secret (RFC 6238's own).
const TOTP_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
/// What a failing mailer says: the address and a code, so that a log naming
/// the error would name them. (A failing store says `store_down`: its errors
/// are sqlx's own text, which carries no bound values.)
const LEAKY_ERROR: &str = "refused connect@macro.com with code ABCD2345";

struct StoredCode {
    salt: Vec<u8>,
    hash: Vec<u8>,
    attempts: i32,
    consumed: bool,
}

/// `AdminStore` in memory: throttle hits without a window, one code per
/// address, sessions by token hash. The dashboard reads aren't sign-in's.
#[derive(Default)]
struct FakeAdminStore {
    hits: Mutex<HashMap<String, i64>>,
    codes: Mutex<HashMap<String, StoredCode>>,
    sessions: Mutex<HashMap<Vec<u8>, String>>,
    failing: bool,
}

impl FakeAdminStore {
    fn failing() -> Self {
        Self {
            failing: true,
            ..Self::default()
        }
    }

    fn check(&self) -> Result<(), Error> {
        if self.failing {
            return Err(Error::Conflict("store_down"));
        }
        Ok(())
    }

    fn attempts(&self, email: &str) -> i32 {
        self.codes.lock().unwrap()[email].attempts
    }
}

#[async_trait]
impl AdminStore for FakeAdminStore {
    async fn hit_throttle(&self, bucket: &str, _window_secs: f64) -> Result<i64, Error> {
        self.check()?;
        let mut hits = self.hits.lock().unwrap();
        let count = hits.entry(bucket.to_owned()).or_default();
        *count += 1;
        Ok(*count)
    }

    async fn replace_code(
        &self,
        email: &str,
        salt: &[u8],
        code_hash: &[u8],
        _lifetime_secs: f64,
    ) -> Result<(), Error> {
        self.check()?;
        self.codes.lock().unwrap().insert(
            email.to_owned(),
            StoredCode {
                salt: salt.to_vec(),
                hash: code_hash.to_vec(),
                attempts: 0,
                consumed: false,
            },
        );
        Ok(())
    }

    async fn consume_code(
        &self,
        email: &str,
        max_attempts: i32,
        matches: &(dyn for<'a, 'b> Fn(&'a [u8], &'b [u8]) -> bool + Send + Sync),
        session: NewSession<'_>,
    ) -> Result<bool, Error> {
        self.check()?;
        let mut codes = self.codes.lock().unwrap();
        let Some(code) = codes
            .get_mut(email)
            .filter(|code| !code.consumed && code.attempts < max_attempts)
        else {
            return Ok(false);
        };
        let accepted = matches(&code.salt, &code.hash);
        code.attempts += 1;
        code.consumed = accepted;
        if accepted {
            self.sessions
                .lock()
                .unwrap()
                .insert(session.token_hash.to_vec(), email.to_owned());
        }
        Ok(accepted)
    }

    async fn session_email(&self, token_hash: &[u8]) -> Result<Option<String>, Error> {
        self.check()?;
        Ok(self.sessions.lock().unwrap().get(token_hash).cloned())
    }

    async fn delete_session(&self, token_hash: &[u8]) -> Result<(), Error> {
        self.check()?;
        self.sessions.lock().unwrap().remove(token_hash);
        Ok(())
    }

    async fn totals(&self) -> Result<Totals, Error> {
        unimplemented!("not sign-in's")
    }

    async fn app_counts(&self) -> Result<Vec<AppCounts>, Error> {
        unimplemented!("not sign-in's")
    }

    async fn customer_counts(&self) -> Result<Vec<CustomerCounts>, Error> {
        unimplemented!("not sign-in's")
    }

    async fn customer_month(&self) -> Result<Vec<CustomerMonth>, Error> {
        unimplemented!("not sign-in's")
    }

    async fn users(
        &self,
        _app_id: Option<&str>,
        _status: Option<&str>,
        _user: Option<&str>,
        _limit: i64,
        _offset: i64,
    ) -> Result<Vec<UserRow>, Error> {
        unimplemented!("not sign-in's")
    }
}

/// Keeps every code it's asked to deliver, and fails with `LEAKY_ERROR` when
/// told to.
#[derive(Default)]
struct FakeMailer {
    delivered: Mutex<Vec<(String, String)>>,
    failing: bool,
}

#[async_trait]
impl Mailer for FakeMailer {
    async fn deliver_code(&self, to: &str, code: &str) -> Result<(), MailError> {
        self.delivered
            .lock()
            .unwrap()
            .push((to.to_owned(), code.to_owned()));
        if self.failing {
            return Err(MailError(LEAKY_ERROR.to_owned()));
        }
        Ok(())
    }
}

impl FakeMailer {
    fn count(&self) -> usize {
        self.delivered.lock().unwrap().len()
    }

    fn last_code(&self) -> String {
        self.delivered.lock().unwrap().last().unwrap().1.clone()
    }
}

struct Fixture {
    store: Arc<FakeAdminStore>,
    mailer: Arc<FakeMailer>,
    sign_in: SignIn,
}

fn totp() -> Arc<Totp> {
    Arc::new(Totp::from_base32(TOTP_SECRET).unwrap())
}

fn totp_now() -> String {
    totp().code_at(now_secs())
}

/// A well-formed authenticator code that is none of the ones accepted now.
fn wrong_totp() -> String {
    let totp = totp();
    let now = now_secs();
    (0..1000_u32)
        .map(|n| format!("{n:06}"))
        .find(|code| !totp.verify(code, now))
        .unwrap()
}

/// A code of the right shape that isn't `code`.
fn wrong_code(code: &str) -> &'static str {
    if code == "00000000" {
        "11111111"
    } else {
        "00000000"
    }
}

fn fixture_with(store: FakeAdminStore, mailer: FakeMailer) -> Fixture {
    let store = Arc::new(store);
    let mailer = Arc::new(mailer);
    let sign_in = SignIn::new(store.clone(), mailer.clone(), totp());
    Fixture {
        store,
        mailer,
        sign_in,
    }
}

fn fixture() -> Fixture {
    fixture_with(FakeAdminStore::default(), FakeMailer::default())
}

impl Fixture {
    async fn code(&self) -> String {
        self.sign_in.request_code(OPERATOR_EMAIL).await;
        self.mailer.last_code()
    }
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
fn a_session_token_never_prints() {
    let token = SessionToken::new();
    assert_eq!(format!("{token:?}"), "SessionToken(..)");
    assert!(token.as_str().len() >= 43);
}

#[tokio::test]
async fn only_the_operator_address_is_sent_a_code() {
    let fixture = fixture();
    fixture.sign_in.request_code("a@macro.com").await;
    fixture.sign_in.request_code("connect+tag@macro.com").await;
    assert_eq!(fixture.mailer.count(), 0);
    fixture.sign_in.request_code(" CONNECT@macro.com ").await;
    let delivered = fixture.mailer.delivered.lock().unwrap().clone();
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].0, OPERATOR_EMAIL);
}

#[tokio::test]
async fn a_code_and_the_authenticator_sign_in_once() {
    let fixture = fixture();
    let code = fixture.code().await;
    let token = fixture
        .sign_in
        .verify(" connect@MACRO.com ", &code.to_lowercase(), &totp_now())
        .await
        .unwrap()
        .expect("signed in");
    assert_eq!(
        fixture
            .sign_in
            .operator_session(token.as_str())
            .await
            .unwrap()
            .as_deref(),
        Some(OPERATOR_EMAIL)
    );
    assert!(
        fixture
            .sign_in
            .verify(OPERATOR_EMAIL, &code, &totp_now())
            .await
            .unwrap()
            .is_none()
    );

    fixture.sign_in.sign_out(token.as_str()).await.unwrap();
    assert_eq!(
        fixture
            .sign_in
            .operator_session(token.as_str())
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn either_factor_alone_fails_and_spends_an_attempt() {
    let fixture = fixture();
    let code = fixture.code().await;
    let alone = [
        (code.clone(), wrong_totp()),
        (code.clone(), String::new()),
        (wrong_code(&code).to_owned(), totp_now()),
    ];
    for (attempt, (code, totp)) in alone.iter().enumerate() {
        assert!(
            fixture
                .sign_in
                .verify(OPERATOR_EMAIL, code, totp)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            fixture.store.attempts(OPERATOR_EMAIL),
            i32::try_from(attempt).unwrap() + 1
        );
    }
    assert!(
        fixture
            .sign_in
            .verify(OPERATOR_EMAIL, &code, &totp_now())
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn the_fifth_wrong_guess_locks_the_code() {
    let fixture = fixture();
    let code = fixture.code().await;
    for _ in 0..MAX_CODE_ATTEMPTS {
        assert!(
            fixture
                .sign_in
                .verify(OPERATOR_EMAIL, wrong_code(&code), &totp_now())
                .await
                .unwrap()
                .is_none()
        );
    }
    assert!(
        fixture
            .sign_in
            .verify(OPERATOR_EMAIL, &code, &totp_now())
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn the_address_throttle_withholds_the_fourth_code_silently() {
    let fixture = fixture();
    for _ in 0..=EMAIL_LIMIT {
        fixture.sign_in.request_code(OPERATOR_EMAIL).await;
    }
    assert_eq!(
        fixture.mailer.count(),
        usize::try_from(EMAIL_LIMIT).unwrap()
    );
}

#[tokio::test]
async fn the_ip_throttle_limits_after_its_limit() {
    let fixture = fixture();
    for _ in 0..IP_LIMIT {
        assert_eq!(
            fixture.sign_in.throttle("ip:203.0.113.9").await.unwrap(),
            Throttle::Allowed
        );
    }
    assert_eq!(
        fixture.sign_in.throttle("ip:203.0.113.9").await.unwrap(),
        Throttle::Limited
    );
    assert_eq!(
        fixture.sign_in.throttle("ip:203.0.113.10").await.unwrap(),
        Throttle::Allowed
    );
}

#[tokio::test]
async fn a_session_for_another_address_is_refused() {
    let fixture = fixture();
    let token = "older-session";
    fixture.store.sessions.lock().unwrap().insert(
        sha256(token.as_bytes()),
        "someone.else@macro.com".to_owned(),
    );
    assert_eq!(fixture.sign_in.operator_session(token).await.unwrap(), None);
    assert_eq!(
        fixture.sign_in.operator_session("unknown").await.unwrap(),
        None
    );
}

/// Everything logged at any level while `run` runs on this thread.
fn captured_log(run: impl FnOnce()) -> String {
    #[derive(Clone, Default)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let buffer = Buffer::default();
    let writer = buffer.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, run);
    String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap()
}

#[test]
fn nothing_logged_names_an_address_a_code_or_a_token() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let typed = "Typed.Person@example.com";
    let mut secrets: Vec<String> = vec![
        OPERATOR_EMAIL.to_owned(),
        "connect@".to_owned(),
        typed.to_owned(),
        "Typed.Person".to_owned(),
        "ABCD2345".to_owned(),
    ];
    let log = captured_log(|| {
        runtime.block_on(async {
            let fixture = fixture();
            fixture.sign_in.request_code(typed).await;
            // The last request is withheld, so the last code delivered holds.
            for _ in 0..=EMAIL_LIMIT {
                fixture.sign_in.request_code(OPERATOR_EMAIL).await;
            }
            let code = fixture.mailer.last_code();
            let wrong = wrong_code(&code);
            assert!(
                fixture
                    .sign_in
                    .verify(OPERATOR_EMAIL, wrong, &totp_now())
                    .await
                    .unwrap()
                    .is_none()
            );
            let token = fixture
                .sign_in
                .verify(OPERATOR_EMAIL, &code, &totp_now())
                .await
                .unwrap()
                .unwrap();
            secrets.extend([code, wrong.to_owned(), token.as_str().to_owned()]);

            let broken = fixture_with(FakeAdminStore::failing(), FakeMailer::default());
            broken.sign_in.request_code(OPERATOR_EMAIL).await;
            assert!(
                broken
                    .sign_in
                    .verify(OPERATOR_EMAIL, "ABCD2345", "000000")
                    .await
                    .is_err()
            );

            let unmailed = fixture_with(
                FakeAdminStore::default(),
                FakeMailer {
                    failing: true,
                    ..FakeMailer::default()
                },
            );
            unmailed.sign_in.request_code(OPERATOR_EMAIL).await;
            secrets.push(unmailed.mailer.last_code());
        });
    });
    for outcome in [
        "outcome=\"not_allowed\"",
        "outcome=\"delivered\"",
        "outcome=\"withheld\"",
        "outcome=\"throttle_failed\"",
        "outcome=\"delivery_failed\"",
        "outcome=\"signed_in\"",
        "outcome=\"refused\"",
        "outcome=\"failed\"",
    ] {
        assert!(log.contains(outcome), "{outcome} missing from:\n{log}");
    }
    for secret in &secrets {
        assert!(!log.contains(secret.as_str()), "{secret} in:\n{log}");
    }
}
