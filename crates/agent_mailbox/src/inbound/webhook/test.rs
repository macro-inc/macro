use std::sync::Mutex;

use axum::body::Body;
use axum::http::{HeaderValue, Request};
use tower::ServiceExt;

use super::*;
use crate::domain::models::{Arrival, Disposition};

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

    assert_eq!(
        notice(&with_message),
        Some(MailNotice {
            mailbox: ProviderMailboxId("inbox-ada".to_owned()),
            message: ProviderMessageId("msg-1".to_owned()),
        })
    );
    assert_eq!(
        notice(&with_data).map(|notice| notice.message),
        Some(ProviderMessageId("msg-2".to_owned()))
    );
    assert_eq!(notice(&sent), None);
    assert_eq!(notice(&path_like), None);
}

/// Records each notice it is handed.
#[derive(Default)]
struct Recording(Mutex<Vec<MailNotice>>);

impl MailArrivalUseCases for Recording {
    async fn mail_arrived(
        &self,
        notice: MailNotice,
        _: Option<String>,
    ) -> Result<Arrival, AgentMailboxError> {
        self.0.lock().unwrap().push(notice);
        Ok(Arrival::Recorded(Disposition::Wake))
    }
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

#[tokio::test]
async fn the_route_hands_on_only_signed_deliveries() {
    let arrivals = Arc::new(Recording::default());
    let router: Router = webhook_router(WebhookState {
        arrivals: arrivals.clone(),
        secret: WebhookSecret::new(SECRET.to_owned()),
    });

    let signed = router.clone().oneshot(delivery("")).await.unwrap();
    let forged = router.oneshot(delivery("sha256=00ff")).await.unwrap();

    assert_eq!(signed.status(), StatusCode::NO_CONTENT);
    assert_eq!(forged.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        *arrivals.0.lock().unwrap(),
        vec![MailNotice {
            mailbox: ProviderMailboxId("inbox-ada".to_owned()),
            message: ProviderMessageId("msg-1".to_owned()),
        }]
    );
}
