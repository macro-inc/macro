use std::sync::Mutex;

use axum::body::Body;
use axum::http::{HeaderValue, Request};
use opentelemetry::metrics::MeterProvider as _;
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, SdkMeterProvider};
use tower::ServiceExt;

use super::*;
use agent_mailbox_core::models::{Arrival, Disposition};

const SECRET: &str = "4f3c2a1b4f3c2a1b4f3c2a1b4f3c2a1b4f3c2a1b4f3c2a1b4f3c2a1b4f3c2a1b";
const BODY: &str = r#"{"id":"evt_1","event":"message.received","inbox_id":"inbox-ada","message":{"message_id":"msg-1","from":"person@example.com","subject":"Hello"}}"#;

fn now() -> DateTime<Utc> {
    "2026-12-01T10:00:00Z".parse().unwrap()
}

fn sign(secret: &str, timestamp: &str, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("{timestamp}.{body}").as_bytes());
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

fn headers(timestamp: &str, signature: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(TIMESTAMP_HEADER, HeaderValue::from_str(timestamp).unwrap());
    headers.insert(SIGNATURE_HEADER, HeaderValue::from_str(signature).unwrap());
    headers
}

#[test]
fn a_signed_fresh_delivery_verifies() {
    let timestamp = now().timestamp().to_string();
    let signature = sign(SECRET, &timestamp, BODY);

    let verified = verify(
        &WebhookSecret::new(SECRET.to_owned()),
        &headers(&timestamp, &signature),
        BODY.as_bytes(),
        now(),
    );

    assert_eq!(verified, Ok(()));
}

#[test]
fn a_wrong_secret_an_altered_body_or_an_old_delivery_is_refused() {
    let secret = WebhookSecret::new(SECRET.to_owned());
    let timestamp = now().timestamp().to_string();
    let signature = sign(SECRET, &timestamp, BODY);
    let old = (now().timestamp() - REPLAY_WINDOW_SECONDS - 1).to_string();
    let future = (now().timestamp() + REPLAY_WINDOW_SECONDS + 1).to_string();
    let altered = BODY.replace("msg-1", "msg-2");

    assert_eq!(
        verify(
            &WebhookSecret::new("another".to_owned()),
            &headers(&timestamp, &signature),
            BODY.as_bytes(),
            now()
        ),
        Err(Refusal::BadSignature)
    );
    assert_eq!(
        verify(
            &secret,
            &headers(&timestamp, &signature),
            altered.as_bytes(),
            now()
        ),
        Err(Refusal::BadSignature)
    );
    assert_eq!(
        verify(
            &secret,
            &headers(&old, &sign(SECRET, &old, BODY)),
            BODY.as_bytes(),
            now()
        ),
        Err(Refusal::Stale)
    );
    assert_eq!(
        verify(
            &secret,
            &headers(&future, &sign(SECRET, &future, BODY)),
            BODY.as_bytes(),
            now()
        ),
        Err(Refusal::Stale)
    );
    assert_eq!(
        verify(
            &secret,
            &headers(&timestamp, "v1=abc"),
            BODY.as_bytes(),
            now()
        ),
        Err(Refusal::Malformed)
    );
    assert_eq!(
        verify(&secret, &HeaderMap::new(), BODY.as_bytes(), now()),
        Err(Refusal::Malformed)
    );
}

#[test]
fn an_empty_secret_verifies_nothing() {
    let timestamp = now().timestamp().to_string();

    let verified = verify(
        &WebhookSecret::new(String::new()),
        &headers(&timestamp, &sign("", &timestamp, BODY)),
        BODY.as_bytes(),
        now(),
    );

    assert_eq!(verified, Err(Refusal::BadSignature));
}

#[test]
fn a_notice_is_read_from_either_documented_shape_and_only_for_received_mail() {
    let with_message: serde_json::Value = serde_json::from_str(BODY).unwrap();
    let with_data = serde_json::json!({
        "id": "evt_2",
        "event": "message.received",
        "data": {"inbox_id": "inbox-ada", "message_id": "msg-2"},
    });
    let sent = serde_json::json!({
        "event": "message.sent",
        "inbox_id": "inbox-ada",
        "message": {"message_id": "msg-3"},
    });
    let path_like = serde_json::json!({
        "event": "message.received",
        "inbox_id": "inbox-ada",
        "message": {"message_id": "../inboxes/other"},
    });

    let no_mailbox = serde_json::json!({
        "event": "message.received",
        "message": {"message_id": "msg-4"},
    });
    let no_message = serde_json::json!({
        "event": "message.received",
        "inbox_id": "inbox-ada",
    });

    assert_eq!(
        notice(&with_message),
        Ok(Some(MailNotice {
            mailbox: ProviderMailboxId("inbox-ada".to_owned()),
            message: ProviderMessageId("msg-1".to_owned()),
        }))
    );
    assert_eq!(
        notice(&with_data).map(|notice| notice.map(|notice| notice.message)),
        Ok(Some(ProviderMessageId("msg-2".to_owned())))
    );
    assert_eq!(notice(&sent), Ok(None));
    assert_eq!(notice(&path_like), Err(MalformedNotice::InvalidMessage));
    assert_eq!(notice(&no_mailbox), Err(MalformedNotice::MissingMailbox));
    assert_eq!(notice(&no_message), Err(MalformedNotice::MissingMessage));
}

/// Records each notice it is handed and answers with `answer`.
struct Recording {
    notices: Mutex<Vec<MailNotice>>,
    answer: Arrival,
}

