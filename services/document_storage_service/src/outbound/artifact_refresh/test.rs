use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

const ROUTINE: Uuid = Uuid::from_u128(0x7001);
const KEY: &str = "internal-key";

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

async fn routines(server: &MockServer) -> DssOwnerRoutines {
    DssOwnerRoutines::new(
        &format!("{}/scheduled-action", server.uri()),
        KEY.to_owned(),
    )
    .unwrap()
}

fn routine_body(claimed: Option<DateTime<Utc>>, task: Value) -> Value {
    json!({
        "id": ROUTINE,
        "owner": "macro|ava@example.com",
        "name": "Sync charges",
        "enabled": true,
        "configuration_revision": 3,
        "claimed": claimed,
        "task": task,
        "trigger": { "type": "cron" },
    })
}

#[tokio::test]
async fn a_routine_is_read_as_its_owner_with_its_latest_run() {
    let server = MockServer::start().await;
    let earlier = Utc::now() - TimeDelta::hours(3);
    let latest = Utc::now() - TimeDelta::hours(1);
    Mock::given(method("GET"))
        .and(path(format!(
            "/scheduled-action/scheduled-actions/{ROUTINE}"
        )))
        .and(header(INTERNAL_API_KEY_HEADER, KEY))
        .and(header(
            INTERNAL_MACRO_USER_ID_HEADER,
            "macro|ava@example.com",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(routine_body(
            None,
            json!({
                "steps": [{ "type": "code", "code": "export default async () => {}" }],
                "mcp_servers": [{ "app_slug": "stripe", "server_name": "Stripe" }],
            }),
        )))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/scheduled-action/scheduled-actions/{ROUTINE}/history"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            { "start_time": latest },
            { "start_time": earlier },
        ])))
        .mount(&server)
        .await;

    let facts = routines(&server)
        .await
        .routine(&ava(), ROUTINE)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(facts.name, "Sync charges");
    assert_eq!(facts.owner, Some(ava()));
    assert_eq!(facts.revision, 3);
    assert_eq!(facts.apps, vec!["Stripe".to_owned()]);
    assert!(!facts.has_agent_step);
    assert!(!facts.running);
    assert_eq!(facts.last_started_at, Some(latest));
}

#[tokio::test]
async fn a_fresh_claim_is_a_run_in_progress_and_a_stale_one_is_not() {
    for (claimed, running) in [
        (Utc::now() - TimeDelta::minutes(1), true),
        (Utc::now() - TimeDelta::hours(2), false),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/scheduled-action/scheduled-actions/{ROUTINE}"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_json(routine_body(
                Some(claimed),
                json!({ "prompt": "Summarize" }),
            )))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/scheduled-action/scheduled-actions/{ROUTINE}/history"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
            .mount(&server)
            .await;

        let facts = routines(&server)
            .await
            .routine(&ava(), ROUTINE)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(facts.running, running);
        assert_eq!(facts.last_started_at.is_some(), running);
        // A single agent task hands every run to a model.
        assert!(facts.has_agent_step);
    }
}

#[tokio::test]
async fn a_routine_the_owner_cannot_see_reads_as_none() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/scheduled-action/scheduled-actions/{ROUTINE}"
        )))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    assert_eq!(
        routines(&server)
            .await
            .routine(&ava(), ROUTINE)
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn the_schedulers_run_answers_map_to_run_starts() {
    for (status, expected) in [
        (200, Some(RunStart::Started)),
        (409, Some(RunStart::AlreadyRunning)),
        (402, Some(RunStart::Refused(RunRefusal::AllowanceExhausted))),
        (422, Some(RunStart::Refused(RunRefusal::AppsNotConnected))),
        (503, Some(RunStart::Refused(RunRefusal::Unavailable))),
        (500, None),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(format!(
                "/scheduled-action/scheduled-actions/{ROUTINE}/execute"
            )))
            .and(header(
                INTERNAL_MACRO_USER_ID_HEADER,
                "macro|ava@example.com",
            ))
            .respond_with(ResponseTemplate::new(status).set_body_json(json!({
                "action_id": ROUTINE,
            })))
            .expect(1)
            .mount(&server)
            .await;
        let answer = routines(&server).await.run_now(&ava(), ROUTINE).await;
        assert_eq!(answer.ok(), expected, "status {status}");
    }
}
