use std::sync::Mutex;

use ai_usage::financial::{FinalizeInvocation, ProviderOutcome, UsageEvidence, WriteDisposition};
use ai_usage::{
    FinancialFuture, TrackedInvocation, UsageAmount, UsageEvent, UsageRecorder, UsageTracking,
};
use axum::body::Bytes;
use futures::StreamExt;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;
use crate::domain::models::BrainCaller;
use crate::domain::ports::{CallerRefusal, CapRefusal, ClaimedNotice, NoSpendingCap, SpendingCap};
use crate::outbound::openai::OpenaiWire;

const AGENT: &str = "macro|sam-rivera-abc123@agents.macro.invalid";
const TEAM: uuid::Uuid = uuid::Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);
const KEY: &str = "mak_agent";
const MACRO_KEY: &str = "sk-macro";
const INVOCATION: &str = "0193a1b2-0000-7000-8000-0000000000bb";

const UPSTREAM_SSE: &str = "event: response.created\n\
data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_1\",\"status\":\"in_progress\"}}\n\
\n\
event: response.output_text.delta\n\
data: {\"type\":\"response.output_text.delta\",\"delta\":\"hi\"}\n\
\n\
event: response.completed\n\
data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_1\",\"status\":\"completed\",\"service_tier\":\"default\",\"usage\":{\"input_tokens\":1200,\"input_tokens_details\":{\"cached_tokens\":1000},\"output_tokens\":90,\"output_tokens_details\":{\"reasoning_tokens\":40},\"total_tokens\":1290}}}\n\
\n";

const UPSTREAM_JSON: &str = r#"{"id":"resp_2","status":"completed","service_tier":"default","usage":{"input_tokens":30,"output_tokens":5,"total_tokens":35}}"#;

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned()
}

/// Knows one key; refuses the rest as `refusal` says.
struct Callers {
    refusal: Option<CallerRefusal>,
}

impl BrainCallers for Callers {
    async fn authorize(&self, key: &str) -> Result<BrainCaller, CallerRefusal> {
        if let Some(refusal) = self.refusal {
            return Err(refusal);
        }
        if key != KEY {
            return Err(CallerRefusal::Unauthenticated);
        }
        Ok(BrainCaller {
            agent: agent(),
            team_id: TEAM,
            telemetry_id: "agent-telemetry".to_owned(),
        })
    }
}

/// Where each claim's settling is reported: delivered, and the claims.
type Settled = tokio::sync::mpsc::UnboundedSender<(bool, Vec<u32>)>;

/// Hands out its pending notices once and says how each claim settled.
#[derive(Default)]
struct Notices {
    pending: Mutex<Vec<u32>>,
    claimed: Mutex<u32>,
    settled: Mutex<Option<Settled>>,
}

impl ScreenNotices for Notices {
    type Claim = u32;

    async fn claim(
        &self,
        _agent: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ClaimedNotice<u32>>, rootcause::Report> {
        *self.claimed.lock().unwrap() += 1;
        Ok(std::mem::take(&mut *self.pending.lock().unwrap())
            .into_iter()
            .map(|id| ClaimedNotice {
                claim: id,
                frame: format!("<macro-runtime-notice>{{\"id\":{id}}}</macro-runtime-notice>"),
            })
            .collect())
    }

    async fn delivered(&self, claims: Vec<u32>) {
        self.send(true, claims);
    }

    async fn returned(&self, claims: Vec<u32>) {
        self.pending.lock().unwrap().extend(claims.iter().copied());
        self.send(false, claims);
    }
}

impl Notices {
    fn send(&self, delivered: bool, claims: Vec<u32>) {
        if let Some(settled) = self.settled.lock().unwrap().as_ref() {
            settled.send((delivered, claims)).unwrap();
        }
    }
}

struct Recorder {
    events: tokio::sync::mpsc::UnboundedSender<UsageEvent>,
    tracking: Arc<Tracking>,
}

impl UsageRecorder for Recorder {
    fn tracking(&self) -> Option<Arc<dyn UsageTracking>> {
        Some(self.tracking.clone())
    }

    fn record(&self, event: UsageEvent) {
        self.events.send(event).unwrap();
    }
}

struct Tracking {
    begins: Mutex<Vec<TrackedInvocation>>,
    finals: tokio::sync::mpsc::UnboundedSender<FinalizeInvocation>,
}

impl UsageTracking for Tracking {
    fn begin(&self, request: TrackedInvocation) -> FinancialFuture<'_, WriteDisposition> {
        self.begins.lock().unwrap().push(request);
        Box::pin(async { Ok(WriteDisposition::Inserted) })
    }

    fn finalize(&self, evidence: FinalizeInvocation) -> FinancialFuture<'_, WriteDisposition> {
        self.finals.send(evidence).unwrap();
        Box::pin(async { Ok(WriteDisposition::Inserted) })
    }
}

