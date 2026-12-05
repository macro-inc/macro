use serde_json::json;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::domain::models::LocalPart;

const API_KEY: &str = "dse_test";

async fn adapter() -> (MockServer, DeadSimple) {
    let server = MockServer::start().await;
    let adapter = DeadSimple::new(
        &server.uri(),
        ApiKey::new(API_KEY.to_owned()),
        MailboxOwner::of(macro_service_urls::macro_env::Environment::Develop),
    )
    .unwrap();
    (server, adapter)
}

fn inbox_id() -> ProviderMailboxId {
    ProviderMailboxId("0193a1b2-0000-7000-8000-000000000001".to_owned())
}

fn create_request() -> CreateMailbox {
    CreateMailbox {
        idempotency_key: Uuid::from_u128(7),
        local_part: LocalPart::from_name("Nova"),
        display_name: Some("Nova".to_owned()),
    }
}

#[tokio::test]
async fn creates_an_inbox_with_the_key_and_idempotency_key() {
    let (server, adapter) = adapter().await;
    Mock::given(method("POST"))
        .and(path("/v1/inboxes"))
        .and(header(
            "authorization",
            format!("Bearer {API_KEY}").as_str(),
        ))
        .and(header(
            "idempotency-key",
            Uuid::from_u128(7).to_string().as_str(),
        ))
        .and(body_json(
            json!({"local_part": "nova", "display_name": "Nova", "tags": ["macro-env:dev"]}),
        ))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "data": {"inbox_id": inbox_id().0, "email": "nova@example.net", "status": "active"}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let created = adapter.create_mailbox(&create_request()).await.unwrap();

    assert_eq!(
        created,
        ProvisionedMailbox {
            id: inbox_id(),
            address: "nova@example.net".to_owned(),
        }
    );
}

#[tokio::test]
async fn a_create_conflict_is_a_taken_address_only_when_the_provider_says_so() {
    let (server, adapter) = adapter().await;
    Mock::given(method("POST"))
        .and(path("/v1/inboxes"))
        .respond_with(
            ResponseTemplate::new(409)
                .set_body_json(json!({"error": {"code": "address_taken", "message": "taken"}})),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/inboxes"))
        .respond_with(
            ResponseTemplate::new(409)
                .set_body_json(json!({"error": {"code": "request_in_flight", "message": "busy"}})),
        )
        .mount(&server)
        .await;

    let taken = adapter.create_mailbox(&create_request()).await;
    let in_flight = adapter.create_mailbox(&create_request()).await;

    assert!(matches!(taken, Err(ProviderError::AddressTaken)));
    assert!(matches!(in_flight, Err(ProviderError::Unavailable)));
}

#[tokio::test]
async fn a_payment_request_is_a_refused_key_and_never_paid() {
    let (server, adapter) = adapter().await;
    Mock::given(method("POST"))
        .and(path("/v1/inboxes"))
        .respond_with(ResponseTemplate::new(402))
        .mount(&server)
        .await;

    let created = adapter.create_mailbox(&create_request()).await;

    assert!(matches!(created, Err(ProviderError::KeyRefused)));
}

#[tokio::test]
async fn sends_under_the_idempotency_key_and_maps_the_send_cap() {
    let (server, adapter) = adapter().await;
    Mock::given(method("POST"))
        .and(path(format!("/v1/inboxes/{}/messages", inbox_id().0)))
        .and(header(
            "idempotency-key",
            Uuid::from_u128(3).to_string().as_str(),
        ))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "data": {"message_id": "msg-1", "thread_id": "thread-1", "status": "sent"}
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("/v1/inboxes/{}/messages", inbox_id().0)))
        .and(header(
            "idempotency-key",
            Uuid::from_u128(4).to_string().as_str(),
        ))
        .respond_with(ResponseTemplate::new(429))
        .mount(&server)
        .await;
    let message = OutgoingMessage {
        to: vec!["someone@example.com".to_owned()],
        cc: vec![],
        subject: "Hi".to_owned(),
        text_body: "Hello".to_owned(),
    };

    let sent = adapter
        .send(&inbox_id(), &message, Uuid::from_u128(3))
        .await
        .unwrap();
    let capped = adapter
        .send(&inbox_id(), &message, Uuid::from_u128(4))
        .await;

    assert_eq!(
        sent,
        SentMessage {
            id: ProviderMessageId("msg-1".to_owned()),
            thread_id: Some("thread-1".to_owned()),
        }
    );
    assert!(matches!(capped, Err(ProviderError::SendLimit)));
}

