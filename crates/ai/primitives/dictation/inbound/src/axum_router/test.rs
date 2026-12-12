use super::*;
use axum::{
    body::{Body, to_bytes},
    http::{Request, header},
};
use bytes::Bytes;
use dictation_core::{DictationError, Transcript};
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use rate_limit_core::models::RateLimitOk;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use tower::ServiceExt;
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
};

const USER_ID: &str = "macro|dictation-test@example.com";
const OTHER_USER_ID: &str = "macro|other-dictation-test@example.com";
const INTERNAL_KEY: &str = "valid-internal-key";

/// `(user id, audio bytes, language hint)` as seen by the service.
type ServiceCall = (String, usize, Option<String>);

/// `(hashed key, max count, window seconds)` as seen by the rate limiter.
type LimitCheck = (String, u64, u64);

#[derive(Clone, Default)]
struct FakeService {
    calls: Arc<Mutex<Vec<ServiceCall>>>,
    response: Arc<Mutex<Option<Result<Transcript, DictationError>>>>,
}

impl FakeService {
    fn respond(&self, response: Result<Transcript, DictationError>) {
        *self.response.lock().unwrap() = Some(response);
    }

    fn calls(&self) -> Vec<ServiceCall> {
        self.calls.lock().unwrap().clone()
    }
}

impl DictationService for FakeService {
    async fn transcribe(
        &self,
        user: MacroUserIdStr<'static>,
        audio: Bytes,
        language: Option<LanguageHint>,
    ) -> Result<Transcript, DictationError> {
        self.calls.lock().unwrap().push((
            user.to_string(),
            audio.len(),
            language.map(|hint| hint.to_string()),
        ));
        self.response.lock().unwrap().take().unwrap_or_else(|| {
            Ok(Transcript {
                text: "hello".into(),
                duration_seconds: 1.0,
            })
        })
    }
}

#[derive(Clone, Default)]
struct FakeRateLimiter {
    exceeded: bool,
    checks: Arc<Mutex<Vec<LimitCheck>>>,
    rollbacks: Arc<AtomicUsize>,
}

impl FakeRateLimiter {
    fn checks(&self) -> Vec<LimitCheck> {
        self.checks.lock().unwrap().clone()
    }
}