/// What the fake OpenAI saw of one request.
#[derive(Debug, Clone)]
struct Seen {
    path: String,
    authorization: Option<String>,
    headers: Vec<String>,
    body: Value,
}

/// How the fake OpenAI answers.
#[derive(Clone)]
enum Answer {
    /// [`UPSTREAM_SSE`] for a stream, [`UPSTREAM_JSON`] otherwise.
    Normal,
    /// A 500 JSON error.
    Failing,
    /// The SSE stream's head, then nothing until `release` fires, then the rest.
    Held(Arc<tokio::sync::Notify>),
    /// The SSE stream's head, then a broken connection once `release` fires.
    BrokenStream(Arc<tokio::sync::Notify>),
    /// Half a JSON body, then a broken connection.
    BrokenBody,
    /// A whole JSON answer served at a tier Macro has no price for.
    Flex,
    /// Half a JSON body; `headed` fires when the rest is asked for, which
    /// comes once `release` fires.
    HeldBody {
        headed: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
    },
}

async fn fake_openai(answer: Answer) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let seen = Arc::new(Mutex::new(Vec::<Seen>::new()));
    let recorded = seen.clone();
    let app = Router::new().fallback(move |request: Request| {
        let recorded = recorded.clone();
        let answer = answer.clone();
        async move {
            let (parts, body) = request.into_parts();
            let body: Value =
                serde_json::from_slice(&to_bytes(body, usize::MAX).await.unwrap()).unwrap();
            let streaming = body["stream"] == true;
            recorded.lock().unwrap().push(Seen {
                path: parts.uri.path().to_owned(),
                authorization: parts
                    .headers
                    .get("authorization")
                    .map(|value| value.to_str().unwrap().to_owned()),
                headers: parts.headers.keys().map(|name| name.to_string()).collect(),
                body,
            });
            let (status, content_type, body) = match answer {
                Answer::Failing => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "application/json",
                    Body::from(r#"{"error":{"type":"server_error","message":"boom"}}"#),
                ),
                Answer::Normal if streaming => {
                    let pieces: Vec<Result<Bytes, std::io::Error>> = UPSTREAM_SSE
                        .as_bytes()
                        .chunks(23)
                        .map(|piece| Ok(Bytes::copy_from_slice(piece)))
                        .collect();
                    (
                        StatusCode::OK,
                        "text/event-stream",
                        Body::from_stream(futures::stream::iter(pieces)),
                    )
                }
                Answer::Normal => (
                    StatusCode::OK,
                    "application/json",
                    Body::from(UPSTREAM_JSON),
                ),
                Answer::BrokenStream(release) => {
                    let split = UPSTREAM_SSE.find("event: response.completed").unwrap();
                    let head = Bytes::from_static(&UPSTREAM_SSE.as_bytes()[..split]);
                    let broken = futures::stream::once(async move {
                        release.notified().await;
                        Err::<Bytes, _>(std::io::Error::other("connection reset"))
                    });
                    (
                        StatusCode::OK,
                        "text/event-stream",
                        Body::from_stream(
                            futures::stream::once(std::future::ready(Ok(head))).chain(broken),
                        ),
                    )
                }
                Answer::BrokenBody => {
                    let head = Bytes::from_static(&UPSTREAM_JSON.as_bytes()[..20]);
                    let broken = futures::stream::iter([
                        Ok(head),
                        Err(std::io::Error::other("connection reset")),
                    ]);
                    (
                        StatusCode::OK,
                        "application/json",
                        Body::from_stream(broken),
                    )
                }
                Answer::HeldBody { headed, release } => {
                    let head = Bytes::from_static(&UPSTREAM_JSON.as_bytes()[..20]);
                    let rest = Bytes::from_static(&UPSTREAM_JSON.as_bytes()[20..]);
                    let tail = futures::stream::once(async move {
                        headed.notify_one();
                        release.notified().await;
                        Ok::<_, std::io::Error>(rest)
                    });
                    (
                        StatusCode::OK,
                        "application/json",
                        Body::from_stream(
                            futures::stream::once(std::future::ready(Ok(head))).chain(tail),
                        ),
                    )
                }
                Answer::Flex => (
                    StatusCode::OK,
                    "application/json",
                    Body::from(UPSTREAM_JSON.replace("\"default\"", "\"flex\"")),
                ),
                Answer::Held(release) => {
                    let split = UPSTREAM_SSE.find("event: response.completed").unwrap();
                    let head = Bytes::from_static(&UPSTREAM_SSE.as_bytes()[..split]);
                    let rest = Bytes::from_static(&UPSTREAM_SSE.as_bytes()[split..]);
                    let tail = futures::stream::once(async move {
                        release.notified().await;
                        Ok::<_, std::io::Error>(rest)
                    });
                    (
                        StatusCode::OK,
                        "text/event-stream",
                        Body::from_stream(
                            futures::stream::once(std::future::ready(Ok(head))).chain(tail),
                        ),
                    )
                }
            };
            let mut response = Response::new(body);
            *response.status_mut() = status;
            response
                .headers_mut()
                .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
            response
                .headers_mut()
                .insert("x-request-id", HeaderValue::from_static("req_upstream"));
            response.headers_mut().insert(
                "openai-organization",
                HeaderValue::from_static("org-secret"),
            );
            response
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), seen)
}

