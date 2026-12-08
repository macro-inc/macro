use super::*;
use axum::body::Body;
use axum::http::Request;
use std::sync::Mutex;
use tower::ServiceExt as _;

/// Accepts `ok`, refuses `bad`, fails `down`; keeps what it saw.
#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Vec<u8>>>>);

impl ConnectorEventsService for Events {
    async fn receive(&self, token: &[u8]) -> Result<(), EventRefusal> {
        self.0.lock().unwrap().push(token.to_vec());
        match token {
            b"ok" => Ok(()),
            b"bad" => Err(EventRefusal::Invalid {
                code: "invalid_key",
            }),
            _ => Err(EventRefusal::Failed(rootcause::report!("down"))),
        }
    }
}

async fn post(events: Events, content_type: &str, body: &'static str) -> (StatusCode, String) {
    let router: Router = connector_events_router(events);
    let response = router
        .oneshot(
            Request::post(CONNECTOR_EVENTS_PATH)
                .header(header::CONTENT_TYPE, content_type)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

#[tokio::test]
async fn a_verified_event_is_accepted() {
    let events = Events::default();
    let (status, _) = post(events.clone(), SET_CONTENT_TYPE, "ok").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(events.0.lock().unwrap().as_slice(), [b"ok".to_vec()]);
}

#[tokio::test]
async fn an_event_that_does_not_verify_gets_rfc_8935s_error() {
    let (status, body) = post(Events::default(), SET_CONTENT_TYPE, "bad").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains(r#""err":"invalid_key""#), "{body}");
}

#[tokio::test]
async fn another_media_type_is_refused_unread() {
    let events = Events::default();
    let (status, body) = post(events.clone(), "application/json", "ok").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("invalid_request"));
    assert!(events.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_failure_to_apply_asks_for_redelivery() {
    let (status, _) = post(Events::default(), SET_CONTENT_TYPE, "down").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}