impl Recording {
    fn answering(answer: Arrival) -> Self {
        Self {
            notices: Mutex::new(Vec::new()),
            answer,
        }
    }
}

impl MailArrivalUseCases for Recording {
    async fn mail_arrived(
        &self,
        notice: MailNotice,
        _: Option<String>,
    ) -> Result<Arrival, AgentMailboxError> {
        self.notices.lock().unwrap().push(notice);
        Ok(self.answer)
    }
}

/// A meter provider whose exports `delivery_counts` reads back.
fn recording_meter() -> (SdkMeterProvider, InMemoryMetricExporter) {
    let exporter = InMemoryMetricExporter::default();
    let provider = SdkMeterProvider::builder()
        .with_periodic_exporter(exporter.clone())
        .build();
    (provider, exporter)
}

/// The [`DELIVERIES`] points last exported, as sorted `(outcome, count)`.
fn delivery_counts(
    provider: &SdkMeterProvider,
    exporter: &InMemoryMetricExporter,
) -> Vec<(String, u64)> {
    provider.force_flush().unwrap();
    let exported = exporter.get_finished_metrics().unwrap();
    let Some(metric) = exported
        .iter()
        .rev()
        .flat_map(|resource| resource.scope_metrics())
        .flat_map(|scope| scope.metrics())
        .find(|metric| metric.name() == DELIVERIES)
    else {
        return Vec::new();
    };
    let AggregatedMetrics::U64(MetricData::Sum(sum)) = metric.data() else {
        panic!("a u64 counter; got {:?}", metric.data());
    };
    let mut rows: Vec<_> = sum
        .data_points()
        .map(|point| {
            let outcome = point
                .attributes()
                .find(|attribute| attribute.key.as_str() == "outcome")
                .unwrap()
                .value
                .to_string();
            (outcome, point.value())
        })
        .collect();
    rows.sort();
    rows
}

fn delivery(signature: &str) -> Request<Body> {
    let timestamp = Utc::now().timestamp().to_string();
    let signature = if signature.is_empty() {
        sign(SECRET, &timestamp, BODY)
    } else {
        signature.to_owned()
    };
    Request::post("/")
        .header(TIMESTAMP_HEADER, timestamp)
        .header(SIGNATURE_HEADER, signature)
        .header("content-type", "application/json")
        .body(Body::from(BODY))
        .unwrap()
}

fn signed_delivery(body: &'static str) -> Request<Body> {
    let timestamp = Utc::now().timestamp().to_string();
    let signature = sign(SECRET, &timestamp, body);
    Request::post("/")
        .header(TIMESTAMP_HEADER, timestamp)
        .header(SIGNATURE_HEADER, signature)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap()
}

#[tokio::test]
async fn a_signed_received_mail_delivery_naming_no_message_is_refused_and_counted() {
    let arrivals = Arc::new(Recording::answering(Arrival::Recorded(Disposition::Wake)));
    let (provider, exporter) = recording_meter();
    let router: Router = webhook_router(WebhookState::with_meter(
        arrivals.clone(),
        WebhookSecret::new(SECRET.to_owned()),
        &provider.meter("test"),
    ));

    let response = router
        .oneshot(signed_delivery(
            r#"{"id":"evt_5","event":"message.received","inbox_id":"inbox-ada","message":{}}"#,
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(arrivals.notices.lock().unwrap().is_empty());
    assert_eq!(
        delivery_counts(&provider, &exporter),
        vec![("malformed".to_owned(), 1)]
    );
}

#[tokio::test]
async fn the_route_hands_on_only_signed_deliveries() {
    let arrivals = Arc::new(Recording::answering(Arrival::Recorded(Disposition::Wake)));
    let (provider, exporter) = recording_meter();
    let router: Router = webhook_router(WebhookState::with_meter(
        arrivals.clone(),
        WebhookSecret::new(SECRET.to_owned()),
        &provider.meter("test"),
    ));

    let signed = router.clone().oneshot(delivery("")).await.unwrap();
    let forged = router.oneshot(delivery("sha256=00ff")).await.unwrap();

    assert_eq!(signed.status(), StatusCode::NO_CONTENT);
    assert_eq!(forged.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        *arrivals.notices.lock().unwrap(),
        vec![MailNotice {
            mailbox: ProviderMailboxId("inbox-ada".to_owned()),
            message: ProviderMessageId("msg-1".to_owned()),
        }]
    );
    assert_eq!(
        delivery_counts(&provider, &exporter),
        vec![("recorded".to_owned(), 1), ("refused".to_owned(), 1)]
    );
}

#[tokio::test]
async fn mail_for_another_environments_mailbox_is_acknowledged_and_counted() {
    let arrivals = Arc::new(Recording::answering(Arrival::UnknownMailbox));
    let (provider, exporter) = recording_meter();
    let router: Router = webhook_router(WebhookState::with_meter(
        arrivals,
        WebhookSecret::new(SECRET.to_owned()),
        &provider.meter("test"),
    ));

    let first = router.clone().oneshot(delivery("")).await.unwrap();
    let second = router.oneshot(delivery("")).await.unwrap();

    assert_eq!(
        (first.status(), second.status()),
        (StatusCode::NO_CONTENT, StatusCode::NO_CONTENT),
        "a 2xx, so the provider never counts it toward turning the webhook off"
    );
    assert_eq!(
        delivery_counts(&provider, &exporter),
        vec![("unknown_mailbox".to_owned(), 2)]
    );
}
