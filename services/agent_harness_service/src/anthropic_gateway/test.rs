use std::sync::Mutex;

use ai_billing_core::DisabledAiAdmissionService;
use axum::{body::to_bytes, http::Request as HttpRequest};
use tower::ServiceExt;
use {
    agent_session_core::model::AgentSessionId, agent_session_core::ports::AgentSessionRepo,
    agent_session_core::testing::InMemoryAgentSessionRepo,
    agent_session_core::testing::test_agent_session,
};
use {ai_usage_core::UsageAmount, ai_usage_core::UsageEvent};

use super::*;

const UPSTREAM_SSE: &str = "event: message_start\n\
data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-5\",\"content\":[],\"usage\":{\"input_tokens\":25,\"cache_creation_input_tokens\":100,\"cache_read_input_tokens\":4000,\"output_tokens\":1}}}\n\
\n\
event: content_block_delta\n\
data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\
\n\
event: message_delta\n\
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":15}}\n\
\n\
event: message_stop\n\
data: {\"type\":\"message_stop\"}\n\
\n";

const UPSTREAM_JSON: &str = r#"{"id":"msg_2","type":"message","role":"assistant","model":"claude-haiku-4-5-20251001","content":[{"type":"text","text":"hi"}],"stop_reason":"end_turn","usage":{"input_tokens":9,"cache_creation_input_tokens":0,"cache_read_input_tokens":2,"output_tokens":5}}"#;

/// What the fake Anthropic saw of one request.
#[derive(Debug, Clone)]
struct SeenRequest {
    path: String,
    headers: HeaderMap,
    body: String,
}

#[derive(Default)]
struct RecordingUsage(Mutex<Vec<UsageEvent>>);

impl UsageRecorder for RecordingUsage {
    fn record(&self, event: UsageEvent) {
        self.0.lock().unwrap().push(event);
    }
}

/// Serves a canned SSE stream (split into several writes) for streaming
/// requests and a canned JSON message otherwise, recording each request.
async fn fake_anthropic() -> (String, Arc<Mutex<Vec<SeenRequest>>>) {
    let seen = Arc::new(Mutex::new(Vec::<SeenRequest>::new()));
    let recorded = seen.clone();
    let app = Router::new().fallback(move |request: Request| {
        let recorded = recorded.clone();
        async move {
            let (parts, body) = request.into_parts();
            let body =
                String::from_utf8(to_bytes(body, usize::MAX).await.unwrap().to_vec()).unwrap();
            let streaming = body.contains("\"stream\":true");
            recorded.lock().unwrap().push(SeenRequest {
                path: parts.uri.path().to_owned(),
                headers: parts.headers,
                body,
            });

            let mut response = if streaming {
                let pieces: Vec<Result<axum::body::Bytes, std::io::Error>> = UPSTREAM_SSE
                    .as_bytes()
                    .chunks(37)
                    .map(|piece| Ok(axum::body::Bytes::copy_from_slice(piece)))
                    .collect();
                let mut response = Response::new(Body::from_stream(futures::stream::iter(pieces)));
                response.headers_mut().insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("text/event-stream; charset=utf-8"),
                );
                response
            } else {
                let mut response = Response::new(Body::from(UPSTREAM_JSON));
                response.headers_mut().insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                );
                response
            };
            response
                .headers_mut()
                .insert("request-id", HeaderValue::from_static("req_upstream_1"));
            response.headers_mut().insert(
                "anthropic-organization-id",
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

/// The computer the fake directory says serves every bot.
const COMPUTER: ComputerId =
    ComputerId::new_from_uuid(uuid::uuid!("0198f1a4-7b1c-7000-8000-000000000001"));

/// Answers every bot with the same computer, or none.
struct FixedComputer(Option<ComputerId>);

impl BotComputers for FixedComputer {
    async fn computer_for(&self, _bot: BotId) -> sqlx::Result<Option<ComputerId>> {
        Ok(self.0)
    }
}

/// Hands each usage event to the test as it is recorded.
struct UsageEvents(tokio::sync::mpsc::UnboundedSender<UsageEvent>);

impl UsageRecorder for UsageEvents {
    fn record(&self, event: UsageEvent) {
        self.0.send(event).unwrap();
    }
}

/// An upstream whose one streamed response is fed by the test.
async fn fed_anthropic(body: tokio::sync::mpsc::Receiver<axum::body::Bytes>) -> String {
    let body = Arc::new(Mutex::new(Some(body)));
    let app = Router::new().fallback(move || {
        let mut receiver = body.lock().unwrap().take().unwrap();
        async move {
            let chunks = futures::stream::poll_fn(move |context| receiver.poll_recv(context))
                .map(Ok::<_, std::io::Error>);
            let mut response = Response::new(Body::from_stream(chunks));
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
    format!("http://{address}")
}

#[tokio::test]
async fn a_caller_that_hangs_up_mid_stream_is_still_billed_for_the_whole_response() {
    let (feed, body) = tokio::sync::mpsc::channel(4);
    let upstream_url = fed_anthropic(body).await;
    let repo = InMemoryAgentSessionRepo::new();
    let session = test_agent_session(AgentSessionId::new());
    repo.insert_session(session.clone());
    repo.set_egress_token_hash(session.id, &SessionToken::new("session-secret").hash())
        .await
        .unwrap();
    let (recorded, mut events) = tokio::sync::mpsc::unbounded_channel();
    let app = router(
        GatewayState::new(
            Arc::new(repo),
            FixedComputer(Some(COMPUTER)),
            Arc::new(DisabledAiAdmissionService),
            Arc::new(UsageEvents(recorded)),
            &upstream_url,
            "upstream-key",
        )
        .unwrap(),
    );

    let (start, rest) =
        UPSTREAM_SSE.split_at(UPSTREAM_SSE.find("event: content_block_delta").unwrap());
    feed.send(axum::body::Bytes::from_static(start.as_bytes()))
        .await
        .unwrap();
    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("authorization", "Bearer session-secret")
                .body(Body::from(
                    r#"{"model":"claude-sonnet-5","max_tokens":1024,"stream":true,"messages":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let mut caller = response.into_body().into_data_stream();
    assert!(caller.next().await.unwrap().is_ok());
    drop(caller);

    feed.send(axum::body::Bytes::from_static(rest.as_bytes()))
        .await
        .unwrap();
    drop(feed);

    let event = events.recv().await.unwrap();
    assert_eq!(
        event.amount,
        UsageAmount::Tokens {
            input: 25,
            output: 15,
            cache_read: 4000,
            cache_write: 100,
        }
    );
}

async fn gateway(upstream_url: &str) -> (Router, AgentSession, Arc<RecordingUsage>) {
    gateway_with(upstream_url, Some(COMPUTER)).await
}

/// A gateway whose one session's bot runs on `computer`.
async fn gateway_with(
    upstream_url: &str,
    computer: Option<ComputerId>,
) -> (Router, AgentSession, Arc<RecordingUsage>) {
    let mut session = test_agent_session(AgentSessionId::new());
    session.harness = "macrod".into();
    gateway_for(upstream_url, computer, session).await
}

/// A gateway serving `session`, whose bot runs on `computer`.
async fn gateway_for(
    upstream_url: &str,
    computer: Option<ComputerId>,
    session: AgentSession,
) -> (Router, AgentSession, Arc<RecordingUsage>) {
    gateway_admitting(
        upstream_url,
        computer,
        session,
        Arc::new(DisabledAiAdmissionService),
    )
    .await
}

/// A gateway serving `session`, whose bot runs on `computer`, admitting
/// calls through `admission`.
async fn gateway_admitting(
    upstream_url: &str,
    computer: Option<ComputerId>,
    session: AgentSession,
    admission: Arc<dyn AiAdmissionService>,
) -> (Router, AgentSession, Arc<RecordingUsage>) {
    let (state, usage) = gateway_state(upstream_url, computer, &session, admission).await;
    (router(state), session, usage)
}

/// The state of a gateway serving `session`, whose bot runs on `computer`,
/// admitting calls through `admission`.
async fn gateway_state(
    upstream_url: &str,
    computer: Option<ComputerId>,
    session: &AgentSession,
    admission: Arc<dyn AiAdmissionService>,
) -> (
    GatewayState<InMemoryAgentSessionRepo, FixedComputer>,
    Arc<RecordingUsage>,
) {
    let repo = InMemoryAgentSessionRepo::new();
    repo.insert_session(session.clone());
    repo.set_egress_token_hash(session.id, &SessionToken::new("session-secret").hash())
        .await
        .unwrap();
    let usage = Arc::new(RecordingUsage::default());
    let state = GatewayState::new(
        Arc::new(repo),
        FixedComputer(computer),
        admission,
        usage.clone(),
        upstream_url,
        "upstream-key",
    )
    .unwrap();
    (state, usage)
}

/// The rollout gates selling computers, not using them: a teammate outside it,
/// or anyone once it is off, still runs Claude on a team computer.
#[tokio::test]
async fn a_flag_off_teammate_on_a_team_computer_is_forwarded() {
    let (upstream_url, seen) = fake_anthropic().await;
    // Nothing about the rollout is consulted.
    let (app, _session, _usage) = gateway_with(&upstream_url, Some(COMPUTER)).await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("authorization", "Bearer session-secret")
                .body(Body::from(
                    r#"{"model":"claude-sonnet-5","max_tokens":16,"messages":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_session_off_a_macro_computer_is_refused_before_anthropic_is_called() {
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, _session, usage) = gateway_with(&upstream_url, None).await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("authorization", "Bearer session-secret")
                .body(Body::from(
                    r#"{"model":"claude-sonnet-5","max_tokens":16,"messages":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(body["error"]["type"], "permission_error");
    assert!(seen.lock().unwrap().is_empty());
    assert!(usage.0.lock().unwrap().is_empty());
}

/// opencode in a managed sandbox sends its session token as its Anthropic API
/// key and names Haiku by its undated alias; the sandbox is Macro's, so no
/// computer is asked for.
#[tokio::test]
async fn a_sandboxed_coder_session_is_forwarded_on_its_token_as_api_key() {
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, session, usage) =
        gateway_for(&upstream_url, None, sandboxed_coder_session(STAFF)).await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("x-api-key", "session-secret")
                .body(Body::from(
                    r#"{"model":"claude-haiku-4-5","max_tokens":16,"messages":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].headers["x-api-key"], "upstream-key");
    let events = usage.0.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].model, "claude-haiku-4-5");
    assert_eq!(&events[0].user, session.owner_user().unwrap());
}

/// A Macro staff member: the owner of a sandboxed coder session the gateway
/// serves, and the brain routes' teammate creator.
const STAFF: &str = "macro|admin@macro.com";

fn sandboxed_coder_session(owner: &'static str) -> AgentSession {
    let mut session = test_agent_session(AgentSessionId::new());
    session.bot_id = bot_id::MACRO_CODER_BOT_ID;
    session.harness = "opencode".into();
    session.owner_id = model_owner::Owner::User(
        macro_user_id::user_id::MacroUserIdStr::parse_from_str(owner).unwrap(),
    );
    session
}

/// The sandboxed coder is Macro staff's only: a session of it owned by anyone
/// else is refused on both endpoints before Anthropic is called or anything
/// is recorded, whichever way its token is sent.
#[tokio::test]
async fn a_sandboxed_coder_session_owned_outside_staff_is_refused() {
    for path in [
        "/anthropic/v1/messages",
        "/anthropic/v1/messages/count_tokens",
    ] {
        for header in ["x-api-key", "authorization"] {
            let (upstream_url, seen) = fake_anthropic().await;
            let (app, _session, usage) = gateway_for(
                &upstream_url,
                Some(COMPUTER),
                sandboxed_coder_session("macro|owner@example.com"),
            )
            .await;
            let value = match header {
                "authorization" => "Bearer session-secret",
                _ => "session-secret",
            };

            let response = app
                .oneshot(
                    HttpRequest::post(path)
                        .header(header, value)
                        .body(Body::from(
                            r#"{"model":"claude-haiku-4-5","max_tokens":16,"messages":[]}"#,
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();

            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path} {header}");
            let body: serde_json::Value =
                serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                    .unwrap();
            assert_eq!(body["error"]["type"], "permission_error");
            assert!(seen.lock().unwrap().is_empty(), "{path} {header}");
            assert!(usage.0.lock().unwrap().is_empty(), "{path} {header}");
        }
    }
}

/// A token in `x-api-key` opens nothing a bearer would not: off a computer and
/// outside Macro's sandbox, the session is still refused.
#[tokio::test]
async fn a_token_as_api_key_off_a_computer_is_still_refused() {
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, _session, _usage) = gateway_with(&upstream_url, None).await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("x-api-key", "session-secret")
                .body(Body::from(
                    r#"{"model":"claude-sonnet-5","max_tokens":16,"messages":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn streams_messages_through_with_our_key_and_records_usage() {
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, session, usage) = gateway(&upstream_url).await;
    let request_body = r#"{"model":"claude-sonnet-5","max_tokens":1024,"stream":true,"messages":[{"role":"user","content":"hi"}]}"#;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("authorization", "Bearer session-secret")
                .header("x-api-key", "caller-key")
                .header("cookie", "session=caller")
                .header("anthropic-version", "2023-06-01")
                .header("anthropic-beta", "claude-code-20250219")
                .header("anthropic-beta", "interleaved-thinking-2025-05-14")
                .header("content-type", "application/json")
                .body(Body::from(request_body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["content-type"],
        "text/event-stream; charset=utf-8"
    );
    assert_eq!(response.headers()["request-id"], "req_upstream_1");
    assert!(
        response
            .headers()
            .get("anthropic-organization-id")
            .is_none()
    );
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(std::str::from_utf8(&body).unwrap(), UPSTREAM_SSE);

    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].path, "/v1/messages");
    assert_eq!(seen[0].body, request_body);
    assert_eq!(seen[0].headers["x-api-key"], "upstream-key");
    assert_eq!(seen[0].headers["anthropic-version"], "2023-06-01");
    let betas: Vec<&str> = seen[0]
        .headers
        .get_all("anthropic-beta")
        .iter()
        .map(|value| value.to_str().unwrap())
        .collect();
    assert_eq!(
        betas,
        ["claude-code-20250219", "interleaved-thinking-2025-05-14"]
    );
    assert!(seen[0].headers.get("authorization").is_none());
    assert!(seen[0].headers.get("cookie").is_none());

    let events = usage.0.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].feature, AiFeature::AgentSession);
    assert_eq!(&events[0].user, session.owner_user().unwrap());
    assert_eq!(events[0].entity, Some(session.id.as_uuid()));
    assert_eq!(events[0].model, "claude-sonnet-5");
    assert_eq!(
        events[0].amount,
        UsageAmount::Tokens {
            input: 25,
            output: 15,
            cache_read: 4000,
            cache_write: 100,
        }
    );
}

#[tokio::test]
async fn non_streaming_messages_record_usage_under_the_priced_model() {
    let (upstream_url, _seen) = fake_anthropic().await;
    let (app, _session, usage) = gateway(&upstream_url).await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("authorization", "Bearer session-secret")
                .header("anthropic-version", "2023-06-01")
                .body(Body::from(
                    r#"{"model":"claude-haiku-4-5-20251001","max_tokens":16,"messages":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(std::str::from_utf8(&body).unwrap(), UPSTREAM_JSON);
    let events = usage.0.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].model, "claude-haiku-4-5");
    assert_eq!(
        events[0].amount,
        UsageAmount::Tokens {
            input: 9,
            output: 5,
            cache_read: 2,
            cache_write: 0,
        }
    );
}

#[tokio::test]
async fn sonnet_5_5_messages_are_forwarded_and_metered_under_the_priced_model() {
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, _session, usage) = gateway(&upstream_url).await;
    let request = r#"{"model":"claude-sonnet-5-5","max_tokens":16,"messages":[]}"#;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("authorization", "Bearer session-secret")
                .body(Body::from(request))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let requests = seen.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/v1/messages");
    assert_eq!(requests[0].body, request);
    let events = usage.0.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].model, "claude-sonnet-5-5");
    assert_eq!(
        events[0].amount,
        UsageAmount::Tokens {
            input: 9,
            output: 5,
            cache_read: 2,
            cache_write: 0,
        }
    );
}

#[tokio::test]
async fn count_tokens_is_forwarded_without_recording_usage() {
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, _session, usage) = gateway(&upstream_url).await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages/count_tokens")
                .header("authorization", "Bearer session-secret")
                .body(Body::from(r#"{"model":"claude-opus-5-5","messages":[]}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(seen.lock().unwrap()[0].path, "/v1/messages/count_tokens");
    assert!(usage.0.lock().unwrap().is_empty());
}

/// Refuses every owner: its allowance is used up.
struct AllowanceExhausted;

impl AiAdmissionService for AllowanceExhausted {
    fn admit<'a>(
        &'a self,
        _user: &'a macro_user_id::user_id::MacroUserIdStr<'_>,
        _feature: AiFeature,
    ) -> ai_billing_core::AdmissionFuture<'a> {
        Box::pin(async {
            Err(AiAdmissionError::Denied(
                ai_billing_core::DenyReason::AllowanceExhausted,
            ))
        })
    }
}

/// `count_tokens` spends no tokens but does spend Macro's rate limit: an
/// owner without allowance is refused it like a message.
#[tokio::test]
async fn count_tokens_from_an_owner_without_allowance_reaches_nothing() {
    let (upstream_url, seen) = fake_anthropic().await;
    let mut session = test_agent_session(AgentSessionId::new());
    session.harness = "macrod".into();
    let (app, _session, usage) = gateway_admitting(
        &upstream_url,
        Some(COMPUTER),
        session,
        Arc::new(AllowanceExhausted),
    )
    .await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages/count_tokens")
                .header("authorization", "Bearer session-secret")
                .body(Body::from(r#"{"model":"claude-opus-5-5","messages":[]}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(body["error"]["type"], "permission_error");
    assert!(seen.lock().unwrap().is_empty());
    assert!(usage.0.lock().unwrap().is_empty());
}

/// An upstream that starts every streamed answer at once, sends a ping once
/// `stage` reaches [`PINGED`], and finishes once it reaches [`FINISHED`];
/// how many requests reached it.
async fn held_anthropic(
    stage: tokio::sync::watch::Receiver<u8>,
) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let reached = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = Arc::clone(&reached);
    let app = Router::new().fallback(move || {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let stage = stage.clone();
        async move {
            let (start, rest) =
                UPSTREAM_SSE.split_at(UPSTREAM_SSE.find("event: content_block_delta").unwrap());
            let first = futures::stream::once(std::future::ready(Ok::<_, std::io::Error>(
                axum::body::Bytes::from_static(start.as_bytes()),
            )));
            let reached = |at: u8, chunk: &'static str| {
                let mut stage = stage.clone();
                futures::stream::once(async move {
                    let _ = stage.wait_for(|stage| *stage >= at).await;
                    Ok(axum::body::Bytes::from_static(chunk.as_bytes()))
                })
            };
            let ping = reached(PINGED, "event: ping\ndata: {\"type\": \"ping\"}\n\n");
            let last = reached(FINISHED, rest);
            let mut response = Response::new(Body::from_stream(first.chain(ping).chain(last)));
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
    (format!("http://{address}"), reached)
}

/// [`held_anthropic`]'s stage at which its answers send a ping: a caller that
/// hung up is noticed on the next chunk.
const PINGED: u8 = 1;
/// [`held_anthropic`]'s stage at which its answers finish.
const FINISHED: u8 = 2;

/// A streamed message on the session token.
fn streamed() -> HttpRequest<Body> {
    HttpRequest::post("/anthropic/v1/messages")
        .header("authorization", "Bearer session-secret")
        .body(Body::from(
            r#"{"model":"claude-sonnet-5","max_tokens":1024,"stream":true,"messages":[]}"#,
        ))
        .unwrap()
}

/// A `count_tokens` call on the session token.
fn counted() -> HttpRequest<Body> {
    HttpRequest::post("/anthropic/v1/messages/count_tokens")
        .header("authorization", "Bearer session-secret")
        .body(Body::from(r#"{"model":"claude-opus-5-5","messages":[]}"#))
        .unwrap()
}

/// `response` is a refusal to retry after `retry_after` seconds.
async fn assert_rate_limited(response: Response, retry_after: u64) {
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        response.headers()[header::RETRY_AFTER],
        retry_after.to_string()
    );
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(body["error"]["type"], "rate_limit_error");
}

/// Every owner's calls upstream, as the gateway counts them.
type HeldCalls = tokio::sync::watch::Receiver<
    std::collections::HashMap<macro_user_id::user_id::MacroUserIdStr<'static>, limits::Held>,
>;

/// Wait until the owners' calls upstream add up to `live` and `draining`.
async fn held_calls(held: &mut HeldCalls, live: u16, draining: u16) {
    held.wait_for(|held| {
        held.values()
            .fold((0, 0), |(l, d), calls| (l + calls.live, d + calls.draining))
            == (live, draining)
    })
    .await
    .unwrap();
}

/// A gateway for a session on a Macro computer, admitting every call, and
/// its owners' calls upstream.
async fn watched_gateway(upstream_url: &str) -> (Router, HeldCalls) {
    let mut session = test_agent_session(AgentSessionId::new());
    session.harness = "macrod".into();
    let (state, _usage) = gateway_state(
        upstream_url,
        Some(COMPUTER),
        &session,
        Arc::new(DisabledAiAdmissionService),
    )
    .await;
    let held = state.limits.watch();
    (router(state), held)
}

/// Usage is recorded only when an answer ends, so calls in flight all pass
/// admission against the same allowance: past the cap, an owner's calls are
/// refused, `count_tokens` included, before Anthropic sees them. A finished
/// answer gives its slot back.
#[tokio::test]
async fn an_owners_calls_beyond_the_cap_in_flight_are_refused_and_never_reach_anthropic() {
    let (stage, staged) = tokio::sync::watch::channel(0);
    let (upstream_url, reached) = held_anthropic(staged).await;
    let (app, mut held) = watched_gateway(&upstream_url).await;

    let mut running = Vec::new();
    for _ in 0..limits::MAX_CALLS_IN_FLIGHT {
        let response = app.clone().oneshot(streamed()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        running.push(response);
    }

    for request in [streamed(), counted()] {
        let response = app.clone().oneshot(request).await.unwrap();
        assert_rate_limited(response, limits::IN_FLIGHT_RETRY_AFTER.as_secs()).await;
    }
    assert_eq!(
        reached.load(std::sync::atomic::Ordering::SeqCst),
        usize::from(limits::MAX_CALLS_IN_FLIGHT)
    );

    // The calls already running are untouched.
    stage.send(FINISHED).unwrap();
    for response in running {
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(body.ends_with(b"event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"));
    }

    // Once they end, their slots are free again.
    held_calls(&mut held, 0, 0).await;
    let response = app.clone().oneshot(streamed()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    to_bytes(response.into_body(), usize::MAX).await.unwrap();
}

/// An interrupted answer is still read to its end so it is billed, but it
/// stops holding a live slot, so interrupts don't lock the owner out. Those
/// drains are capped too: an owner can't keep spending upstream by starting
/// and abandoning calls.
#[tokio::test]
async fn an_interrupted_answer_frees_its_live_slot_until_the_draining_cap_is_full() {
    let (stage, staged) = tokio::sync::watch::channel(0);
    let (upstream_url, reached) = held_anthropic(staged).await;
    let (app, mut held) = watched_gateway(&upstream_url).await;
    let (live_cap, draining_cap) = (limits::MAX_CALLS_IN_FLIGHT, limits::MAX_CALLS_DRAINING);

    // A live cap's worth of calls, all interrupted.
    let mut interrupted = Vec::new();
    for _ in 0..live_cap {
        let response = app.clone().oneshot(streamed()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        interrupted.push(response);
    }
    held_calls(&mut held, live_cap, 0).await;
    drop(interrupted);
    stage.send(PINGED).unwrap();
    held_calls(&mut held, 0, live_cap).await;

    // The owner can start as many again, until the drains fill their cap.
    for _ in live_cap..draining_cap {
        let response = app.clone().oneshot(streamed()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
    held_calls(&mut held, 0, draining_cap).await;
    let response = app.clone().oneshot(streamed()).await.unwrap();
    assert_rate_limited(response, limits::IN_FLIGHT_RETRY_AFTER.as_secs()).await;
    assert_eq!(
        reached.load(std::sync::atomic::Ordering::SeqCst),
        usize::from(draining_cap)
    );

    // Drains that end make room again.
    stage.send(FINISHED).unwrap();
    held_calls(&mut held, 0, 0).await;
    let response = app.clone().oneshot(streamed()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    to_bytes(response.into_body(), usize::MAX).await.unwrap();
}

/// `count_tokens` spends no tokens, so it is paced on its own: a burst, then
/// a refusal saying when to retry.
#[tokio::test]
async fn count_tokens_past_its_burst_is_refused_until_the_next_interval() {
    let (upstream_url, _seen) = fake_anthropic().await;
    let (app, _session, _usage) = gateway(&upstream_url).await;

    let mut allowed = 0;
    let refused = loop {
        let response = app.clone().oneshot(counted()).await.unwrap();
        if response.status() != StatusCode::OK {
            break response;
        }
        to_bytes(response.into_body(), usize::MAX).await.unwrap();
        allowed += 1;
    };
    // A slow run may earn a call back each interval, never fewer than a burst.
    assert!(allowed >= limits::COUNT_TOKENS_BURST, "{allowed}");
    assert_rate_limited(refused, limits::COUNT_TOKENS_INTERVAL.as_secs()).await;
}

/// A call refused for allowance gives its slot back and spends no
/// `count_tokens` pace.
#[tokio::test]
async fn calls_refused_for_allowance_hold_no_slot_and_spend_no_pace() {
    let (upstream_url, seen) = fake_anthropic().await;
    let mut session = test_agent_session(AgentSessionId::new());
    session.harness = "macrod".into();
    let (app, _session, _usage) = gateway_admitting(
        &upstream_url,
        Some(COMPUTER),
        session,
        Arc::new(AllowanceExhausted),
    )
    .await;

    let refusals = (0..=limits::MAX_CALLS_IN_FLIGHT)
        .map(|_| streamed())
        .chain((0..=limits::COUNT_TOKENS_BURST).map(|_| counted()));
    for request in refusals {
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
    assert!(seen.lock().unwrap().is_empty());
}

/// A wake sends its trace context with each model request, so the
/// gateway's span joins the wake's trace; the header goes no further.
#[tokio::test]
async fn a_request_with_trace_context_is_spanned_in_that_trace_and_not_forwarded() {
    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let crate::test_spans::ExportedSpans { exporter, provider } =
        crate::test_spans::exported_spans();
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, _session, _usage) = gateway(&upstream_url).await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages/count_tokens")
                .header("authorization", "Bearer session-secret")
                .header(
                    "traceparent",
                    "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
                )
                .body(Body::from(r#"{"model":"claude-opus-5-5","messages":[]}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert!(seen.lock().unwrap()[0].headers.get("traceparent").is_none());
    provider.force_flush().unwrap();
    // Other tests' spans land in this exporter too: this one is found by its trace.
    let spans = exporter.get_finished_spans().unwrap();
    let span = spans
        .iter()
        .find(|span| {
            span.name == "anthropic_gateway.count_tokens"
                && span.span_context.trace_id().to_string() == "4bf92f3577b34da6a3ce929d0e0e4736"
        })
        .expect("the gateway's span is in the caller's trace");
    assert_eq!(span.parent_span_id.to_string(), "00f067aa0ba902b7");
}

#[tokio::test]
async fn a_model_off_the_allowlist_is_refused_before_anthropic_is_called() {
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, _session, usage) = gateway(&upstream_url).await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("authorization", "Bearer session-secret")
                .body(Body::from(
                    r#"{"model":"claude-opus-4-6","max_tokens":16,"messages":[]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "type": "error",
            "error": {
                "type": "invalid_request_error",
                "message": "model `claude-opus-4-6` is not available on Macro credits; use one of: claude-opus-4-8, claude-sonnet-4-6, claude-opus-5-5, claude-opus-5, claude-sonnet-5-5, claude-sonnet-5, claude-haiku-4-5-20251001, claude-haiku-4-5, claude-fable-5-1",
            },
        })
    );
    assert!(seen.lock().unwrap().is_empty());
    assert!(usage.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_retired_model_is_refused_with_its_replacement() {
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, _session, usage) = gateway(&upstream_url).await;

    for (model, message) in [
        (
            "claude-sonnet-4-5",
            "model `claude-sonnet-4-5` is retired; use `claude-sonnet-5-5`",
        ),
        (
            "claude-3-opus-20240229",
            "model `claude-3-opus-20240229` is retired; use `claude-opus-5-5`",
        ),
    ] {
        let response = app
            .clone()
            .oneshot(
                HttpRequest::post("/anthropic/v1/messages")
                    .header("authorization", "Bearer session-secret")
                    .body(Body::from(format!(
                        r#"{{"model":"{model}","max_tokens":16,"messages":[]}}"#
                    )))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{model}");
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "type": "error",
                "error": { "type": "invalid_request_error", "message": message },
            })
        );
    }
    assert!(seen.lock().unwrap().is_empty());
    assert!(usage.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unknown_token_is_refused() {
    let (upstream_url, seen) = fake_anthropic().await;
    let (app, _session, _usage) = gateway(&upstream_url).await;

    let response = app
        .oneshot(
            HttpRequest::post("/anthropic/v1/messages")
                .header("authorization", "Bearer not-a-session")
                .body(Body::from(r#"{"model":"claude-sonnet-5","messages":[]}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(body["error"]["type"], "authentication_error");
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn bundled_claude_models_reach_upstream_and_keep_their_billing_model() {
    for model in ["claude-opus-4-8", "claude-sonnet-4-6"] {
        let (upstream_url, seen) = fake_anthropic().await;
        let (app, _, usage) = gateway(&upstream_url).await;
        let body = serde_json::json!({"model": model, "max_tokens": 16, "messages": [{"role": "user", "content": "hi"}]}).to_string();
        let response = app
            .oneshot(
                HttpRequest::post("/anthropic/v1/messages")
                    .header("authorization", "Bearer session-secret")
                    .header("content-type", "application/json")
                    .body(Body::from(body.clone()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let requests = seen.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].body, body);
        let events = usage.0.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].model, model);
    }
}

mod brain_route {
    use super::*;
    use crate::anthropic_gateway::brain::{
        BrainAuthenticator, BrainCaller, BrainLookup, BrainRollout,
    };
    use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
    use {
        feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
        feature_flags_core::fake::FakeFeatureFlags,
    };

    const AGENT: &str = "macro|sam-rivera-abc123@agents.macro.invalid";
    const CREATOR: &str = STAFF;
    const TEAM: uuid::Uuid = uuid::Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);

    /// Knows exactly one agent key.
    struct OneAgent;

    impl BrainAuthenticator for OneAgent {
        fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
            Box::pin(async move {
                Ok((key == "mak_agent").then(|| BrainCaller {
                    user_id: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
                    team_id: TEAM,
                    payer: MacroUserIdStr::parse_from_str(CREATOR)
                        .unwrap()
                        .into_owned(),
                }))
            })
        }
    }

    /// Every stamp the gateway made.
    #[derive(Default)]
    struct Stamps(Mutex<Vec<teammate_billing_core::models::WakeStamp>>);

    impl crate::teammates::WakeStamper for Stamps {
        fn stamp(
            &self,
            stamp: teammate_billing_core::models::WakeStamp,
        ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
            self.0.lock().unwrap().push(stamp);
            Box::pin(async {})
        }
    }

    /// The brain route on `authenticator`, stamping on `wakes`.
    fn brains_with(
        authenticator: Arc<dyn BrainAuthenticator>,
        rollout: BrainRollout,
        wakes: Arc<Stamps>,
        tasks: &tokio_util::task::TaskTracker,
    ) -> AnthropicBrains {
        AnthropicBrains {
            authenticator,
            rollout,
            wakes,
            tasks: tasks.clone(),
            credit_pauses: Arc::new(crate::teammates::RecordedPauses::default()),
        }
    }

    #[tokio::test]
    async fn a_teammate_whose_payer_is_out_of_credits_is_paused_and_told_by_code() {
        let (upstream_url, seen) = fake_anthropic().await;
        let pauses = Arc::new(crate::teammates::RecordedPauses::default());
        let state = GatewayState::new(
            Arc::new(InMemoryAgentSessionRepo::new()),
            FixedComputer(None),
            Arc::new(AllowanceExhausted),
            Arc::new(RecordingUsage::default()),
            &upstream_url,
            "upstream-key",
        )
        .unwrap()
        .with_brains(AnthropicBrains {
            credit_pauses: pauses.clone(),
            ..brains_with(
                Arc::new(OneAgent),
                rollout_for_creator(true),
                Arc::default(),
                &tokio_util::task::TaskTracker::new(),
            )
        });
        let response = router(state)
            .oneshot(brain_request("mak_agent"))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(response.headers()["x-macro-refusal"], "out_of_ai_credits");
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(body["error"]["type"], "permission_error");
        // The refusal contract the teammate runtime reads.
        let contract: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../crates/ai/teammates/brain_gateway/contract/refusals.json"
        ))
        .unwrap();
        assert_eq!(body, contract["outOfAiCredits"]["bodies"]["anthropic"]);
        assert!(seen.lock().unwrap().is_empty());
        assert_eq!(
            *pauses.0.lock().unwrap(),
            vec![(
                AGENT.to_string(),
                CREATOR.to_string(),
                ai_billing_core::DenyReason::AllowanceExhausted
            )]
        );
    }

    /// Agent teammates on or off for [`CREATOR`], who invited [`AGENT`], and
    /// the other way round for the agent's own account.
    fn rollout_for_creator(on: bool) -> BrainRollout {
        let agent = MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned();
        let creator = MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned();
        let mut creators = agent_credentials::FakeAgentCreators::default();
        creators.set(agent.clone(), creator.clone());
        let mut flags = FakeFeatureFlags::default();
        flags.set(
            creator,
            Ok(FlagSnapshot::new([(
                agent_credentials::AGENT_TEAMMATES_FLAG.into(),
                FlagValue::Boolean(on),
            )])),
        );
        flags.set(
            agent,
            Ok(FlagSnapshot::new([(
                agent_credentials::AGENT_TEAMMATES_FLAG.into(),
                FlagValue::Boolean(!on),
            )])),
        );
        BrainRollout::new(creators, flags)
    }

    async fn brain_gateway(
        upstream_url: &str,
        brains: Option<Arc<dyn BrainAuthenticator>>,
    ) -> (Router, Arc<RecordingUsage>) {
        brain_gateway_with(upstream_url, brains, rollout_for_creator(true)).await
    }

    async fn brain_gateway_with(
        upstream_url: &str,
        brains: Option<Arc<dyn BrainAuthenticator>>,
        rollout: BrainRollout,
    ) -> (Router, Arc<RecordingUsage>) {
        let usage = Arc::new(RecordingUsage::default());
        let mut state = GatewayState::new(
            Arc::new(InMemoryAgentSessionRepo::new()),
            FixedComputer(None),
            Arc::new(DisabledAiAdmissionService),
            usage.clone(),
            upstream_url,
            "upstream-key",
        )
        .unwrap();
        if let Some(brains) = brains {
            state = state.with_brains(brains_with(
                brains,
                rollout,
                Arc::default(),
                &tokio_util::task::TaskTracker::new(),
            ));
        }
        (router(state), usage)
    }

    fn brain_request(key: &str) -> HttpRequest<Body> {
        HttpRequest::post("/brain/anthropic/v1/messages")
            .header("authorization", format!("Bearer {key}"))
            .header("anthropic-version", "2023-06-01")
            .body(Body::from(
                r#"{"model":"claude-haiku-4-5-20251001","max_tokens":16,"messages":[]}"#,
            ))
            .unwrap()
    }

    /// A person's own sessions and the teammates they pay for draw on one
    /// budget of calls in flight, and the brain route is held to it.
    #[tokio::test]
    async fn a_payers_sessions_and_teammates_share_one_cap_in_flight() {
        let (stage, staged) = tokio::sync::watch::channel(0);
        let (upstream_url, reached) = held_anthropic(staged).await;
        let session = sandboxed_coder_session(CREATOR);
        let (state, _usage) = gateway_state(
            &upstream_url,
            None,
            &session,
            Arc::new(DisabledAiAdmissionService),
        )
        .await;
        let app = router(state.with_brains(brains_with(
            Arc::new(OneAgent),
            rollout_for_creator(true),
            Arc::default(),
            &tokio_util::task::TaskTracker::new(),
        )));
        let own = || {
            HttpRequest::post("/anthropic/v1/messages")
                .header("x-api-key", "session-secret")
                .body(Body::from(
                    r#"{"model":"claude-haiku-4-5","max_tokens":16,"stream":true,"messages":[]}"#,
                ))
                .unwrap()
        };
        let teammates = || {
            HttpRequest::post("/brain/anthropic/v1/messages")
                .header("authorization", "Bearer mak_agent")
                .header("anthropic-version", "2023-06-01")
                .body(Body::from(
                    r#"{"model":"claude-haiku-4-5-20251001","max_tokens":16,"stream":true,"messages":[]}"#,
                ))
                .unwrap()
        };

        let half = limits::MAX_CALLS_IN_FLIGHT / 2;
        let mut running = Vec::new();
        for request in (0..half).flat_map(|_| [own(), teammates()]) {
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            running.push(response);
        }
        for request in [teammates(), own()] {
            let response = app.clone().oneshot(request).await.unwrap();
            assert_rate_limited(response, limits::IN_FLIGHT_RETRY_AFTER.as_secs()).await;
        }
        assert_eq!(
            reached.load(std::sync::atomic::Ordering::SeqCst),
            usize::from(limits::MAX_CALLS_IN_FLIGHT)
        );

        stage.send(FINISHED).unwrap();
        for response in running {
            to_bytes(response.into_body(), usize::MAX).await.unwrap();
        }
    }

    #[tokio::test]
    async fn an_agents_brain_calls_with_its_key_and_its_usage_is_its_creators_kept_per_agent() {
        let (upstream_url, seen) = fake_anthropic().await;
        let (app, usage) = brain_gateway(&upstream_url, Some(Arc::new(OneAgent))).await;

        let response = app.oneshot(brain_request("mak_agent")).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].path, "/v1/messages");
        assert_eq!(seen[0].headers["x-api-key"], "upstream-key");
        assert!(seen[0].headers.get("authorization").is_none());
        let events = usage.0.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].user.as_ref(), CREATOR);
        assert_eq!(
            events[0].agent_user_id.as_ref().map(|agent| agent.as_ref()),
            Some(AGENT)
        );
        assert_eq!(events[0].entity, None);
    }

    #[tokio::test]
    async fn a_brain_message_is_stamped_on_its_wake_at_its_start_and_its_answers_end() {
        let (upstream_url, _) = fake_anthropic().await;
        let stamps = Arc::new(Stamps::default());
        let tasks = tokio_util::task::TaskTracker::new();
        let state = GatewayState::new(
            Arc::new(InMemoryAgentSessionRepo::new()),
            FixedComputer(None),
            Arc::new(DisabledAiAdmissionService),
            Arc::new(RecordingUsage::default()),
            &upstream_url,
            "upstream-key",
        )
        .unwrap()
        .with_brains(brains_with(
            Arc::new(OneAgent),
            rollout_for_creator(true),
            Arc::clone(&stamps),
            &tasks,
        ));
        let app = router(state);
        let wake = uuid::Uuid::now_v7();
        let mut named = brain_request("mak_agent");
        named.headers_mut().insert(
            agent_wake::WAKE_HEADER,
            HeaderValue::from_str(&wake.to_string()).unwrap(),
        );
        let response = app.clone().oneshot(named).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        to_bytes(response.into_body(), usize::MAX).await.unwrap();
        tasks.close();
        tasks.wait().await;
        let seen: Vec<_> = stamps.0.lock().unwrap().iter().map(|s| s.wake.0).collect();
        assert_eq!(seen, vec![wake, wake]);

        // No header: on no wake, not stamped. A header naming no wake: refused.
        let response = app
            .clone()
            .oneshot(brain_request("mak_agent"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let mut bad = brain_request("mak_agent");
        bad.headers_mut().insert(
            agent_wake::WAKE_HEADER,
            HeaderValue::from_static("not-a-wake"),
        );
        let response = app.oneshot(bad).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(stamps.0.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn with_agent_teammates_off_for_its_creator_an_agents_brain_is_refused() {
        let (upstream_url, seen) = fake_anthropic().await;
        let (app, usage) = brain_gateway_with(
            &upstream_url,
            Some(Arc::new(OneAgent)),
            rollout_for_creator(false),
        )
        .await;

        let response = app.oneshot(brain_request("mak_agent")).await.unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(seen.lock().unwrap().is_empty());
        assert!(usage.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn without_a_flag_provider_the_brain_is_refused() {
        let (upstream_url, seen) = fake_anthropic().await;
        let (app, _) = brain_gateway_with(
            &upstream_url,
            Some(Arc::new(OneAgent)),
            BrainRollout::default(),
        )
        .await;

        let response = app.oneshot(brain_request("mak_agent")).await.unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_key_that_is_not_an_agents_is_refused() {
        let (upstream_url, seen) = fake_anthropic().await;
        let (app, _) = brain_gateway(&upstream_url, Some(Arc::new(OneAgent))).await;

        let response = app
            .oneshot(brain_request("mak_someone_else"))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn without_brains_configured_the_brain_route_is_unavailable() {
        let (upstream_url, seen) = fake_anthropic().await;
        let (app, _) = brain_gateway(&upstream_url, None).await;

        let response = app.oneshot(brain_request("mak_agent")).await.unwrap();

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_session_token_does_not_open_the_brain_route() {
        let (upstream_url, seen) = fake_anthropic().await;
        let (app, _session, _) = gateway(&upstream_url).await;

        let response = app.oneshot(brain_request("session-secret")).await.unwrap();

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(seen.lock().unwrap().is_empty());
    }

    /// Answers every request with `status`, recording the bodies.
    async fn upstream_answering(status: StatusCode) -> (String, Arc<Mutex<Vec<String>>>) {
        upstream_answering_with(status, "application/json", UPSTREAM_JSON).await
    }

    /// Answers every request with `status` and `body` of `content_type`,
    /// recording the bodies.
    async fn upstream_answering_with(
        status: StatusCode,
        content_type: &'static str,
        answer: &'static str,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = seen.clone();
        let app = Router::new().fallback(move |request: Request| {
            let recorded = recorded.clone();
            async move {
                let body = to_bytes(request.into_body(), usize::MAX).await.unwrap();
                recorded
                    .lock()
                    .unwrap()
                    .push(String::from_utf8(body.to_vec()).unwrap());
                let mut response = Response::new(Body::from(answer));
                *response.status_mut() = status;
                response
                    .headers_mut()
                    .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
                response
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("http://{address}"), seen)
    }

    /// The agent's computer was driven and handed back: a notice waits.
    async fn handed_back(screens: &crate::computers::screen::Screens) {
        use {
            computer_screen_core::models::Mode, computer_screen_core::models::ScreenGrant,
            computer_screen_core::models::Surface, computer_screen_core::models::Transport,
        };
        let grant = ScreenGrant {
            harness_id: harness_id::HarnessId::TEST_A,
            computer_id: COMPUTER,
            agent_user_id: Some(MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned()),
            user_id: MacroUserIdStr::parse_from_str(CREATOR)
                .unwrap()
                .into_owned(),
            transport: Transport::Vnc,
            surface: Surface::Desktop,
            mode: Mode::Drive,
        };
        let session = screens.open_session(&grant).await.unwrap();
        screens.take_over(&grant, session).await.unwrap();
        screens
            .hand_back(
                COMPUTER,
                grant.user_id.clone(),
                Some("signed you in".to_owned()),
                None,
            )
            .await
            .unwrap();
    }

    /// A request of the agent's main loop: marked, and offering a tool.
    fn brain_message(key: &str) -> HttpRequest<Body> {
        HttpRequest::post("/brain/anthropic/v1/messages")
            .header("authorization", format!("Bearer {key}"))
            .header("anthropic-version", "2023-06-01")
            .header("x-macro-agent-loop", "main")
            .body(Body::from(
                r#"{"model":"claude-haiku-4-5-20251001","max_tokens":16,"tools":[{"name":"Bash","input_schema":{"type":"object"}}],"messages":[{"role":"user","content":"go on"}]}"#,
            ))
            .unwrap()
    }

    /// A side query: the runtime asking a person, or Claude Code's own
    /// tool-less side call in the main loop's process.
    fn side_message(key: &str, marked: bool) -> HttpRequest<Body> {
        let request = HttpRequest::post("/brain/anthropic/v1/messages")
            .header("authorization", format!("Bearer {key}"))
            .header("anthropic-version", "2023-06-01");
        let request = if marked {
            request.header("x-macro-agent-loop", "main")
        } else {
            request
        };
        let body = if marked {
            r#"{"model":"claude-haiku-4-5-20251001","max_tokens":16,"messages":[{"role":"user","content":"title this"}]}"#
        } else {
            r#"{"model":"claude-haiku-4-5-20251001","max_tokens":16,"tools":[{"name":"Ask","input_schema":{"type":"object"}}],"messages":[{"role":"user","content":"ask"}]}"#
        };
        request.body(Body::from(body)).unwrap()
    }

    /// How many notices wait for the agent, without keeping them claimed.
    async fn waiting(
        screens: &crate::computers::screen::Screens,
        agent: &MacroUserIdStr<'_>,
    ) -> usize {
        let claimed = screens.claim_notices(agent).await.unwrap();
        let claims: Vec<_> = claimed.iter().map(|pending| pending.claim).collect();
        screens.notices_returned(&claims).await.unwrap();
        claimed.len()
    }

    async fn gateway_with_screens(
        upstream_url: &str,
        screens: Arc<crate::computers::screen::Screens>,
    ) -> Router {
        let state = GatewayState::new(
            Arc::new(InMemoryAgentSessionRepo::new()),
            FixedComputer(None),
            Arc::new(DisabledAiAdmissionService),
            Arc::new(RecordingUsage::default()),
            upstream_url,
            "upstream-key",
        )
        .unwrap()
        .with_brains(brains_with(
            Arc::new(OneAgent),
            rollout_for_creator(true),
            Arc::default(),
            &tokio_util::task::TaskTracker::new(),
        ))
        .with_screen_notices(screens);
        router(state)
    }

    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn a_screen_notice_counts_as_delivered_only_when_the_model_accepted_it(
        pool: sqlx::PgPool,
    ) {
        let screens = crate::computers::screen::test_screens(pool).await;
        handed_back(&screens).await;
        let agent = MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned();
        let pending = waiting(&screens, &agent).await;
        assert_eq!(pending, 2);

        // Upstream refuses the request that carried them: they wait.
        let (refusing, refused_bodies) = upstream_answering(StatusCode::SERVICE_UNAVAILABLE).await;
        let response = gateway_with_screens(&refusing, Arc::clone(&screens))
            .await
            .oneshot(brain_message("mak_agent"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(refused_bodies.lock().unwrap()[0].contains("macro-runtime-notice"));
        assert_eq!(waiting(&screens, &agent).await, pending);

        // The next request is accepted: they are delivered.
        let (accepting, accepted_bodies) = upstream_answering(StatusCode::OK).await;
        let response = gateway_with_screens(&accepting, Arc::clone(&screens))
            .await
            .oneshot(brain_message("mak_agent"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(accepted_bodies.lock().unwrap()[0].contains("signed you in"));
        assert_eq!(waiting(&screens, &agent).await, 0);
    }

    /// A stream that answers 200 and then fails, as an overloaded model
    /// does, never delivered the notices it carried; one that stops does.
    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn a_screen_notice_waits_when_the_stream_ends_in_an_error(pool: sqlx::PgPool) {
        const OVERLOADED: &str = "event: message_start\n\
data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-haiku-4-5-20251001\",\"content\":[],\"usage\":{\"input_tokens\":25,\"output_tokens\":1}}}\n\
\n\
event: error\n\
data: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\
\n";
        let screens = crate::computers::screen::test_screens(pool).await;
        handed_back(&screens).await;
        let agent = MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned();

        let (overloaded, bodies) =
            upstream_answering_with(StatusCode::OK, "text/event-stream", OVERLOADED).await;
        let response = gateway_with_screens(&overloaded, Arc::clone(&screens))
            .await
            .oneshot(brain_message("mak_agent"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(bodies.lock().unwrap()[0].contains("macro-runtime-notice"));
        assert_eq!(waiting(&screens, &agent).await, 2);

        let (finishing, _) =
            upstream_answering_with(StatusCode::OK, "text/event-stream", UPSTREAM_SSE).await;
        let response = gateway_with_screens(&finishing, Arc::clone(&screens))
            .await
            .oneshot(brain_message("mak_agent"))
            .await
            .unwrap();
        to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(waiting(&screens, &agent).await, 0);
    }

    /// A caller that hangs up never had the answer, even when upstream
    /// finished it: the notices wait for its next request, whether it hung
    /// up mid-stream or with the rest of the answer still buffered.
    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn a_screen_notice_waits_when_the_caller_hangs_up(pool: sqlx::PgPool) {
        let screens = crate::computers::screen::test_screens(pool).await;
        handed_back(&screens).await;
        let agent = MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned();
        let finished_answer = || -> UpstreamChunks {
            Box::pin(futures::stream::iter([Ok(axum::body::Bytes::from_static(
                UPSTREAM_SSE.as_bytes(),
            ))]))
        };

        // Gone before the first chunk.
        let claims = screens
            .claim_notices(&agent)
            .await
            .unwrap()
            .iter()
            .map(|pending| pending.claim)
            .collect();
        let (watch, _tail) = NoticeWatch::new(CarriedNotices {
            screens: Arc::clone(&screens),
            claims,
        });
        let (caller, chunks) = tokio::sync::mpsc::channel(STREAM_BUFFER_CHUNKS);
        drop(chunks);
        pump(
            finished_answer(),
            {
                let (mut meter, mut parser) = (None, SseUsage::default());
                move |chunk: &reqwest::Result<axum::body::Bytes>| {
                    observe(&mut meter, &mut parser, chunk)
                }
            },
            Some(watch),
            caller,
        )
        .await;
        assert_eq!(waiting(&screens, &agent).await, 2);

        // Gone with the whole answer still buffered, unread.
        let claims = screens
            .claim_notices(&agent)
            .await
            .unwrap()
            .iter()
            .map(|pending| pending.claim)
            .collect();
        let (watch, tail) = NoticeWatch::new(CarriedNotices {
            screens: Arc::clone(&screens),
            claims,
        });
        let (caller, chunks) = tokio::sync::mpsc::channel(STREAM_BUFFER_CHUNKS);
        let pumped = tokio::spawn(pump(
            finished_answer(),
            {
                let (mut meter, mut parser) = (None, SseUsage::default());
                move |chunk: &reqwest::Result<axum::body::Bytes>| {
                    observe(&mut meter, &mut parser, chunk)
                }
            },
            Some(watch),
            caller,
        ));
        drop((chunks, tail));
        pumped.await.unwrap();
        assert_eq!(waiting(&screens, &agent).await, 2);
    }

    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn side_queries_never_take_the_main_loops_notices(pool: sqlx::PgPool) {
        let screens = crate::computers::screen::test_screens(pool).await;
        handed_back(&screens).await;
        let agent = MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned();
        let (accepting, bodies) = upstream_answering(StatusCode::OK).await;

        for marked in [false, true] {
            let response = gateway_with_screens(&accepting, Arc::clone(&screens))
                .await
                .oneshot(side_message("mak_agent", marked))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }

        assert!(
            bodies
                .lock()
                .unwrap()
                .iter()
                .all(|body| !body.contains("macro-runtime-notice"))
        );
        assert_eq!(waiting(&screens, &agent).await, 2);
    }
}