struct Rig {
    router: Router,
    seen: Arc<Mutex<Vec<Seen>>>,
    usage: tokio::sync::mpsc::UnboundedReceiver<UsageEvent>,
    finals: tokio::sync::mpsc::UnboundedReceiver<FinalizeInvocation>,
    tracking: Arc<Tracking>,
    notices: Arc<Notices>,
    settled: tokio::sync::mpsc::UnboundedReceiver<(bool, Vec<u32>)>,
}

async fn rig(answer: Answer, refusal: Option<CallerRefusal>, pending: Vec<u32>) -> Rig {
    capped_rig(answer, refusal, pending, Arc::new(NoSpendingCap)).await
}

async fn capped_rig(
    answer: Answer,
    refusal: Option<CallerRefusal>,
    pending: Vec<u32>,
    cap: Arc<dyn SpendingCap>,
) -> Rig {
    let (url, seen) = fake_openai(answer).await;
    let (events, usage) = tokio::sync::mpsc::unbounded_channel();
    let (finals_sender, finals) = tokio::sync::mpsc::unbounded_channel();
    let tracking = Arc::new(Tracking {
        begins: Mutex::default(),
        finals: finals_sender,
    });
    let (settled_sender, settled) = tokio::sync::mpsc::unbounded_channel();
    let notices = Arc::new(Notices {
        pending: Mutex::new(pending),
        claimed: Mutex::new(0),
        settled: Mutex::new(Some(settled_sender)),
    });
    let gateway = BrainGateway::new(
        OpenaiWire::new(&url, MACRO_KEY).unwrap(),
        Callers { refusal },
        notices.clone(),
        Arc::new(Recorder {
            events,
            tracking: tracking.clone(),
        }),
        tokio_util::task::TaskTracker::new(),
    )
    .with_cap(cap);
    Rig {
        router: openai_router(gateway),
        seen,
        usage,
        finals,
        tracking,
        notices,
        settled,
    }
}

fn post() -> axum::http::request::Builder {
    axum::http::Request::post("/brain/openai/v1/responses")
        .header("authorization", format!("Bearer {KEY}"))
        .header("content-type", "application/json")
}

fn request(body: Value) -> Request {
    post().body(Body::from(body.to_string())).unwrap()
}

fn main_loop_request(body: Value) -> Request {
    post()
        .header(MAIN_LOOP_HEADER, "main")
        .header(INVOCATION_HEADER, INVOCATION)
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn streaming_body() -> Value {
    json!({
        "model": "gpt-6.2-sol",
        "stream": true,
        "input": [{ "role": "user", "content": "hi" }],
        "tools": [{ "type": "function", "name": "bash", "parameters": {} }],
    })
}

async fn read(response: Response) -> (StatusCode, HeaderMap, Bytes) {
    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, headers, body)
}

async fn error_of(response: Response) -> (StatusCode, Value) {
    let (status, _, body) = read(response).await;
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn a_stream_passes_through_unchanged_and_bills_its_usage_against_the_agent() {
    let mut rig = rig(Answer::Normal, None, Vec::new()).await;

    let response = rig
        .router
        .clone()
        .oneshot(request(streaming_body()))
        .await
        .unwrap();
    let (status, headers, body) = read(response).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, UPSTREAM_SSE.as_bytes());
    assert_eq!(headers["content-type"], "text/event-stream");
    assert_eq!(headers["x-request-id"], "req_upstream");
    assert!(headers.get("openai-organization").is_none());

    let seen = rig.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].path, "/v1/responses");
    assert_eq!(seen[0].authorization.as_deref(), Some("Bearer sk-macro"));
    assert!(!seen[0].headers.iter().any(|name| name == "traceparent"));
    assert_eq!(seen[0].body["store"], false);
    assert_eq!(seen[0].body["service_tier"], "default");

    let event = rig.usage.recv().await.unwrap();
    assert_eq!(event.model, "gpt-6.2-sol");
    assert_eq!(event.user, agent());
    assert_eq!(
        event.amount,
        UsageAmount::Tokens {
            input: 200,
            output: 90,
            cache_read: 1000,
            cache_write: 0,
        }
    );

    let observed = rig.finals.recv().await.unwrap();
    assert_eq!(observed.outcome, ProviderOutcome::Succeeded);
    assert!(matches!(observed.usage, UsageEvidence::Reported(_)));
    assert_eq!(
        observed.provider_request_id.as_ref().map(|id| id.as_str()),
        Some("req_upstream")
    );
    let begun = rig.tracking.begins.lock().unwrap()[0].clone();
    assert_eq!(begun.model.provider(), "openai");
    assert_eq!(begun.model.model(), "gpt-6.2-sol");
    assert_eq!(begun.user, agent());
}

