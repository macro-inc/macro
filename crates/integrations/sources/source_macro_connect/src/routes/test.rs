use super::*;
use crate::client_jwks::ClientJwk;
use axum::body::Body;
use axum::http::Request;
use std::sync::Mutex;
use tower::ServiceExt as _;

/// Accepts `ok`, refuses `bad`, fails `down`; keeps what it saw.
#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Vec<u8>>>>);

impl ReceiveEvents for Events {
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

async fn send(router: Router, request: Request<Body>) -> (StatusCode, HeaderMap, String) {
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

async fn post(events: Events, content_type: &str, body: &'static str) -> (StatusCode, String) {
    let (status, _, body) = send(
        vendor_routes(Some(events), None),
        Request::post(CONNECTOR_EVENTS_PATH)
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(body))
            .unwrap(),
    )
    .await;
    (status, body)
}

async fn get_jwks(router: Router) -> (StatusCode, HeaderMap, serde_json::Value) {
    let (status, headers, body) = send(
        router,
        Request::get(CLIENT_JWKS_PATH).body(Body::empty()).unwrap(),
    )
    .await;
    (
        status,
        headers,
        serde_json::from_str(&body).unwrap_or(serde_json::Value::Null),
    )
}

fn key(kid: &str) -> ClientJwk {
    ClientJwk {
        kty: "EC".to_owned(),
        crv: "P-256".to_owned(),
        x: "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU".to_owned(),
        y: "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0".to_owned(),
        kid: kid.to_owned(),
        key_use: "sig".to_owned(),
        alg: "ES256".to_owned(),
    }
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

#[tokio::test]
async fn without_the_connector_there_is_no_events_route() {
    let (status, _, _) = send(
        vendor_routes::<Events, ()>(None, None),
        Request::post(CONNECTOR_EVENTS_PATH)
            .header(header::CONTENT_TYPE, SET_CONTENT_TYPE)
            .body(Body::from("ok"))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn publishes_every_key_with_public_members_only() {
    let jwks = ClientJwks {
        keys: vec![key("current-key"), key("next-key")],
    };
    let (status, headers, body) = get_jwks(vendor_routes::<Events, ()>(None, Some(jwks))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=300");
    let keys = body["keys"].as_array().unwrap();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0]["kid"], "current-key");
    assert_eq!(keys[1]["kid"], "next-key");
    for key in keys {
        let mut members: Vec<&str> = key
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        members.sort_unstable();
        assert_eq!(members, ["alg", "crv", "kid", "kty", "use", "x", "y"]);
        assert_eq!(key["use"], "sig");
        assert_eq!(key["alg"], "ES256");
    }
}

#[tokio::test]
async fn without_keys_to_publish_it_is_not_found() {
    let (status, _, _) = get_jwks(vendor_routes::<Events, ()>(None, None)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
