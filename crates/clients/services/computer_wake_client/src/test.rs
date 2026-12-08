use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use macro_user_id::user_id::MacroUserIdStr;

use super::{AgentWakeOutcome, ComputerWakeClient, WakeCause, WakeError};

type Seen = Arc<Mutex<Vec<(String, Option<String>, serde_json::Value)>>>;

/// A harness that records each wake and answers `status` with `outcome`.
async fn harness(status: StatusCode, outcome: &'static str) -> (String, Seen) {
    let seen = Seen::default();
    let app = axum::Router::new().route(
        "/agent-harness/internal/computers/agents/{user_id}/wake",
        post({
            let seen = Arc::clone(&seen);
            move |Path(user_id): Path<String>,
                  headers: HeaderMap,
                  Json(body): Json<serde_json::Value>| async move {
                let key = headers
                    .get("x-internal-auth-key")
                    .map(|value| value.to_str().unwrap().to_owned());
                seen.lock().unwrap().push((user_id, key, body));
                (status, Json(serde_json::json!({ "outcome": outcome })))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}/agent-harness"), seen)
}

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ada@example.com".to_owned()).unwrap()
}

#[tokio::test]
async fn wakes_an_agent_through_the_internal_route() {
    let (url, seen) = harness(StatusCode::ACCEPTED, "woken").await;
    let client = ComputerWakeClient::with_base_url(&url, "internal-key").unwrap();
    let outcome = client
        .wake_agent(&ada(), WakeCause::MailReceived)
        .await
        .unwrap();
    assert_eq!(outcome, AgentWakeOutcome::Woken);
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        [(
            "macro|ada@example.com".to_owned(),
            Some("internal-key".to_owned()),
            serde_json::json!({ "cause": "mail_received" }),
        )]
    );
}

#[tokio::test]
async fn a_refused_wake_is_an_error() {
    let (url, _) = harness(StatusCode::INTERNAL_SERVER_ERROR, "woken").await;
    let client = ComputerWakeClient::with_base_url(&url, "internal-key").unwrap();
    let error = client
        .wake_agent(&ada(), WakeCause::Mention)
        .await
        .unwrap_err();
    assert!(
        matches!(error, WakeError::Status(StatusCode::INTERNAL_SERVER_ERROR)),
        "{error:?}"
    );
}

#[test]
fn a_client_needs_a_key() {
    assert!(ComputerWakeClient::with_base_url("http://localhost:8101", " ").is_err());
}

#[tokio::test]
async fn a_failed_request_does_not_name_the_agent() {
    // Nothing listens on port 9.
    let client = ComputerWakeClient::with_base_url("http://127.0.0.1:9", "internal-key").unwrap();
    let error = client
        .wake_agent(&ada(), WakeCause::Mention)
        .await
        .unwrap_err();
    assert!(matches!(error, WakeError::Request(_)), "{error:?}");
    assert!(!format!("{error:?}").contains("ada"), "{error:?}");
}
