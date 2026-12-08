//! The key fetch rules against a stand-in connector serving `/jwks.json`.

use super::*;
use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// What the stand-in answers, and how often it was asked.
#[derive(Clone)]
struct Answer {
    status: StatusCode,
    cache_control: Option<&'static str>,
    body: String,
}

#[derive(Clone)]
struct StandIn {
    answer: Arc<StdMutex<Answer>>,
    fetches: Arc<AtomicUsize>,
    redirect_target_hits: Arc<AtomicUsize>,
}

impl StandIn {
    fn set(&self, answer: Answer) {
        *self.answer.lock().unwrap() = answer;
    }
    fn fetches(&self) -> usize {
        self.fetches.load(Ordering::SeqCst)
    }
}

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

fn ok(body: String) -> Answer {
    Answer {
        status: StatusCode::OK,
        cache_control: None,
        body,
    }
}

async fn stand_in(first: Answer) -> (StandIn, Url) {
    let stand_in = StandIn {
        answer: Arc::new(StdMutex::new(first)),
        fetches: Arc::default(),
        redirect_target_hits: Arc::default(),
    };
    let serving = stand_in.clone();
    let elsewhere = stand_in.clone();
    let app = Router::new()
        .route(
            "/jwks.json",
            get(move || {
                let stand_in = serving.clone();
                async move {
                    stand_in.fetches.fetch_add(1, Ordering::SeqCst);
                    let answer = stand_in.answer.lock().unwrap().clone();
                    let mut headers = HeaderMap::new();
                    if let Some(control) = answer.cache_control {
                        headers.insert(header::CACHE_CONTROL, control.parse().unwrap());
                    }
                    if answer.status.is_redirection() {
                        headers.insert(header::LOCATION, "/elsewhere.json".parse().unwrap());
                    }
                    (answer.status, headers, answer.body).into_response()
                }
            }),
        )
        .route(
            "/elsewhere.json",
            get(move || {
                let stand_in = elsewhere.clone();
                async move {
                    stand_in.redirect_target_hits.fetch_add(1, Ordering::SeqCst);
                    set(&[jwk("redirected", 3)])
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let url = Url::parse(&format!("http://{address}/jwks.json")).unwrap();
    (stand_in, url)
}

/// A clock a test moves by hand.
#[derive(Clone)]
struct TestClock {
    base: Instant,
    offset_secs: Arc<AtomicU64>,
}

impl TestClock {
    fn new() -> Self {
        Self {
            base: Instant::now(),
            offset_secs: Arc::default(),
        }
    }
    fn advance(&self, duration: Duration) {
        self.offset_secs
            .fetch_add(duration.as_secs(), Ordering::SeqCst);
    }
    fn clock(&self) -> Clock {
        let this = self.clone();
        Arc::new(move || this.base + Duration::from_secs(this.offset_secs.load(Ordering::SeqCst)))
    }
}

fn keys(url: Url, clock: &TestClock) -> ConnectorKeys {
    ConnectorKeys::with_clock(url, KeysOptions::default(), clock.clock()).unwrap()
}

fn kids(set: &JwkSet) -> Vec<&str> {
    set.keys
        .iter()
        .filter_map(|key| key.kid.as_deref())
        .collect()
}

#[tokio::test]
async fn a_set_is_kept_for_ten_minutes_without_cache_control() {
    let (stand_in, url) = stand_in(ok(set(&[jwk("k1", 1)]))).await;
    let clock = TestClock::new();
    let keys = keys(url, &clock);

    keys.for_kid("k1").await.unwrap();
    clock.advance(Duration::from_secs(9 * 60));
    keys.for_kid("k1").await.unwrap();
    assert_eq!(stand_in.fetches(), 1);

    clock.advance(Duration::from_secs(2 * 60));
    keys.for_kid("k1").await.unwrap();
    assert_eq!(stand_in.fetches(), 2);
}

#[tokio::test]
async fn max_age_is_honoured_within_one_minute_and_one_hour() {
    for (control, kept, refetched) in [
        ("public, max-age=120", 100, 130),
        // Below the floor: kept a minute.
        ("max-age=5", 50, 70),
        // Above the ceiling: kept an hour.
        ("max-age=86400", 3500, 3700),
    ] {
        let (stand_in, url) = stand_in(Answer {
            cache_control: Some(control),
            ..ok(set(&[jwk("k1", 1)]))
        })
        .await;
        let clock = TestClock::new();
        let keys = keys(url, &clock);
        keys.for_kid("k1").await.unwrap();
        clock.advance(Duration::from_secs(kept));
        keys.for_kid("k1").await.unwrap();
        assert_eq!(stand_in.fetches(), 1, "{control}: still fresh");
        clock.advance(Duration::from_secs(refetched - kept));
        keys.for_kid("k1").await.unwrap();
        assert_eq!(stand_in.fetches(), 2, "{control}: stale");
    }
}

#[tokio::test]
async fn an_unknown_kid_refetches_early_at_most_once_a_minute() {
    let (stand_in, url) = stand_in(ok(set(&[jwk("k1", 1)]))).await;
    let clock = TestClock::new();
    let keys = keys(url, &clock);
    keys.for_kid("k1").await.unwrap();

    // Rotated: the connector now signs with k2.
    stand_in.set(ok(set(&[jwk("k1", 1), jwk("k2", 2)])));
    clock.advance(Duration::from_secs(61));
    let found = keys.for_kid("k2").await.unwrap();
    assert_eq!(kids(&found), ["k1", "k2"]);
    assert_eq!(stand_in.fetches(), 2);

    // A flood of unknown kids within the minute costs no fetch.
    for _ in 0..5 {
        keys.for_kid("forged").await.unwrap();
    }
    assert_eq!(stand_in.fetches(), 2);
    clock.advance(Duration::from_secs(61));
    keys.for_kid("forged").await.unwrap();
    assert_eq!(stand_in.fetches(), 3);
}

#[tokio::test]
async fn the_last_good_set_is_served_for_a_day_when_fetches_fail() {
    let (stand_in, url) = stand_in(ok(set(&[jwk("k1", 1)]))).await;
    let clock = TestClock::new();
    let keys = keys(url, &clock);
    keys.for_kid("k1").await.unwrap();

    stand_in.set(Answer {
        status: StatusCode::SERVICE_UNAVAILABLE,
        cache_control: None,
        body: String::new(),
    });
    clock.advance(Duration::from_secs(23 * 60 * 60));
    assert_eq!(kids(&keys.for_kid("k1").await.unwrap()), ["k1"]);

    clock.advance(Duration::from_secs(2 * 60 * 60));
    assert!(matches!(
        keys.for_kid("k1").await,
        Err(KeysError::Unavailable(_))
    ));
}

#[tokio::test]
async fn with_no_set_ever_fetched_a_failure_fails_closed() {
    let (_, url) = stand_in(Answer {
        status: StatusCode::INTERNAL_SERVER_ERROR,
        cache_control: None,
        body: String::new(),
    })
    .await;
    let clock = TestClock::new();
    assert!(matches!(
        keys(url, &clock).for_kid("k1").await,
        Err(KeysError::Unavailable(_))
    ));
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let (stand_in, url) = stand_in(Answer {
        status: StatusCode::FOUND,
        cache_control: None,
        body: String::new(),
    })
    .await;
    let clock = TestClock::new();

    assert!(keys(url, &clock).for_kid("redirected").await.is_err());
    assert_eq!(stand_in.redirect_target_hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_answer_over_64_kib_is_refused() {
    let padding = "x".repeat(70 * 1024);
    let (_, url) = stand_in(ok(
        serde_json::json!({ "keys": [jwk("k1", 1)], "padding": padding }).to_string(),
    ))
    .await;
    let clock = TestClock::new();
    assert!(keys(url, &clock).for_kid("k1").await.is_err());
}

#[tokio::test]
async fn only_ec_p256_keys_with_a_kid_are_kept() {
    let mut no_kid = jwk("x", 4);
    no_kid.as_object_mut().unwrap().remove("kid");
    let rsa = serde_json::json!({"kty": "RSA", "kid": "rsa", "n": "AQAB", "e": "AQAB"});
    let mut other_curve = jwk("p384", 5);
    other_curve["crv"] = "P-384".into();
    let (_, url) = stand_in(ok(set(&[jwk("k1", 1), no_kid, rsa, other_curve]))).await;
    let clock = TestClock::new();

    assert_eq!(
        kids(&keys(url, &clock).for_kid("k1").await.unwrap()),
        ["k1"]
    );
}

#[tokio::test]
async fn a_set_with_a_private_member_is_refused_whole() {
    let mut leaked = jwk("k2", 2);
    leaked["d"] = "c2VjcmV0".into();
    let (_, url) = stand_in(ok(set(&[jwk("k1", 1), leaked]))).await;
    let clock = TestClock::new();

    assert!(keys(url, &clock).for_kid("k1").await.is_err());
}

#[tokio::test]
async fn a_hung_connector_times_out() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    // Accepts and never answers.
    tokio::spawn(async move {
        let mut held = Vec::new();
        loop {
            if let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        }
    });
    let options = KeysOptions {
        timeout: Duration::from_millis(200),
        ..KeysOptions::default()
    };
    let keys = ConnectorKeys::new(
        Url::parse(&format!("http://{address}/jwks.json")).unwrap(),
        options,
    )
    .unwrap();

    assert!(keys.for_kid("k1").await.is_err());
}
