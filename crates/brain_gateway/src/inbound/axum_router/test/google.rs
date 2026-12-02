//! The Gemini route, and the spending cap on both routes.

use super::*;

struct GeminiRig {
    router: Router,
    seen: Arc<Mutex<Vec<SeenGemini>>>,
    usage: tokio::sync::mpsc::UnboundedReceiver<UsageEvent>,
    settled: tokio::sync::mpsc::UnboundedReceiver<(bool, Vec<u32>)>,
}

async fn gemini_rig(gemini_4_key: Option<&str>, pending: Vec<u32>) -> GeminiRig {
    capped_gemini_rig(gemini_4_key, pending, Arc::new(OpenCap)).await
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
        cap,
        tokio_util::task::TaskTracker::new(),
    );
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
struct ReachedCap {
    finishing: uuid::Uuid,
    asked: Mutex<Vec<Option<uuid::Uuid>>>,
}

impl ReachedCap {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            finishing: uuid::Uuid::now_v7(),
            asked: Mutex::default(),
        })
    }
}

impl SpendingCap for ReachedCap {
    fn check<'a>(
        &'a self,
        call: CapCall<'a>,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), CapRefusal>> + Send + 'a>> {
        assert_eq!(*call.agent, agent());
        let wake = call.wake.map(|wake| wake.0);
        self.asked.lock().unwrap().push(wake);
        let finishing = wake == Some(self.finishing);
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
    let cap = ReachedCap::new();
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
                .header(WAKE_HEADER, cap.finishing.to_string())
                .body(Body::from(streaming_body().to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(finishing.status(), StatusCode::OK);
    assert_eq!(rig.seen.lock().unwrap().len(), 1);
    assert_eq!(*cap.asked.lock().unwrap(), vec![None, Some(cap.finishing)]);
}

#[tokio::test]
async fn at_the_spending_limit_a_gemini_call_is_refused_unless_its_wake_is_finishing() {
    let cap = ReachedCap::new();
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
                .header(WAKE_HEADER, cap.finishing.to_string())
                .body(Body::from(gemini_body().to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(finishing.status(), StatusCode::OK);
    assert_eq!(rig.seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_call_naming_no_wake_is_on_none_and_a_header_naming_no_wake_is_refused() {
    let cap = ReachedCap::new();
    let rig = capped_rig(Answer::Normal, None, Vec::new(), cap.clone()).await;
    // The invocation is the journal's run, never a wake.
    let _ = rig
        .router
        .clone()
        .oneshot(main_loop_request(streaming_body()))
        .await
        .unwrap();
    assert_eq!(*cap.asked.lock().unwrap(), vec![None]);

    let bad = rig
        .router
        .clone()
        .oneshot(
            post()
                .header(WAKE_HEADER, uuid::Uuid::new_v4().to_string())
                .body(Body::from(streaming_body().to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _) = error_of(bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(cap.asked.lock().unwrap().len(), 1);
    assert!(rig.seen.lock().unwrap().is_empty());
}
