use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use bytes::Bytes;
use connector_core::model::{self, BoxError, ConnectionId, ERROR_HEADER, Error};
use http::{Request, Response, StatusCode, header};
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};
use tokio::sync::mpsc;

use crate::test::{
    Seen, Stub, agent_caller, alice, assert_service_error, body_bytes, edge, full_body, send,
};
use crate::{EdgeState, private_router};

const ALICE: &str = "Bearer alice-token";

/// The request the stub's `Proxy::call` received.
fn proxied_request(stub: &Stub) -> Request<Bytes> {
    let mut seen = stub.seen();
    assert_eq!(seen.len(), 1, "expected one proxy call: {seen:?}");
    match seen.remove(0) {
        Seen::Proxy { user, id, request } => {
            assert_eq!(user, alice());
            assert_eq!(id, ConnectionId("c-1".into()));
            request
        }
        other => panic!("expected a proxy call, got {other:?}"),
    }
}

#[tokio::test]
async fn forwards_the_request_as_is_minus_the_callers_own_headers() {
    let stub = Arc::new(Stub::default());
    let response = send(
        private_router(edge(&stub)),
        Request::post("/connections/c-1/proxy/v1/search?q=roadmap&limit=10")
            .header(header::AUTHORIZATION, ALICE)
            .header(header::HOST, "connector.internal")
            .header("notion-version", "2022-06-28")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::CONNECTION, "keep-alive, x-hop")
            .header("x-hop", "one hop only")
            .header("keep-alive", "timeout=5")
            .header(header::TE, "trailers")
            .header(header::PROXY_AUTHORIZATION, "Basic cHJveHk6cHc=")
            .header(
                "traceparent",
                "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
            )
            .header("tracestate", "macro=1")
            .body(Body::from("{\"query\":\"roadmap\"}"))
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let request = proxied_request(&stub);
    assert_eq!(request.method(), http::Method::POST);
    assert_eq!(request.uri(), "/v1/search?q=roadmap&limit=10");
    assert_eq!(
        request.body(),
        &Bytes::from_static(b"{\"query\":\"roadmap\"}")
    );

    let headers = request.headers();
    assert_eq!(headers["notion-version"], "2022-06-28");
    assert_eq!(headers[header::CONTENT_TYPE], "application/json");
    for gone in [
        "authorization",
        "host",
        "connection",
        "x-hop",
        "keep-alive",
        "te",
        "proxy-authorization",
        "traceparent",
        "tracestate",
        "x-request-id",
        "base-url-override",
    ] {
        assert!(!headers.contains_key(gone), "{gone} was forwarded");
    }
}

