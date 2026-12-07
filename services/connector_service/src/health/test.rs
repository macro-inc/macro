use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use super::*;

async fn get_health(health: Health) -> (StatusCode, String) {
    let response = router(health)
        .oneshot(
            Request::get("/health")
                .body(Body::empty())
                .expect("a valid request"),
        )
        .await
        .expect("the router answers");
    let status = response.status();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("a readable body")
        .to_bytes();
    (status, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn ready_is_200() {
    assert_eq!(
        get_health(Health::Ready).await,
        (StatusCode::OK, READY_BODY.to_owned())
    );
}

#[tokio::test]
async fn an_unchecked_core_is_never_healthy() {
    let (status, body) = get_health(Health::CoreUnchecked).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        body.contains("CONNECTOR_TEMPORARY_SKIP_CORE_CHECK"),
        "{body}"
    );
}

/// The route stands alone: answering it needs no service, port or state.
#[tokio::test]
async fn other_paths_are_not_found() {
    let response = router(Health::Ready)
        .oneshot(
            Request::get("/healthz")
                .body(Body::empty())
                .expect("a valid request"),
        )
        .await
        .expect("the router answers");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