#[tokio::test]
async fn a_whole_answer_bills_its_usage_and_journals_under_the_invocation() {
    let mut rig = rig(Answer::Normal, None, Vec::new()).await;
    let body = json!({ "model": "gpt-6-luna", "input": "hi" });

    let response = rig
        .router
        .clone()
        .oneshot(main_loop_request(body))
        .await
        .unwrap();
    let (status, _, body) = read(response).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, UPSTREAM_JSON.as_bytes());
    let event = rig.usage.recv().await.unwrap();
    assert_eq!(event.model, "gpt-6-luna");
    assert_eq!(
        event.amount,
        UsageAmount::Tokens {
            input: 30,
            output: 5,
            cache_read: 0,
            cache_write: 0,
        }
    );
    rig.finals.recv().await.unwrap();
    let begun = rig.tracking.begins.lock().unwrap()[0].clone();
    assert_eq!(
        begun.run_id,
        ai_usage::financial::RunId::try_from(uuid::Uuid::parse_str(INVOCATION).unwrap()).unwrap()
    );
    // No tools offered: not the main loop, so no notices were claimed.
    assert_eq!(*rig.notices.claimed.lock().unwrap(), 0);
}

#[tokio::test]
async fn the_main_loop_carries_the_agents_notices_and_they_are_delivered_once_it_finished() {
    let mut rig = rig(Answer::Normal, None, vec![7, 8]).await;

    let response = rig
        .router
        .clone()
        .oneshot(main_loop_request(streaming_body()))
        .await
        .unwrap();
    let (status, _, _) = read(response).await;

    assert_eq!(status, StatusCode::OK);
    let sent = rig.seen.lock().unwrap()[0].body.clone();
    assert_eq!(
        sent["input"][1],
        json!({
            "type": "message",
            "role": "user",
            "content": [
                { "type": "input_text", "text": "<macro-runtime-notice>{\"id\":7}</macro-runtime-notice>" },
                { "type": "input_text", "text": "<macro-runtime-notice>{\"id\":8}</macro-runtime-notice>" },
            ],
        })
    );
    assert_eq!(rig.settled.recv().await.unwrap(), (true, vec![7, 8]));
    assert!(rig.notices.pending.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_request_not_marked_main_takes_no_notices() {
    let rig = rig(Answer::Normal, None, vec![7]).await;

    let response = rig
        .router
        .clone()
        .oneshot(request(streaming_body()))
        .await
        .unwrap();
    read(response).await;

    assert_eq!(*rig.notices.claimed.lock().unwrap(), 0);
    let sent = rig.seen.lock().unwrap()[0].body.clone();
    assert_eq!(sent["input"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_failed_answer_gives_its_notices_back() {
    let mut rig = rig(Answer::Failing, None, vec![7]).await;

    let response = rig
        .router
        .clone()
        .oneshot(main_loop_request(streaming_body()))
        .await
        .unwrap();
    let (status, body) = error_of(response).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"]["type"], "server_error");
    assert_eq!(rig.settled.recv().await.unwrap(), (false, vec![7]));
    assert_eq!(*rig.notices.pending.lock().unwrap(), vec![7]);
    let observed = rig.finals.recv().await.unwrap();
    assert_eq!(observed.outcome, ProviderOutcome::Failed);
    assert!(rig.usage.try_recv().is_err());
}

#[tokio::test]
async fn a_caller_that_hangs_up_mid_stream_still_pays_for_the_whole_answer() {
    let release = Arc::new(tokio::sync::Notify::new());
    let mut rig = rig(Answer::Held(release.clone()), None, vec![7]).await;

    let response = rig
        .router
        .clone()
        .oneshot(main_loop_request(streaming_body()))
        .await
        .unwrap();
    let mut body = response.into_body().into_data_stream();
    let first = body.next().await.unwrap().unwrap();
    assert!(!first.is_empty());
    drop(body);

    // The notices go back while the provider is still quiet, and the rest
    // is drained for its usage.
    assert_eq!(rig.settled.recv().await.unwrap(), (false, vec![7]));
    release.notify_one();
    let event = rig.usage.recv().await.unwrap();
    assert_eq!(event.model, "gpt-6.2-sol");
    let observed = rig.finals.recv().await.unwrap();
    assert_eq!(observed.outcome, ProviderOutcome::Succeeded);
}

#[tokio::test]
async fn a_caller_that_hangs_up_before_a_whole_answer_came_still_pays_for_it() {
    let headed = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let mut rig = rig(
        Answer::HeldBody {
            headed: headed.clone(),
            release: release.clone(),
        },
        None,
        Vec::new(),
    )
    .await;

    let call = tokio::spawn(rig.router.clone().oneshot(request(json!({
        "model": "gpt-6-luna",
        "input": "hi",
    }))));
    headed.notified().await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());

    release.notify_one();
    let event = rig.usage.recv().await.unwrap();
    assert_eq!(event.model, "gpt-6-luna");
    let observed = rig.finals.recv().await.unwrap();
    assert_eq!(observed.outcome, ProviderOutcome::Succeeded);
}

#[tokio::test]
async fn a_refused_agent_gets_the_openai_error_shape_and_nothing_is_forwarded() {
    for (refusal, status, kind, code) in [
        (
            Some(CallerRefusal::Unauthenticated),
            StatusCode::UNAUTHORIZED,
            "authentication_error",
            "unauthenticated",
        ),
        (
            Some(CallerRefusal::Forbidden),
            StatusCode::FORBIDDEN,
            "permission_error",
            "forbidden",
        ),
        (
            Some(CallerRefusal::Unavailable),
            StatusCode::SERVICE_UNAVAILABLE,
            "service_unavailable",
            "unavailable",
        ),
    ] {
        let rig = rig(Answer::Normal, refusal, Vec::new()).await;
        let response = rig
            .router
            .clone()
            .oneshot(request(streaming_body()))
            .await
            .unwrap();
        let (got, body) = error_of(response).await;
        assert_eq!(got, status);
        assert_eq!(body["error"]["type"], kind);
        assert_eq!(body["error"]["code"], code);
        assert!(rig.seen.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn a_held_agent_is_told_when_to_retry() {
    let rig = rig(
        Answer::Normal,
        Some(CallerRefusal::Held {
            retry_after: Duration::from_secs(10),
        }),
        Vec::new(),
    )
    .await;
    let response = rig
        .router
        .clone()
        .oneshot(request(streaming_body()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.headers()["retry-after"], "10");
    let (_, body) = error_of(response).await;
    assert_eq!(body["error"]["code"], "agent_held");
}

#[tokio::test]
async fn no_key_and_a_wrong_key_are_unauthenticated() {
    let rig = rig(Answer::Normal, None, Vec::new()).await;
    for authorization in [None, Some("Bearer mak_other")] {
        let mut builder = axum::http::Request::post("/brain/openai/v1/responses");
        if let Some(authorization) = authorization {
            builder = builder.header("authorization", authorization);
        }
        let response = rig
            .router
            .clone()
            .oneshot(
                builder
                    .body(Body::from(streaming_body().to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    assert!(rig.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_model_off_the_list_is_refused_before_anything_is_spent() {
    let rig = rig(Answer::Normal, None, vec![7]).await;
    let response = rig
        .router
        .clone()
        .oneshot(main_loop_request(json!({
            "model": "gpt-4o",
            "input": "hi",
            "tools": [{ "type": "function", "name": "bash" }],
        })))
        .await
        .unwrap();
    let (status, body) = error_of(response).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "model_not_allowed");
    assert!(rig.seen.lock().unwrap().is_empty());
    assert_eq!(*rig.notices.claimed.lock().unwrap(), 0);
    assert!(rig.tracking.begins.lock().unwrap().is_empty());
}

#[tokio::test]
async fn other_openai_paths_are_not_served() {
    let rig = rig(Answer::Normal, None, Vec::new()).await;
    for (method, path) in [
        ("POST", "/brain/openai/v1/chat/completions"),
        ("GET", "/brain/openai/v1/responses/resp_1"),
        ("POST", "/brain/openai/v1/files"),
    ] {
        let response = rig
            .router
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method(method)
                    .uri(path)
                    .header("authorization", format!("Bearer {KEY}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        assert!(
            status == StatusCode::NOT_FOUND || status == StatusCode::METHOD_NOT_ALLOWED,
            "{method} {path}: {status}"
        );
    }
    assert!(rig.seen.lock().unwrap().is_empty());
}

const GEMINI_SSE: &str = "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"functionCall\":{\"name\":\"bash\",\"args\":{}},\"thoughtSignature\":\"c2ln\"}]}}],\"usageMetadata\":{\"promptTokenCount\":900,\"totalTokenCount\":900},\"responseId\":\"gem_1\"}\n\
\n\
data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":900,\"cachedContentTokenCount\":600,\"candidatesTokenCount\":20,\"thoughtsTokenCount\":30,\"totalTokenCount\":950},\"responseId\":\"gem_1\"}\n\
\n";

/// What the fake Gemini saw of one request.
#[derive(Debug, Clone)]
struct SeenGemini {
    path: String,
    query: Option<String>,
    key: Option<String>,
    authorization: Option<String>,
    body: Value,
}

async fn fake_gemini() -> (String, Arc<Mutex<Vec<SeenGemini>>>) {
    let seen = Arc::new(Mutex::new(Vec::<SeenGemini>::new()));
    let recorded = seen.clone();
    let app = Router::new().fallback(move |request: Request| {
        let recorded = recorded.clone();
        async move {
            let (parts, body) = request.into_parts();
            let body: Value =
                serde_json::from_slice(&to_bytes(body, usize::MAX).await.unwrap()).unwrap();
            let header = |name: &str| {
                parts
                    .headers
                    .get(name)
                    .map(|value| value.to_str().unwrap().to_owned())
            };
            let refuse = body["refuse"] == true;
            recorded.lock().unwrap().push(SeenGemini {
                path: parts.uri.path().to_owned(),
                query: parts.uri.query().map(str::to_owned),
                key: header("x-goog-api-key"),
                authorization: header("authorization"),
                body,
            });
            if refuse {
                let mut response = Response::new(Body::from(
                    r#"{"error":{"code":429,"message":"Quota exceeded for project macro-secret","status":"RESOURCE_EXHAUSTED"}}"#,
                ));
                *response.status_mut() = StatusCode::TOO_MANY_REQUESTS;
                response
                    .headers_mut()
                    .insert(header::RETRY_AFTER, HeaderValue::from_static("30"));
                return response;
            }
            let pieces: Vec<Result<Bytes, std::io::Error>> = GEMINI_SSE
                .as_bytes()
                .chunks(31)
                .map(|piece| Ok(Bytes::copy_from_slice(piece)))
                .collect();
            let mut response = Response::new(Body::from_stream(futures::stream::iter(pieces)));
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/event-stream"),
            );
            response
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}"), seen)
}

struct GeminiRig {
    router: Router,
    seen: Arc<Mutex<Vec<SeenGemini>>>,
    usage: tokio::sync::mpsc::UnboundedReceiver<UsageEvent>,
    settled: tokio::sync::mpsc::UnboundedReceiver<(bool, Vec<u32>)>,
}

async fn gemini_rig(gemini_4_key: Option<&str>, pending: Vec<u32>) -> GeminiRig {
    capped_gemini_rig(gemini_4_key, pending, Arc::new(NoSpendingCap)).await
}

async fn capped_gemini_rig(
    gemini_4_key: Option<&str>,
    pending: Vec<u32>,
    cap: Arc<dyn SpendingCap>,
) -> GeminiRig {
    let (url, seen) = fake_gemini().await;
    let (events, usage) = tokio::sync::mpsc::unbounded_channel();
    let (finals, _) = tokio::sync::mpsc::unbounded_channel();
    let (settled_sender, settled) = tokio::sync::mpsc::unbounded_channel();
    let gateway = BrainGateway::new(
        crate::outbound::google::GoogleWire::new(
            &url,
            "gemini-shared",
            gemini_4_key.map(|key| (url.as_str(), key)),
        )
        .unwrap(),
        Callers { refusal: None },
        Arc::new(Notices {
            pending: Mutex::new(pending),
            claimed: Mutex::new(0),
            settled: Mutex::new(Some(settled_sender)),
        }),
        Arc::new(Recorder {
            events,
            tracking: Arc::new(Tracking {
                begins: Mutex::default(),
                finals,
            }),
        }),
        tokio_util::task::TaskTracker::new(),
    )
    .with_cap(cap);
    GeminiRig {
        router: google_router(gateway),
        seen,
        usage,
        settled,
    }
}

fn gemini_body() -> Value {
    json!({
        "contents": [
            { "role": "user", "parts": [{ "text": "hi" }] },
            { "role": "model", "parts": [{ "functionCall": { "name": "bash", "args": {} }, "thoughtSignature": "c2ln" }] },
            { "role": "user", "parts": [{ "functionResponse": { "name": "bash", "response": { "ok": true } } }] },
        ],
        "tools": [{ "functionDeclarations": [{ "name": "bash" }] }],
    })
}

fn gemini_request(path: &str, body: &Value) -> Request {
    axum::http::Request::post(path)
        .header("authorization", format!("Bearer {KEY}"))
        .header(MAIN_LOOP_HEADER, "main")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn a_gemini_stream_runs_on_macros_key_keeps_its_signatures_and_bills_thoughts_as_output() {
    let mut rig = gemini_rig(Some("gemini-4-key"), vec![3]).await;

    let response = rig
        .router
        .clone()
        .oneshot(gemini_request(
            "/brain/google/v1beta/models/gemini-4-neon:streamGenerateContent?alt=sse",
            &gemini_body(),
        ))
        .await
        .unwrap();
    let (status, _, body) = read(response).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, GEMINI_SSE.as_bytes());
    let seen = rig.seen.lock().unwrap()[0].clone();
    assert_eq!(
        seen.path,
        "/v1beta/models/gemini-4-neon:streamGenerateContent"
    );
    assert_eq!(seen.query.as_deref(), Some("alt=sse"));
    assert_eq!(seen.key.as_deref(), Some("gemini-4-key"));
    assert_eq!(seen.authorization, None);
    // The history goes as it came, signatures and all, with the notice last
    // in the user's function-response turn.
    let mut expected = gemini_body();
    expected["contents"][2]["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "text": "<macro-runtime-notice>{\"id\":3}</macro-runtime-notice>" }));
    assert_eq!(seen.body, expected);

    let event = rig.usage.recv().await.unwrap();
    assert_eq!(event.model, "gemini-4-neon");
    assert_eq!(
        event.amount,
        UsageAmount::Tokens {
            input: 300,
            output: 50,
            cache_read: 600,
            cache_write: 0,
        }
    );
    assert_eq!(rig.settled.recv().await.unwrap(), (true, vec![3]));
}

#[tokio::test]
async fn hydrogen_runs_on_the_shared_key_and_neon_needs_the_gemini_4_catalog() {
    let rig = gemini_rig(None, Vec::new()).await;

    let hydrogen = rig
        .router
        .clone()
        .oneshot(gemini_request(
            "/brain/google/v1beta/models/gemini-4-hydrogen:streamGenerateContent?alt=sse",
            &gemini_body(),
        ))
        .await
        .unwrap();
    assert_eq!(hydrogen.status(), StatusCode::OK);
    read(hydrogen).await;
    assert_eq!(
        rig.seen.lock().unwrap()[0].key.as_deref(),
        Some("gemini-shared")
    );

    let neon = rig
        .router
        .clone()
        .oneshot(gemini_request(
            "/brain/google/v1beta/models/gemini-4-neon:streamGenerateContent?alt=sse",
            &gemini_body(),
        ))
        .await
        .unwrap();
    let (status, body) = error_of(neon).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["status"], "INVALID_ARGUMENT");
    assert_eq!(body["error"]["code"], 400);
    assert_eq!(
        body["error"]["message"],
        "model `gemini-4-neon` is not available on Macro credits; use one of: gemini-4-hydrogen"
    );
    assert_eq!(rig.seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_key_in_the_url_and_other_gemini_paths_are_refused() {
    let rig = gemini_rig(Some("gemini-4-key"), Vec::new()).await;
    for (path, status) in [
        (
            "/brain/google/v1beta/models/gemini-4-neon:streamGenerateContent?alt=sse&key=free-tier",
            StatusCode::BAD_REQUEST,
        ),
        (
            "/brain/google/v1beta/models/gemini-4-neon:generateContent?key=free-tier",
            StatusCode::BAD_REQUEST,
        ),
        (
            "/brain/google/v1beta/models/gemini-4-neon:streamGenerateContent",
            StatusCode::BAD_REQUEST,
        ),
        (
            "/brain/google/v1beta/models/gemini-4-neon:countTokens",
            StatusCode::NOT_FOUND,
        ),
        ("/brain/google/v1beta/cachedContents", StatusCode::NOT_FOUND),
    ] {
        let response = rig
            .router
            .clone()
            .oneshot(gemini_request(path, &gemini_body()))
            .await
            .unwrap();
        assert_eq!(response.status(), status, "{path}");
    }
    assert!(rig.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_stream_that_breaks_gives_its_notices_back_and_journals_the_interruption() {
    let release = Arc::new(tokio::sync::Notify::new());
    let mut rig = rig(Answer::BrokenStream(release.clone()), None, vec![7]).await;

    let response = rig
        .router
        .clone()
        .oneshot(main_loop_request(streaming_body()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    release.notify_one();
    assert!(to_bytes(response.into_body(), usize::MAX).await.is_err());

    assert_eq!(rig.settled.recv().await.unwrap(), (false, vec![7]));
    let observed = rig.finals.recv().await.unwrap();
    assert_eq!(observed.outcome, ProviderOutcome::Unknown);
    assert_eq!(
        observed.usage,
        UsageEvidence::Missing(ai_usage::financial::UnresolvedReason::Interrupted)
    );
    assert!(rig.usage.try_recv().is_err());
}

#[tokio::test]
async fn a_whole_answer_that_breaks_is_a_503_and_its_notices_go_back() {
    let mut rig = rig(Answer::BrokenBody, None, vec![7]).await;

    let response = rig
        .router
        .clone()
        .oneshot(main_loop_request(json!({
            "model": "gpt-6-luna",
            "input": "hi",
            "tools": [{ "type": "function", "name": "bash" }],
        })))
        .await
        .unwrap();
    let (status, body) = error_of(response).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "upstream_unreachable");
    assert_eq!(rig.settled.recv().await.unwrap(), (false, vec![7]));
    let observed = rig.finals.recv().await.unwrap();
    assert_eq!(observed.outcome, ProviderOutcome::Unknown);
}

#[tokio::test]
async fn usage_at_a_tier_with_no_price_is_journaled_but_never_billed_at_a_guess() {
    let mut rig = rig(Answer::Flex, None, Vec::new()).await;

    let response = rig
        .router
        .clone()
        .oneshot(request(json!({ "model": "gpt-6-luna", "input": "hi" })))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    read(response).await;

    let observed = rig.finals.recv().await.unwrap();
    assert!(matches!(observed.usage, UsageEvidence::Reported(_)));
    assert!(rig.usage.try_recv().is_err());
}

#[tokio::test]
async fn neons_refusals_keep_googles_words_inside_macro() {
    let rig = gemini_rig(Some("gemini-4-key"), Vec::new()).await;
    let mut body = gemini_body();
    body["refuse"] = json!(true);

    let neon = rig
        .router
        .clone()
        .oneshot(gemini_request(
            "/brain/google/v1beta/models/gemini-4-neon:streamGenerateContent?alt=sse",
            &body,
        ))
        .await
        .unwrap();
    assert_eq!(neon.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(neon.headers()["retry-after"], "30");
    let (_, error) = error_of(neon).await;
    assert_eq!(error["error"]["status"], "RESOURCE_EXHAUSTED");
    assert!(!error.to_string().contains("macro-secret"));

    let hydrogen = rig
        .router
        .clone()
        .oneshot(gemini_request(
            "/brain/google/v1beta/models/gemini-4-hydrogen:streamGenerateContent?alt=sse",
            &body,
        ))
        .await
        .unwrap();
    assert_eq!(hydrogen.status(), StatusCode::TOO_MANY_REQUESTS);
    let (_, error) = error_of(hydrogen).await;
    assert_eq!(error["error"]["status"], "RESOURCE_EXHAUSTED");
}

/// The month's limit is reached: only the wake that was running then goes
/// on. Records the wakes it was asked about.
#[derive(Default)]
struct ReachedCap {
    asked: Mutex<Vec<Option<uuid::Uuid>>>,
}

/// The wake that was running when the limit was reached.
const FINISHING: &str = "0193a1b2-0000-7000-8000-0000000000f1";

impl SpendingCap for ReachedCap {
    fn check<'a>(
        &'a self,
        caller: &'a BrainCaller,
        wake: Option<uuid::Uuid>,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), CapRefusal>> + Send + 'a>> {
        assert_eq!(caller.agent, agent());
        self.asked.lock().unwrap().push(wake);
        let finishing = wake == Some(uuid::Uuid::parse_str(FINISHING).unwrap());
        Box::pin(async move {
            if finishing {
                Ok(())
            } else {
                Err(CapRefusal::Reached)
            }
        })
    }
}

#[tokio::test]
async fn at_the_spending_limit_an_openai_call_is_refused_unless_its_wake_is_finishing() {
    let cap = Arc::new(ReachedCap::default());
    let rig = capped_rig(Answer::Normal, None, Vec::new(), cap.clone()).await;

    let refused = rig
        .router
        .clone()
        .oneshot(request(streaming_body()))
        .await
        .unwrap();
    let (status, body) = error_of(refused).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["error"]["type"], "rate_limit_error");
    assert_eq!(body["error"]["code"], "budget_reached");
    assert!(rig.seen.lock().unwrap().is_empty());

    let finishing = rig
        .router
        .clone()
        .oneshot(
            post()
                .header(WAKE_HEADER, FINISHING)
                .body(Body::from(streaming_body().to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(finishing.status(), StatusCode::OK);
    assert_eq!(rig.seen.lock().unwrap().len(), 1);
    assert_eq!(
        *cap.asked.lock().unwrap(),
        vec![None, Some(uuid::Uuid::parse_str(FINISHING).unwrap())]
    );
}

#[tokio::test]
async fn at_the_spending_limit_a_gemini_call_is_refused_unless_its_wake_is_finishing() {
    let cap = Arc::new(ReachedCap::default());
    let rig = capped_gemini_rig(Some("gemini-4-key"), Vec::new(), cap.clone()).await;
    let path = "/brain/google/v1beta/models/gemini-4-neon:streamGenerateContent?alt=sse";

    let refused = rig
        .router
        .clone()
        .oneshot(gemini_request(path, &gemini_body()))
        .await
        .unwrap();
    let (status, body) = error_of(refused).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["error"]["status"], "RESOURCE_EXHAUSTED");
    assert!(rig.seen.lock().unwrap().is_empty());

    let finishing = rig
        .router
        .clone()
        .oneshot(
            axum::http::Request::post(path)
                .header("authorization", format!("Bearer {KEY}"))
                .header(WAKE_HEADER, FINISHING)
                .body(Body::from(gemini_body().to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(finishing.status(), StatusCode::OK);
    assert_eq!(rig.seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_cap_falls_back_to_the_invocation_when_no_wake_is_named() {
    let cap = Arc::new(ReachedCap::default());
    let rig = capped_rig(Answer::Normal, None, Vec::new(), cap.clone()).await;
    let _ = rig
        .router
        .clone()
        .oneshot(main_loop_request(streaming_body()))
        .await
        .unwrap();
    assert_eq!(
        *cap.asked.lock().unwrap(),
        vec![Some(uuid::Uuid::parse_str(INVOCATION).unwrap())]
    );
}