impl RateLimitService for FakeRateLimiter {
    async fn check_rate_limit(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Result<RateLimitResult, Report> {
        self.checks.lock().unwrap().push((
            key.to_hex_string(),
            config.max_count,
            config.window.as_secs(),
        ));
        if self.exceeded {
            return Ok(Err(rate_limit_core::RateLimitExceeded {
                current_count: config.max_count,
                max_count: config.max_count,
                retry_after: config.window,
            }));
        }
        Ok(Ok(RateLimitOk::new_testing_value(1, key, config)))
    }

    async fn rollback_ticket(&self, _ticket: RateLimitOk) -> Result<(), Report> {
        self.rollbacks.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

#[derive(Clone, Default)]
struct FakeAuthorizationService;

impl MacroAuthorizationService for FakeAuthorizationService {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        let user_id = match jwt {
            "valid" => USER_ID,
            "valid-other" => OTHER_USER_ID,
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(UserContext {
            user_id: user_id.to_owned(),
            ..UserContext::default()
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        self.authorize(jwt)
            .await
            .map(macro_authorization_core::models::ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        provided_key: &str,
        claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if provided_key != INTERNAL_KEY {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(claims.user_id.map(|user_id| UserContext {
            user_id,
            ..UserContext::default()
        }))
    }
}

struct Harness {
    service: FakeService,
    limiter: FakeRateLimiter,
}

impl Harness {
    fn new() -> Self {
        Self {
            service: FakeService::default(),
            limiter: FakeRateLimiter::default(),
        }
    }

    fn rate_limited() -> Self {
        Self {
            limiter: FakeRateLimiter {
                exceeded: true,
                ..FakeRateLimiter::default()
            },
            ..Self::new()
        }
    }

    fn router(&self) -> Router {
        dictation_router::<_, _, _, ()>(DictationRouterState::new(
            self.service.clone(),
            self.limiter.clone(),
            MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
        ))
    }

    async fn post(
        &self,
        uri: &str,
        headers: &[(header::HeaderName, &str)],
        body: impl Into<Body>,
    ) -> Response {
        let mut request = Request::builder().method("POST").uri(uri);
        for (name, value) in headers {
            request = request.header(name, *value);
        }
        self.router()
            .oneshot(request.body(body.into()).unwrap())
            .await
            .unwrap()
    }
}

async fn message(response: Response) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["message"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn transcribes_for_an_authenticated_user_and_forwards_language() {
    let harness = Harness::new();
    let response = harness
        .post(
            "/transcribe?language=en",
            &[(header::AUTHORIZATION, "Bearer valid")],
            "OggS-bytes",
        )
        .await;

    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body: TranscribeResponse = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body.text, "hello");
    assert_eq!(
        harness.service.calls(),
        [(USER_ID.to_owned(), 10, Some("en".to_owned()))]
    );
    assert_eq!(harness.limiter.checks().len(), 1);
    assert_eq!(harness.limiter.rollbacks.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn rejects_missing_and_invalid_credentials_before_any_work() {
    let harness = Harness::new();
    for headers in [&[][..], &[(header::AUTHORIZATION, "Bearer wrong")][..]] {
        let response = harness.post("/transcribe", headers, "audio").await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    assert!(harness.service.calls().is_empty());
    assert!(harness.limiter.checks().is_empty());
}

#[tokio::test]
async fn rejects_internal_callers_because_dictation_is_user_only() {
    let harness = Harness::new();
    let response = harness
        .post(
            "/transcribe",
            &[
                (
                    header::HeaderName::from_static("x-internal-auth-key"),
                    INTERNAL_KEY,
                ),
                (
                    header::HeaderName::from_static("x-internal-macro-user-id"),
                    USER_ID,
                ),
            ],
            "audio",
        )
        .await;

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(harness.service.calls().is_empty());
}

/// The limiter itself is faked: counting, windows, and rollback are the
/// `rate_limit` crate's own tests. What this adapter owns is the key it asks
/// about, the configured allowance, and rejecting before any billable work.
#[tokio::test]
async fn buckets_the_hourly_allowance_per_user() {
    let harness = Harness::new();
    for credential in ["Bearer valid", "Bearer valid-other", "Bearer valid"] {
        harness
            .post(
                "/transcribe",
                &[(header::AUTHORIZATION, credential)],
                "audio",
            )
            .await;
    }

    let checks = harness.limiter.checks();
    let [(user, max_count, window), (other, ..), (user_again, ..)] = checks.as_slice() else {
        panic!("expected one rate limit check per request, got {checks:?}");
    };
    assert_eq!(*max_count, PER_USER_TRANSCRIPTIONS_PER_HOUR);
    assert_eq!(*window, 3600);
    assert_eq!(user, user_again, "one user must share a single bucket");
    assert_ne!(user, other, "each user must get their own bucket");
}

#[tokio::test]
async fn rejects_an_over_quota_request_before_transcribing() {
    let harness = Harness::rate_limited();
    let response = harness
        .post(
            "/transcribe",
            &[(header::AUTHORIZATION, "Bearer valid")],
            "audio",
        )
        .await;

    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(harness.service.calls().is_empty());
}

#[tokio::test]
async fn failed_provider_attempts_still_consume_the_rate_limit() {
    let harness = Harness::new();
    harness.service.respond(Err(DictationError::Provider));
    let response = harness
        .post(
            "/transcribe",
            &[(header::AUTHORIZATION, "Bearer valid")],
            "audio",
        )
        .await;

    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(harness.limiter.checks().len(), 1);
    assert_eq!(harness.limiter.rollbacks.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn maps_domain_errors_to_status_codes_without_leaking_content() {
    let cases = [
        (DictationError::InvalidSize, StatusCode::BAD_REQUEST),
        (DictationError::InvalidAudio, StatusCode::BAD_REQUEST),
        (DictationError::TooLong, StatusCode::BAD_REQUEST),
        (
            DictationError::UnsupportedAudio,
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        (DictationError::Busy, StatusCode::SERVICE_UNAVAILABLE),
        (DictationError::Provider, StatusCode::BAD_GATEWAY),
    ];
    for (error, status) in cases {
        let harness = Harness::new();
        let expected = error.to_string();
        harness.service.respond(Err(error));
        let response = harness
            .post(
                "/transcribe",
                &[(header::AUTHORIZATION, "Bearer valid")],
                "audio",
            )
            .await;
        assert_eq!(response.status(), status);
        assert_eq!(
            response
                .headers()
                .get(header::RETRY_AFTER)
                .map(|value| value.to_str().unwrap()),
            (status == StatusCode::SERVICE_UNAVAILABLE).then_some("1")
        );
        assert_eq!(message(response).await, expected);
    }
}

#[tokio::test]
async fn rejects_a_malformed_language_hint_in_the_adapter() {
    let harness = Harness::new();
    let response = harness
        .post(
            "/transcribe?language=en-US",
            &[(header::AUTHORIZATION, "Bearer valid")],
            "audio",
        )
        .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(harness.service.calls().is_empty());
}

#[tokio::test]
async fn rejects_bodies_over_the_recording_cap() {
    let harness = Harness::new();
    let response = harness
        .post(
            "/transcribe",
            &[(header::AUTHORIZATION, "Bearer valid")],
            vec![0u8; MAX_AUDIO_BYTES + 1],
        )
        .await;

    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert!(harness.service.calls().is_empty());
}

/// Captures formatted tracing output for the span-field assertions below.
#[derive(Clone, Default)]
struct CapturedLogs(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for CapturedLogs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLogs {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

struct EchoProvider;

impl dictation_core::TranscriptionProvider for EchoProvider {
    fn model_id(&self) -> &'static str {
        "whisper-1"
    }

    async fn transcribe(
        &self,
        _recording: dictation_core::Recording,
    ) -> Result<Transcript, DictationError> {
        Ok(Transcript {
            text: "hello".into(),
            duration_seconds: 1.0,
        })
    }
}

struct OneSecond;

impl dictation_core::RecordingInspector for OneSecond {
    async fn duration(
        &self,
        _recording: dictation_core::Recording,
    ) -> Result<std::time::Duration, DictationError> {
        Ok(std::time::Duration::from_secs(1))
    }
}

/// A `MacroUserId` is the caller's email address: neither the request span nor
/// the service's `dictation.transcribe` span may record it.
#[tokio::test]
async fn dictation_spans_carry_no_user_email() {
    use tracing::instrument::WithSubscriber as _;

    let logs = CapturedLogs::default();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(logs.clone())
        .finish();
    let router = dictation_router::<_, _, _, ()>(DictationRouterState::new(
        dictation_core::DictationServiceImpl::new(
            EchoProvider,
            OneSecond,
            Arc::new(ai_usage_core::NoOpUsageRecorder),
        ),
        FakeRateLimiter::default(),
        MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
    ));
    let request = Request::builder()
        .method("POST")
        .uri("/transcribe")
        .header(header::AUTHORIZATION, "Bearer valid")
        .body(Body::from(Bytes::from_static(
            b"OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00",
        )))
        .unwrap();
    let response = router
        .oneshot(request)
        .with_subscriber(subscriber)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let output = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(
        output.contains("dictation.request") && output.contains("dictation.transcribe"),
        "both spans must close under the subscriber: {output}"
    );
    assert!(!output.contains('@'), "a span records an email: {output}");
}
