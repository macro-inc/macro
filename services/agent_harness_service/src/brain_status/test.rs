use std::sync::Mutex;

use axum::{body::Body, http::Request};
use chrono::DateTime;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde_json::{Value, json};
use team_agents::domain::activity::{Activity, DmActivity};
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::anthropic_gateway::brain::{BrainCaller, BrainLookup};

const AGENT: &str = "macro|bot@agents.macro.invalid";
const TEAM: Uuid = Uuid::from_u128(7);
const WITH_ADA: Uuid = Uuid::from_u128(1);

/// `mak_agent` is [`AGENT`]; every other key is no agent's.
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

#[derive(Debug, thiserror::Error)]
#[error("fake failure")]
struct FakeError;

/// Records every write; each one counts as a change.
#[derive(Default, Clone)]
struct RecordingStore {
    written: Arc<Mutex<Vec<(String, ActivityKind)>>>,
}

impl ActivityStore for RecordingStore {
    type Err = FakeError;

    async fn write(
        &self,
        _agent: &MacroUserIdStr<'_>,
        line: &ActivityLine,
        kind: ActivityKind,
    ) -> Result<Option<Activity>, FakeError> {
        self.written
            .lock()
            .unwrap()
            .push((line.as_str().to_owned(), kind));
        Ok(Some(Activity {
            line: line.clone(),
            kind,
            at: DateTime::UNIX_EPOCH,
        }))
    }

    async fn read(&self, _agent: &MacroUserIdStr<'_>) -> Result<Option<Activity>, FakeError> {
        Ok(None)
    }
}

/// Nobody on the screen; Ada has her direct message with the agent open.
struct AdaViewsTheDm;

impl ActivityAudience for AdaViewsTheDm {
    type Err = FakeError;

    async fn screen_watched(
        &self,
        _team_id: Uuid,
        _agent: &MacroUserIdStr<'_>,
    ) -> Result<bool, FakeError> {
        Ok(false)
    }

    async fn direct_messages(&self, _agent: &MacroUserIdStr<'_>) -> Result<Vec<Uuid>, FakeError> {
        Ok(vec![WITH_ADA])
    }

    async fn viewers(&self, _channel: Uuid) -> Result<Vec<String>, FakeError> {
        Ok(vec!["macro|ada@example.com".to_owned()])
    }

    async fn push(&self, _users: Vec<String>, _activity: &DmActivity) -> Result<(), FakeError> {
        Ok(())
    }
}

fn app() -> (Router, RecordingStore) {
    let store = RecordingStore::default();
    let router = router(BrainStatus::new(
        Arc::new(OneAgent),
        ActivityReports::new(store.clone(), AdaViewsTheDm),
    ));
    (router, store)
}

async fn post(router: Router, key: Option<&str>, body: &str) -> (StatusCode, Value) {
    let mut request = Request::post("/brain/status").header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let response = router
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn an_agent_reports_its_line_and_learns_who_watches() {
    let (router, store) = app();

    let (status, body) = post(
        router,
        Some("mak_agent"),
        r#"{"line": "  Reading the inbox ", "kind": "working"}"#,
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"watched": true, "screen": false, "dm": true}));
    assert_eq!(
        *store.written.lock().unwrap(),
        vec![("Reading the inbox".to_owned(), ActivityKind::Working)]
    );
}

#[tokio::test]
async fn a_null_line_only_asks_who_watches() {
    let (router, store) = app();

    let (status, body) = post(
        router,
        Some("mak_agent"),
        r#"{"line": null, "kind": "idle"}"#,
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"watched": true, "screen": false, "dm": true}));
    assert!(store.written.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_bad_line_or_kind_is_refused_and_writes_nothing() {
    let (router, store) = app();
    let too_long = format!(r#"{{"line": "{}", "kind": "working"}}"#, "a".repeat(81));

    for body in [
        r#"{"line": "   ", "kind": "working"}"#,
        r#"{"line": "Reading\nthe inbox", "kind": "working"}"#,
        too_long.as_str(),
        r#"{"line": "Reading", "kind": "sleeping"}"#,
        r#"{"line": "Reading"}"#,
    ] {
        let (status, refused) = post(router.clone(), Some("mak_agent"), body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(refused["error"].is_string());
    }
    assert!(store.written.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_an_agents_key_may_report() {
    let (router, store) = app();
    let body = r#"{"line": "Reading", "kind": "working"}"#;

    let (missing, _) = post(router.clone(), None, body).await;
    let (unknown, _) = post(router, Some("mak_someone"), body).await;

    assert_eq!(missing, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown, StatusCode::UNAUTHORIZED);
    assert!(store.written.lock().unwrap().is_empty());
}