#[tokio::test]
async fn an_empty_path_is_the_root() {
    let cases = [
        ("/connections/c-1/proxy", "/"),
        ("/connections/c-1/proxy/", "/"),
        ("/connections/c-1/proxy?session=1", "/?session=1"),
        ("/connections/c-1/proxy/?session=1", "/?session=1"),
    ];
    for (path, expected) in cases {
        let stub = Arc::new(Stub::default());
        let response = send(
            private_router(edge(&stub)),
            Request::post(path)
                .header(header::AUTHORIZATION, ALICE)
                .body(Body::from("{\"jsonrpc\":\"2.0\"}"))
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(proxied_request(&stub).uri(), expected, "{path}");
    }
}

#[tokio::test]
async fn the_path_keeps_the_callers_encoding() {
    let stub = Arc::new(Stub::default());
    send(
        private_router(edge(&stub)),
        Request::get("/connections/c-1/proxy/api/v4/projects/group%2Fname/issues?labels=a%20b")
            .header(header::AUTHORIZATION, ALICE)
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(
        proxied_request(&stub).uri(),
        "/api/v4/projects/group%2Fname/issues?labels=a%20b"
    );
}

#[tokio::test]
async fn base_url_override_makes_an_absolute_url() {
    for base in [
        "https://gmail.googleapis.com",
        "https://gmail.googleapis.com/",
    ] {
        let stub = Arc::new(Stub::default());
        send(
            private_router(edge(&stub)),
            Request::get("/connections/c-1/proxy/gmail/v1/users/me/messages?maxResults=5")
                .header(header::AUTHORIZATION, ALICE)
                .header("Base-Url-Override", base)
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        let request = proxied_request(&stub);
        assert_eq!(
            request.uri(),
            "https://gmail.googleapis.com/gmail/v1/users/me/messages?maxResults=5"
        );
        assert!(!request.headers().contains_key("base-url-override"));
    }
}

#[tokio::test]
async fn a_base_url_override_that_is_not_a_url_is_invalid() {
    for base in ["gmail.googleapis.com", "/v1", "https://exa mple.com"] {
        let stub = Arc::new(Stub::default());
        let response = send(
            private_router(edge(&stub)),
            Request::get("/connections/c-1/proxy/v1")
                .header(header::AUTHORIZATION, ALICE)
                .header("Base-Url-Override", base)
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{base}");
        assert!(response.headers().contains_key(ERROR_HEADER));
        assert!(stub.seen().is_empty());
    }
}

#[tokio::test]
async fn the_providers_response_passes_through_minus_hop_by_hop_and_a_posed_error() {
    let provider = Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-provider", "notion")
        .header(ERROR_HEADER, "not_found")
        .header(header::CONNECTION, "x-provider-hop")
        .header("x-provider-hop", "1")
        .header("keep-alive", "timeout=5")
        .header(header::TRANSFER_ENCODING, "chunked")
        .body(full_body("{\"object\":\"error\"}"))
        .unwrap();
    let stub = Stub::proxying(provider);
    let response = send(
        private_router(edge(&stub)),
        Request::get("/connections/c-1/proxy/v1/pages/missing")
            .header(header::AUTHORIZATION, ALICE)
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    // A provider's 404 is its answer, not the service's.
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let headers = response.headers();
    assert_eq!(headers["x-provider"], "notion");
    assert_eq!(headers[header::CONTENT_TYPE], "application/json");
    for gone in [
        ERROR_HEADER,
        "connection",
        "x-provider-hop",
        "keep-alive",
        "transfer-encoding",
    ] {
        assert!(!headers.contains_key(gone), "{gone} came back");
    }
    assert_eq!(body_bytes(response).await, "{\"object\":\"error\"}");
}

#[tokio::test]
async fn a_service_error_is_marked() {
    let stub = Stub::failing(Error::NeedsReauth(ConnectionId("c-1".into())));
    let response = send(
        private_router(edge(&stub)),
        Request::get("/connections/c-1/proxy/v1/users/me")
            .header(header::AUTHORIZATION, ALICE)
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_service_error(
        response,
        StatusCode::CONFLICT,
        &Error::NeedsReauth(ConnectionId("c-1".into())),
    )
    .await;
}

fn small_cap(stub: &Arc<Stub>) -> EdgeState {
    EdgeState {
        max_request_bytes: 8,
        ..edge(stub)
    }
}

#[tokio::test]
async fn a_body_over_the_cap_is_refused_with_413() {
    // Declared too long.
    let stub = Arc::new(Stub::default());
    let response = send(
        private_router(small_cap(&stub)),
        Request::post("/connections/c-1/proxy/upload")
            .header(header::AUTHORIZATION, ALICE)
            .header(header::CONTENT_LENGTH, "9")
            .body(Body::from("123456789"))
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert!(response.headers().contains_key(ERROR_HEADER));
    assert!(stub.seen().is_empty());

    // Streamed with no length, and found too long while reading.
    let stub = Arc::new(Stub::default());
    let chunks: Vec<Result<Bytes, BoxError>> = vec![
        Ok(Bytes::from_static(b"12345")),
        Ok(Bytes::from_static(b"6789")),
    ];
    let response = send(
        private_router(small_cap(&stub)),
        Request::post("/connections/c-1/proxy/upload")
            .header(header::AUTHORIZATION, ALICE)
            .body(Body::from_stream(futures::stream::iter(chunks)))
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert!(stub.seen().is_empty());

    // At the cap is fine.
    let stub = Arc::new(Stub::default());
    let response = send(
        private_router(small_cap(&stub)),
        Request::post("/connections/c-1/proxy/upload")
            .header(header::AUTHORIZATION, ALICE)
            .body(Body::from("12345678"))
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        proxied_request(&stub).body(),
        &Bytes::from_static(b"12345678")
    );
}

/// A provider body that yields each chunk only when the test sends it.
fn channel_body() -> (mpsc::Sender<Bytes>, model::Body) {
    let (sender, receiver) = mpsc::channel::<Bytes>(1);
    let frames = futures::stream::unfold(receiver, |mut receiver| async move {
        let chunk = receiver.recv().await?;
        Some((Ok::<_, BoxError>(Frame::data(chunk)), receiver))
    });
    (sender, StreamBody::new(frames).boxed_unsync())
}

#[tokio::test(start_paused = true)]
async fn the_response_body_streams_chunk_by_chunk() {
    let (sender, body) = channel_body();
    sender
        .send(Bytes::from_static(b"event: one\n\n"))
        .await
        .unwrap();
    let provider = Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .body(body)
        .unwrap();
    let stub = Stub::proxying(provider);

    // The response head arrives while the provider has sent only chunk one;
    // a buffering edge would wait for the end, and the timeout would fire.
    let response = tokio::time::timeout(
        Duration::from_secs(5),
        send(
            private_router(edge(&stub)),
            Request::get("/connections/c-1/proxy/sse")
                .header(header::AUTHORIZATION, ALICE)
                .body(Body::empty())
                .unwrap(),
        ),
    )
    .await
    .expect("the head waited for the whole body");
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    let mut body = response.into_body();

    let first = tokio::time::timeout(Duration::from_secs(5), body.frame())
        .await
        .expect("chunk one was held back")
        .unwrap()
        .unwrap();
    assert_eq!(first.into_data().unwrap(), "event: one\n\n");

    // Chunk two exists only now, after the test has read chunk one.
    sender
        .send(Bytes::from_static(b"event: two\n\n"))
        .await
        .unwrap();
    let second = tokio::time::timeout(Duration::from_secs(5), body.frame())
        .await
        .expect("chunk two was held back")
        .unwrap()
        .unwrap();
    assert_eq!(second.into_data().unwrap(), "event: two\n\n");

    drop(sender);
    assert!(body.frame().await.is_none());
}

#[tokio::test]
async fn passes_the_callers_agent_routine_and_token_id_to_the_proxy() {
    for (bearer, path) in [
        ("Bearer agent-token", "/connections/c-1/proxy/v1/search"),
        ("Bearer agent-token", "/connections/c-1/proxy/"),
    ] {
        let stub = Arc::new(Stub::default());
        let response = send(
            private_router(edge(&stub)),
            Request::get(path)
                .header(header::AUTHORIZATION, bearer)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(
            *stub.callers.lock().unwrap(),
            vec![agent_caller()],
            "{path}"
        );
        // The same call, as the user the token names.
        let _ = proxied_request(&stub);
    }
}
