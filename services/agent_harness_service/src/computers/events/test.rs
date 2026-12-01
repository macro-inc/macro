use axum::body::{Body, to_bytes};
use axum::http::Request;
use computer_id::ComputerId;
use computer_screen::domain::models::{
    HandBackReason, Mode, ScreenGrant, Surface, TakeOver, Transport,
};
use feature_flags::{FlagSnapshot, FlagValue, outbound::fake::FakeFeatureFlags};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use tower::ServiceExt as _;

use super::*;
use crate::anthropic_gateway::brain::BrainLookup;

const AGENT: &str = "macro|sam-rivera-abc123@agents.macro.invalid";
const CREATOR: &str = "macro|admin@macro.com";
const TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);
const COMPUTER: ComputerId =
    ComputerId::new_from_uuid(uuid::uuid!("0198f1a4-7b1c-7000-8000-000000000001"));

/// Knows exactly one agent key.
struct OneAgent;

impl BrainAuthenticator for OneAgent {
    fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
        Box::pin(async move {
            Ok((key == "mak_agent").then(|| BrainCaller {
                user_id: agent(),
                team_id: TEAM,
            }))
        })
    }
}

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned()
}

/// Agent teammates on or off for [`CREATOR`], who invited [`AGENT`].
fn rollout(on: bool) -> BrainRollout {
    let creator = MacroUserIdStr::parse_from_str(CREATOR)
        .unwrap()
        .into_owned();
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(agent(), creator.clone());
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        creator,
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(on),
        )])),
    );
    BrainRollout::new(creators, flags)
}

fn grant() -> ScreenGrant {
    ScreenGrant {
        harness_id: harness_id::HarnessId::TEST_A,
        computer_id: COMPUTER,
        agent_user_id: Some(agent()),
        user_id: MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
        transport: Transport::Vnc,
        surface: Surface::Desktop,
        mode: Mode::Drive,
    }
}

fn app(screens: Arc<Screens>, on: bool, shutdown: CancellationToken) -> Router {
    router(ComputerEvents::new(
        Arc::new(OneAgent),
        rollout(on),
        screens,
        shutdown,
    ))
}

fn poll_request(key: &str, query: &str) -> Request<Body> {
    Request::get(format!("/brain/computer/events{query}"))
        .header("authorization", format!("Bearer {key}"))
        .body(Body::empty())
        .unwrap()
}

