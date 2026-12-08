use super::*;
use axum::{Router, http::StatusCode, response::IntoResponse, routing::get};
use http_body_util::Empty;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn get_request(url: &str) -> ProxyRequest {
    http::Request::get(url)
        .body(Empty::new().map_err(|never| match never {}).boxed_unsync())
        .unwrap()
}

/// Serve on loopback: `/` counts hits, `/away` redirects to `/`.
async fn serve(hits: Arc<AtomicUsize>) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = Router::new()
        .route(
            "/",
            get(move || {
                hits.fetch_add(1, Ordering::SeqCst);
                async { "reached" }
            }),
        )
        .route(
            "/away",
            get(|| async { (StatusCode::TEMPORARY_REDIRECT, [("location", "/")]).into_response() }),
        );
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    port
}

#[tokio::test]
async fn internal_upstreams_are_refused_outside_local_development() {
    let hits = Arc::new(AtomicUsize::new(0));
    let port = serve(Arc::clone(&hits)).await;
    let forwarder = ReqwestForwarder::new(AddressPolicy::PublicOnly).unwrap();

    // Nothing listens there, so only the policy message tells a refusal
    // apart from a failed connect.
    let error = forwarder
        .forward(get_request("https://10.0.0.1/"))
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("not a public address"),
        "{error}"
    );

    for url in [
        format!("http://127.0.0.1:{port}/"),
        format!("http://localhost:{port}/"),
    ] {
        assert!(forwarder.forward(get_request(&url)).await.is_err(), "{url}");
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn redirects_go_back_to_the_caller() {
    let hits = Arc::new(AtomicUsize::new(0));
    let port = serve(Arc::clone(&hits)).await;
    let forwarder = ReqwestForwarder::new(AddressPolicy::AnyAddress).unwrap();

    let response = forwarder
        .forward(get_request(&format!("http://localhost:{port}/away")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(hits.load(Ordering::SeqCst), 0);

    let response = forwarder
        .forward(get_request(&format!("http://localhost:{port}/")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

/// An upstream that does not answer says why, not only that sending failed:
/// reqwest's own message stops at "error sending request". The URL, which
/// its owner typed, is left out.
#[tokio::test]
async fn an_unanswered_upstream_names_its_cause() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let forwarder = ReqwestForwarder::new(AddressPolicy::AnyAddress).unwrap();

    let error = forwarder
        .forward(get_request(&format!(
            "http://127.0.0.1:{port}/owner-path?key=owner-secret"
        )))
        .await
        .unwrap_err();

    assert!(matches!(error, EgressError::Upstream(_)), "{error:?}");
    let message = error.to_string();
    assert!(message.contains("error sending request"), "{message}");
    assert!(
        message.contains("could not connect: connection refused"),
        "{message}"
    );
    assert!(
        !message.contains("os error"),
        "an I/O error is named by its kind, not its text: {message}"
    );
    assert!(
        !message.contains("owner-path"),
        "the URL is left out: {message}"
    );
    assert!(
        !message.contains("owner-secret"),
        "the URL is left out: {message}"
    );
}
