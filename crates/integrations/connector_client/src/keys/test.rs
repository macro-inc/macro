//! The key cache against a stand-in connector serving `/jwks.json`.

use super::*;
use crate::jose::Jwk;
use axum::Router;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Default)]
struct StandIn {
    answer: Arc<StdMutex<(StatusCode, String)>>,
    fetches: Arc<AtomicUsize>,
}

impl StandIn {
    fn serve(&self, status: StatusCode, body: String) {
        *self.answer.lock().unwrap() = (status, body);
    }
    fn fetches(&self) -> usize {
        self.fetches.load(Ordering::SeqCst)
    }
}

/// A published EC P-256 key under `kid`.
fn jwk(kid: &str, seed: u8) -> serde_json::Value {
    let secret = p256::SecretKey::from_slice(&[seed; 32]).unwrap();
    let mut jwk =
        serde_json::to_value(Jwk::from_public_key(&secret.public_key()).with_kid(kid)).unwrap();
    jwk["use"] = "sig".into();
    jwk["alg"] = "ES256".into();
    jwk
}

fn set(keys: &[serde_json::Value]) -> String {
    serde_json::json!({ "keys": keys }).to_string()
}

async fn stand_in(body: String) -> (StandIn, Url) {
    let stand_in = StandIn::default();
    stand_in.serve(StatusCode::OK, body);
    let serving = stand_in.clone();
    let app = Router::new().route(
        "/jwks.json",
        get(move || {
            let stand_in = serving.clone();
            async move {
                stand_in.fetches.fetch_add(1, Ordering::SeqCst);
                stand_in.answer.lock().unwrap().clone().into_response()
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (
        stand_in,
        Url::parse(&format!("http://{address}/jwks.json")).unwrap(),
    )
}

#[tokio::test]
async fn a_known_kid_is_served_from_the_cache() {
    let (stand_in, url) = stand_in(set(&[jwk("k1", 1)])).await;
    let keys = ConnectorKeys::new(url).unwrap();

    keys.for_kid("k1").await.unwrap();
    keys.for_kid("k1").await.unwrap();

    assert_eq!(stand_in.fetches(), 1);
}

#[tokio::test]
async fn an_unknown_kid_refetches_at_most_once_per_interval() {
    let (stand_in, url) = stand_in(set(&[jwk("k1", 1)])).await;
    let keys =
        ConnectorKeys::with_timing(url.clone(), Duration::from_secs(600), Duration::ZERO).unwrap();
    keys.for_kid("k1").await.unwrap();

    // Rotated: the connector now also signs with k2.
    stand_in.serve(StatusCode::OK, set(&[jwk("k1", 1), jwk("k2", 2)]));
    assert!(keys.for_kid("k2").await.unwrap().find("k2").is_some());
    assert_eq!(stand_in.fetches(), 2);

    // Within the interval, unknown kids cost no fetch.
    let throttled = ConnectorKeys::new(url).unwrap();
    throttled.for_kid("k1").await.unwrap();
    throttled.for_kid("forged").await.unwrap();
    throttled.for_kid("forged").await.unwrap();
    assert_eq!(stand_in.fetches(), 3);
}

#[tokio::test]
async fn a_failed_refetch_keeps_the_last_good_set() {
    let (stand_in, url) = stand_in(set(&[jwk("k1", 1)])).await;
    let keys = ConnectorKeys::with_timing(url, Duration::from_secs(600), Duration::ZERO).unwrap();
    keys.for_kid("k1").await.unwrap();

    stand_in.serve(StatusCode::SERVICE_UNAVAILABLE, String::new());
    let kept = keys.for_kid("rotated").await.unwrap();

    assert!(kept.find("k1").is_some());
    assert_eq!(stand_in.fetches(), 2);
}

#[tokio::test]
async fn with_no_set_ever_fetched_a_failure_is_an_error() {
    let (stand_in, url) = stand_in(String::new()).await;
    stand_in.serve(StatusCode::INTERNAL_SERVER_ERROR, String::new());

    assert!(
        ConnectorKeys::new(url)
            .unwrap()
            .for_kid("k1")
            .await
            .is_err()
    );
}
