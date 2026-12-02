//! `/brain/anthropic`: agent teammates' brains, their wakes and the cap.

use super::*;
use crate::anthropic_gateway::brain::{BrainAuthenticator, BrainCaller, BrainLookup, BrainRollout};
use feature_flags::{FlagSnapshot, FlagValue, outbound::fake::FakeFeatureFlags};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

const AGENT: &str = "macro|sam-rivera-abc123@agents.macro.invalid";
const CREATOR: &str = "macro|admin@macro.com";
const TEAM: uuid::Uuid = uuid::Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);

/// Knows exactly one agent key.
struct OneAgent;

impl BrainAuthenticator for OneAgent {
    fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
        Box::pin(async move {
            Ok((key == "mak_agent").then(|| BrainCaller {
                user_id: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
                team_id: TEAM,
            }))
        })
    }
}

/// Every stamp the gateway made.
#[derive(Default)]
struct Stamps(Mutex<Vec<teammate_billing::domain::models::WakeStamp>>);

impl crate::teammates::WakeStamper for Stamps {
    fn stamp(
        &self,
        stamp: teammate_billing::domain::models::WakeStamp,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        self.0.lock().unwrap().push(stamp);
        Box::pin(async {})
    }
}

use crate::teammates::test_caps::FixedCap as Cap;

/// The brain route on `authenticator`, stamping answers' ends on `wakes`
/// and checking `cap`.
fn brains_with(
    authenticator: Arc<dyn BrainAuthenticator>,
    rollout: BrainRollout,
    wakes: Arc<Stamps>,
    cap: Arc<Cap>,
    tasks: &tokio_util::task::TaskTracker,
) -> AnthropicBrains {
    AnthropicBrains {
        authenticator,
        rollout,
        wakes,
        cap,
        tasks: tasks.clone(),
    }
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

#[tokio::test]
async fn at_the_spending_limit_an_anthropic_call_is_refused_unless_its_wake_is_finishing() {
    let (upstream_url, seen) = fake_anthropic().await;
    let finishing = uuid::Uuid::now_v7();
    let cap = Arc::new(Cap {
        reached: true,
        finishing: Some(finishing),
        asked: Mutex::default(),
    });
    let usage = Arc::new(RecordingUsage::default());
    let state = GatewayState::new(
        Arc::new(InMemoryAgentSessionRepo::new()),
        FixedComputer(None),
        Arc::new(DisabledAiAdmissionService),
        usage,
        &upstream_url,
        "upstream-key",
    )
    .unwrap()
    .with_brains(brains_with(
        Arc::new(OneAgent),
        rollout_for_creator(true),
        Arc::default(),
        Arc::clone(&cap),
        &tokio_util::task::TaskTracker::new(),
    ));
    let app = router(state);

    let refused = app
        .clone()
        .oneshot(brain_request("mak_agent"))
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(seen.lock().unwrap().is_empty());

    let mut finishing_request = brain_request("mak_agent");
    finishing_request.headers_mut().insert(
        "x-macro-agent-session-id",
        finishing.to_string().parse().unwrap(),
    );
    let passed = app.oneshot(finishing_request).await.unwrap();
    assert_eq!(passed.status(), StatusCode::OK);
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert_eq!(*cap.asked.lock().unwrap(), vec![None, Some(finishing)]);
}

#[tokio::test]
async fn an_agents_brain_calls_with_its_key_and_its_usage_counts_against_the_agent() {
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
    assert_eq!(events[0].user.as_ref(), AGENT);
    assert_eq!(events[0].entity, None);
}

#[tokio::test]
async fn a_brain_message_is_capped_on_its_wake_and_its_answers_end_is_stamped() {
    let (upstream_url, _) = fake_anthropic().await;
    let stamps = Arc::new(Stamps::default());
    let cap = Arc::new(Cap::default());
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
        Arc::clone(&cap),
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
    assert_eq!(seen, vec![wake]);
    assert_eq!(*cap.asked.lock().unwrap(), vec![Some(wake)]);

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
    assert_eq!(stamps.0.lock().unwrap().len(), 1);
    assert_eq!(*cap.asked.lock().unwrap(), vec![Some(wake), None]);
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
    use computer_screen::domain::models::{Mode, ScreenGrant, Surface, Transport};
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
async fn waiting(screens: &crate::computers::screen::Screens, agent: &MacroUserIdStr<'_>) -> usize {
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
        Arc::default(),
        &tokio_util::task::TaskTracker::new(),
    ))
    .with_screen_notices(screens);
    router(state)
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_screen_notice_counts_as_delivered_only_when_the_model_accepted_it(pool: sqlx::PgPool) {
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