#[tokio::test]
async fn reads_a_message_with_its_html_body_as_the_provider_sent_it() {
    let (server, adapter) = adapter().await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/inboxes/{}/messages/msg-1", inbox_id().0)))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "message_id": "msg-1",
                "inbox_id": inbox_id().0,
                "thread_id": "thread-1",
                "direction": "inbound",
                "from_email": "digest@example.com",
                "to": ["nova@example.net"],
                "subject": "Weekly digest",
                "text_body": "Spend is up.",
                "html_body": "<table><tr><td>Spend is <b>up</b>.</td></tr></table>",
                "latest_reply": "Spend is up.",
                "attachments": [{"attachment_id": "att-1", "filename": "logo.png", "inline": true, "content_id": "logo"}],
                "created_at": "2026-12-01T16:20:00Z",
                "injection_risk": "none",
                "headers": {}
            }
        })))
        .mount(&server)
        .await;

    let message = adapter
        .read_message(&inbox_id(), &ProviderMessageId("msg-1".to_owned()))
        .await
        .unwrap();

    assert_eq!(message.text_body.as_deref(), Some("Spend is up."));
    assert_eq!(
        message.html_body.as_deref(),
        Some("<table><tr><td>Spend is <b>up</b>.</td></tr></table>")
    );
}

#[tokio::test]
async fn a_received_message_without_a_scan_verdict_reads_as_high_risk() {
    let (server, adapter) = adapter().await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/inboxes/{}/messages/msg-1", inbox_id().0)))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "message_id": "msg-1",
                "inbox_id": inbox_id().0,
                "thread_id": "thread-1",
                "direction": "inbound",
                "from_email": "someone@example.com",
                "to": ["nova@example.net"],
                "subject": "Hello",
                "text_body": "Hi there.",
                "created_at": "2026-12-01T16:20:00Z",
                "headers": {}
            }
        })))
        .mount(&server)
        .await;

    let message = adapter
        .read_message(&inbox_id(), &ProviderMessageId("msg-1".to_owned()))
        .await
        .unwrap();

    assert_eq!(message.injection_risk, InjectionRisk::High);
}

#[tokio::test]
async fn a_sent_message_without_a_scan_verdict_reads_as_no_risk() {
    let (server, adapter) = adapter().await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/inboxes/{}/messages/msg-2", inbox_id().0)))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": {
                "message_id": "msg-2",
                "inbox_id": inbox_id().0,
                "thread_id": "thread-1",
                "direction": "outbound",
                "from_email": "nova@example.net",
                "to": ["someone@example.com"],
                "subject": "Re: Hello",
                "text_body": "Hello back.",
                "created_at": "2026-12-01T16:25:00Z",
                "headers": {}
            }
        })))
        .mount(&server)
        .await;

    let message = adapter
        .read_message(&inbox_id(), &ProviderMessageId("msg-2".to_owned()))
        .await
        .unwrap();

    assert_eq!(message.injection_risk, InjectionRisk::None);
}

#[tokio::test]
async fn deleting_an_inbox_already_gone_succeeds() {
    let (server, adapter) = adapter().await;
    Mock::given(method("DELETE"))
        .and(path(format!("/v1/inboxes/{}", inbox_id().0)))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;

    adapter.delete_mailbox(&inbox_id()).await.unwrap();
}

#[test]
fn only_the_real_api_is_live() {
    assert_eq!(
        DeadSimple::vendor_mode("https://api.deadsimple.email/"),
        VendorMode::Live
    );
    assert_eq!(
        DeadSimple::vendor_mode("https://api.deadsimple.email:443"),
        VendorMode::Live
    );
    assert_eq!(
        DeadSimple::vendor_mode("http://agent-mailbox-fake-vendor:8080"),
        VendorMode::Fake
    );
}