fn ack_request(key: &str, body: &str) -> Request<Body> {
    Request::post("/brain/computer/events/ack")
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

async fn json(response: Response) -> serde_json::Value {
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

/// A person took over the agent's computer and handed it back with a note.
async fn handed_back(screens: &Screens) {
    let session = screens.open_session(&grant()).await.unwrap();
    assert!(matches!(
        screens.take_over(&grant(), session).await.unwrap(),
        TakeOver::Taken(_)
    ));
    screens
        .hand_back(
            COMPUTER,
            grant().user_id,
            Some("signed you in".to_owned()),
            None,
            Some(HandBackReason::HandBack),
        )
        .await
        .unwrap();
}

#[test]
fn an_ack_names_at_most_a_hundred_uuids() {
    let id = Uuid::from_u128(1);
    assert_eq!(
        parse_ack(format!(r#"{{"ids":["{id}","{id}"]}}"#).as_bytes()),
        Some(vec![id])
    );
    assert_eq!(parse_ack(br#"{"ids":[]}"#), Some(Vec::new()));
    assert_eq!(parse_ack(br#"{"ids":["not-a-uuid"]}"#), None);
    assert_eq!(parse_ack(br#"{"ids":[],"more":1}"#), None);
    assert_eq!(parse_ack(br#"["x"]"#), None);
    let many: Vec<String> = (0..=MAX_ACK_IDS as u128)
        .map(|n| format!("\"{}\"", Uuid::from_u128(n)))
        .collect();
    assert_eq!(
        parse_ack(format!(r#"{{"ids":[{}]}}"#, many.join(",")).as_bytes()),
        None
    );
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_poll_hands_over_the_notices_once_and_an_ack_deletes_them(pool: sqlx::PgPool) {
    let screens = crate::computers::screen::test_screens(pool).await;
    handed_back(&screens).await;
    let app = app(Arc::clone(&screens), true, CancellationToken::new());

    let response = app
        .clone()
        .oneshot(poll_request("mak_agent", "?wait_ms=0"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json(response).await;
    let events = body["events"].as_array().unwrap();
    assert_eq!(body.as_object().unwrap().len(), 1);
    assert_eq!(events.len(), 2);
    for event in events {
        // No trace was recording when they were written: no traceparent.
        assert_eq!(event.as_object().unwrap().len(), 2);
        Uuid::parse_str(event["id"].as_str().unwrap()).unwrap();
    }
    let take_over = &events[0]["event"];
    assert_eq!(take_over["name"], "computer.screen.takeOver");
    assert!(take_over["startedAt"].is_string());
    assert!(take_over.get("reason").is_none());
    let hand_back = &events[1]["event"];
    assert_eq!(hand_back["name"], "computer.screen.handBack");
    assert_eq!(hand_back["note"], "signed you in");
    assert_eq!(hand_back["reason"], "handBack");
    assert!(hand_back["endedAt"].is_string());
    assert_eq!(hand_back["startedAt"], take_over["startedAt"]);

    // Claimed: the next poll has none, until the claim runs out.
    let again = app
        .clone()
        .oneshot(poll_request("mak_agent", "?wait_ms=0"))
        .await
        .unwrap();
    assert_eq!(json(again).await, serde_json::json!({ "events": [] }));

    let ids: Vec<&str> = events
        .iter()
        .map(|event| event["id"].as_str().unwrap())
        .collect();
    let response = app
        .clone()
        .oneshot(ack_request(
            "mak_agent",
            &serde_json::json!({ "ids": ids }).to_string(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(screens.claim_notices(&agent()).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_waiting_poll_answers_the_take_over_and_is_never_held(pool: sqlx::PgPool) {
    let screens = crate::computers::screen::test_screens(pool).await;
    let app = app(Arc::clone(&screens), true, CancellationToken::new());

    let polling = tokio::spawn(
        app.clone()
            .oneshot(poll_request("mak_agent", "?wait_ms=30000")),
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    let session = screens.open_session(&grant()).await.unwrap();
    screens.take_over(&grant(), session).await.unwrap();

    // The person still drives: the poll answers anyway.
    // Under the poll's own 30 s wait: only the NOTIFY answers it in time.
    let response = tokio::time::timeout(Duration::from_secs(25), polling)
        .await
        .expect("the take-over wakes the poll")
        .unwrap()
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json(response).await;
    assert_eq!(
        body["events"][0]["event"]["name"],
        "computer.screen.takeOver"
    );
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_shutdown_answers_a_waiting_poll_at_once(pool: sqlx::PgPool) {
    let screens = crate::computers::screen::test_screens(pool).await;
    let shutdown = CancellationToken::new();
    let app = app(screens, true, shutdown.clone());

    let polling = tokio::spawn(app.oneshot(poll_request("mak_agent", "")));
    tokio::time::sleep(Duration::from_millis(100)).await;
    shutdown.cancel();

    let response = tokio::time::timeout(Duration::from_secs(5), polling)
        .await
        .expect("a shutdown ends the wait")
        .unwrap()
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await, serde_json::json!({ "events": [] }));
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn refusals(pool: sqlx::PgPool) {
    let screens = crate::computers::screen::test_screens(pool).await;
    handed_back(&screens).await;
    let on = app(Arc::clone(&screens), true, CancellationToken::new());
    let off = app(Arc::clone(&screens), false, CancellationToken::new());

    for (app, request, status) in [
        (
            &on,
            poll_request("mak_other", "?wait_ms=0"),
            StatusCode::UNAUTHORIZED,
        ),
        (
            &on,
            Request::get("/brain/computer/events")
                .body(Body::empty())
                .unwrap(),
            StatusCode::UNAUTHORIZED,
        ),
        (
            &off,
            poll_request("mak_agent", "?wait_ms=0"),
            StatusCode::FORBIDDEN,
        ),
        (
            &on,
            poll_request("mak_agent", "?wait_ms=30001"),
            StatusCode::BAD_REQUEST,
        ),
        (
            &on,
            poll_request("mak_agent", "?wait_ms=-1"),
            StatusCode::BAD_REQUEST,
        ),
        (
            &on,
            poll_request("mak_agent", "?wait_ms=soon"),
            StatusCode::BAD_REQUEST,
        ),
        (
            &on,
            ack_request("mak_other", r#"{"ids":[]}"#),
            StatusCode::UNAUTHORIZED,
        ),
        (
            &off,
            ack_request("mak_agent", r#"{"ids":[]}"#),
            StatusCode::FORBIDDEN,
        ),
        (
            &on,
            ack_request("mak_agent", r#"{"ids":"all"}"#),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), status);
    }

    // None of them took or deleted the notices.
    assert_eq!(screens.claim_notices(&agent()).await.unwrap().len(), 2);
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn an_agent_cannot_acknowledge_another_agents_notices(pool: sqlx::PgPool) {
    let screens = crate::computers::screen::test_screens(pool).await;
    handed_back(&screens).await;
    let theirs: Vec<Uuid> = {
        let claimed = screens.claim_notices(&agent()).await.unwrap();
        let claims: Vec<_> = claimed.iter().map(|pending| pending.claim).collect();
        screens.notices_returned(&claims).await.unwrap();
        claims.iter().map(|claim| claim.id).collect()
    };
    let other = MacroUserIdStr::parse_from_str("macro|other-agent@agents.macro.invalid")
        .unwrap()
        .into_owned();

    assert_eq!(
        screens.notices_acknowledged(&other, &theirs).await.unwrap(),
        0
    );
    assert_eq!(screens.claim_notices(&agent()).await.unwrap().len(), 2);
}
