use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use macro_authorization_core::models::InternalAuthConfig;
use macro_authorization_core::ports::{NoBotAuthorizer, NoUserApiKeyAuthorizer};
use macro_authorization_core::service::MacroAuthorizationServiceImpl;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_user_id::user_id::MacroUserIdStr;
use teammate_events_core::error::TeammateEventError;
use teammate_events_core::event::{MessagePosted, TeammateEvent};
use teammate_events_core::models::LoggedEvent;
use teammate_events_core::service::TeammateEventReads;
use tower::ServiceExt as _;
use uuid::Uuid;

use super::router;

/// "agent" signs in as an agent teammate.
#[derive(Clone)]
struct TestIdentity;

impl macro_authorization_core::ports::JwtValidator for TestIdentity {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        if jwt != "agent" {
            return Err(rootcause::Report::new(
                macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
            ));
        }
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: macro_authorization_core::models::ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: "macro|ada@example.com".to_owned(),
                fusion_user_id: "test-user".to_owned(),
                permissions: None,
                organization_id: None,
            },
        })
    }
}

/// One event at seq 1; records each read and ack.
#[derive(Default)]
struct FakeEvents {
    reads: Mutex<Vec<(String, Option<u64>, Duration)>>,
    acks: Mutex<Vec<(String, u64)>>,
}

impl TeammateEventReads for FakeEvents {
    async fn list(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<u64>,
        wait: Duration,
    ) -> Result<Vec<LoggedEvent>, TeammateEventError> {
        self.reads
            .lock()
            .unwrap()
            .push((agent.as_ref().to_owned(), after, wait));
        Ok(vec![LoggedEvent {
            id: Uuid::from_u128(9),
            seq: 1,
            event: TeammateEvent::MessagePosted(MessagePosted {
                channel_id: Uuid::from_u128(1),
                message_id: Uuid::from_u128(2),
            }),
            traceparent: Some("00-11111111111111111111111111111111-2222222222222222-01".to_owned()),
            occurred_at: "2026-12-06T09:00:00Z".parse().unwrap(),
        }])
    }

    async fn ack(&self, agent: &MacroUserIdStr<'_>, seq: u64) -> Result<u64, TeammateEventError> {
        if seq > 1 {
            return Err(TeammateEventError::AckBeyondLog { seq });
        }
        self.acks
            .lock()
            .unwrap()
            .push((agent.as_ref().to_owned(), seq));
        Ok(seq)
    }
}

async fn send(
    events: Arc<FakeEvents>,
    method: &str,
    uri: &str,
    bearer: Option<&str>,
    body: &str,
) -> (StatusCode, String) {
    let authorization = MacroAuthorizationServiceImpl::new(
        TestIdentity,
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let app = router(
        events,
        MacroAuthorizationState::new(Arc::new(authorization)),
    );
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(bearer) = bearer {
        request = request.header("authorization", format!("Bearer {bearer}"));
    }
    let response = app
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn an_agent_reads_its_own_events_in_the_envelope_the_sdk_types() {
    let events = Arc::new(FakeEvents::default());
    let (status, body) = send(
        Arc::clone(&events),
        "GET",
        "/computers/agents/me/events?after=0&wait=30",
        Some("agent"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({"events": [{
            "id": "00000000-0000-0000-0000-000000000009",
            "seq": 1,
            "kind": "message.posted",
            "payload": {
                "channelId": "00000000-0000-0000-0000-000000000001",
                "messageId": "00000000-0000-0000-0000-000000000002",
            },
            "traceparent": "00-11111111111111111111111111111111-2222222222222222-01",
            "occurredAt": "2026-12-06T09:00:00Z",
        }]})
    );

    let (status, _) = send(
        Arc::clone(&events),
        "GET",
        "/computers/agents/me/events",
        Some("agent"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        *events.reads.lock().unwrap(),
        vec![
            (
                "macro|ada@example.com".to_owned(),
                Some(0),
                Duration::from_secs(30)
            ),
            ("macro|ada@example.com".to_owned(), None, Duration::ZERO),
        ]
    );
}

#[tokio::test]
async fn an_agent_acks_only_issued_seqs_and_strangers_are_refused() {
    let events = Arc::new(FakeEvents::default());
    let (status, body) = send(
        Arc::clone(&events),
        "POST",
        "/computers/agents/me/events/ack",
        Some("agent"),
        r#"{"seq":1}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, r#"{"ackedSeq":1}"#);

    let (status, _) = send(
        Arc::clone(&events),
        "POST",
        "/computers/agents/me/events/ack",
        Some("agent"),
        r#"{"seq":2}"#,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, _) = send(
        Arc::clone(&events),
        "POST",
        "/computers/agents/me/events/ack",
        None,
        r#"{"seq":1}"#,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = send(
        Arc::clone(&events),
        "GET",
        "/computers/agents/me/events",
        None,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    assert_eq!(
        *events.acks.lock().unwrap(),
        vec![("macro|ada@example.com".to_owned(), 1)]
    );
    assert!(events.reads.lock().unwrap().is_empty());
}
