use macro_authorization::INTERNAL_API_KEY_HEADER;
use macro_user_id::cowlike::CowLike;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|ada-1@agents.macro.invalid")
        .unwrap()
        .into_owned()
}

async fn mailboxes(server: &MockServer) -> EmailServiceAgentMailboxes {
    let url = EmailServiceUrl::from_owned(server.uri());
    EmailServiceAgentMailboxes::new(&url, "internal-key".to_owned()).unwrap()
}

#[tokio::test]
async fn releases_through_the_internal_route_with_the_internal_key() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(
            "/internal/agent-mailboxes/user/macro%7Cada-1%40agents.macro.invalid",
        ))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    mailboxes(&server).await.release(&ada()).await.unwrap();
}

#[tokio::test]
async fn any_other_answer_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;

    let released = mailboxes(&server).await.release(&ada()).await;

    assert!(released.is_err());
}

#[tokio::test]
async fn an_agent_without_a_mailbox_reads_as_no_address_and_no_message() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/internal/agent-mailboxes/user/macro%7Cada-1%40agents.macro.invalid",
        ))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "address": null,
            "notice": null,
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(
            "/internal/agent-mailboxes/user/macro%7Cada-1%40agents.macro.invalid/messages/msg-1",
        ))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "code": "not_found",
            "message": "not found",
        })))
        .expect(1)
        .mount(&server)
        .await;
    let mailboxes = mailboxes(&server).await;

    let mailbox = AgentMailboxReader::mailbox(&mailboxes, &ada())
        .await
        .unwrap();
    let message = mailboxes.message(&ada(), "msg-1").await.unwrap();

    assert_eq!(mailbox.address, None);
    assert_eq!(message, None);
}

/// A route that isn't deployed answers a bare 404, which must never read as
/// "no mailbox" or "no such message".
#[tokio::test]
async fn a_bare_404_is_an_outage_not_an_empty_mailbox() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404))
        .expect(3)
        .mount(&server)
        .await;
    let mailboxes = mailboxes(&server).await;

    let mailbox = AgentMailboxReader::mailbox(&mailboxes, &ada()).await;
    let page = mailboxes
        .messages(&ada(), &MailPageRequest::default())
        .await;
    let message = mailboxes.message(&ada(), "msg-1").await;

    assert!(matches!(mailbox, Err(TeamAgentError::MailUnavailable(_))));
    assert!(matches!(page, Err(TeamAgentError::MailUnavailable(_))));
    assert!(matches!(message, Err(TeamAgentError::MailUnavailable(_))));
}

#[tokio::test]
async fn reads_a_page_of_indexed_mail_and_one_message_through_the_internal_routes() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/internal/agent-mailboxes/user/macro%7Cada-1%40agents.macro.invalid/messages",
        ))
        .and(wiremock::matchers::query_param(
            "cursor",
            "1796203800123456.msg-0",
        ))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "messages": [
                {
                    "messageId": "msg-1",
                    "threadId": null,
                    "direction": "outbound",
                    "from": "ada@example.net",
                    "to": ["vendor@example.com"],
                    "cc": [],
                    "subject": "Invoice",
                    "preview": "Attached.",
                    "textBody": null,
                    "at": "2026-11-30T09:00:00Z",
                    "injectionRisk": "none",
                },
                {
                    "messageId": "msg-2",
                    "threadId": "thread-2",
                    "direction": "inbound",
                    "from": "vendor@example.com",
                    "to": ["ada@example.net"],
                    "cc": [],
                    "subject": "Blank",
                    "preview": "",
                    "textBody": null,
                    "at": "2026-11-29T09:00:00Z",
                    "injectionRisk": "low",
                },
            ],
            "nextCursor": "1796203800000000.msg-2",
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(
            "/internal/agent-mailboxes/user/macro%7Cada-1%40agents.macro.invalid/messages/msg-1",
        ))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "messageId": "msg-1",
            "threadId": null,
            "direction": "outbound",
            "from": "ada@example.net",
            "to": ["vendor@example.com"],
            "cc": [],
            "subject": "Invoice",
            "preview": "Attached.",
            "textBody": "Attached.\nThanks",
            "at": "2026-11-30T09:00:00Z",
            "injectionRisk": "none",
        })))
        .expect(1)
        .mount(&server)
        .await;
    let mailboxes = mailboxes(&server).await;

    let page = mailboxes
        .messages(
            &ada(),
            &MailPageRequest {
                cursor: Some("1796203800123456.msg-0".to_owned()),
            },
        )
        .await
        .unwrap();
    let message = mailboxes.message(&ada(), "msg-1").await.unwrap().unwrap();

    let at = "2026-11-30T09:00:00Z".parse().unwrap();
    assert_eq!(page.next_cursor.as_deref(), Some("1796203800000000.msg-2"));
    assert_eq!(
        page.messages[0],
        TeamAgentMailSummary {
            id: "msg-1".to_owned(),
            thread_id: None,
            direction: TeamAgentMailDirection::Outbound,
            from: "ada@example.net".to_owned(),
            to: vec!["vendor@example.com".to_owned()],
            cc: vec![],
            subject: "Invoice".to_owned(),
            preview: Some("Attached.".to_owned()),
            created_at: Some(at),
        }
    );
    assert_eq!(page.messages[1].preview, None, "a blank preview is none");
    assert_eq!(
        message,
        TeamAgentMail {
            id: "msg-1".to_owned(),
            thread_id: None,
            direction: TeamAgentMailDirection::Outbound,
            from: "ada@example.net".to_owned(),
            to: vec!["vendor@example.com".to_owned()],
            cc: vec![],
            subject: "Invoice".to_owned(),
            text_body: Some("Attached.\nThanks".to_owned()),
            created_at: Some(at),
        }
    );
}

/// A cursor the index never made is the caller's mistake, not an outage.
#[tokio::test]
async fn a_refused_cursor_is_an_invalid_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "code": "invalid",
            "message": "invalid cursor",
        })))
        .expect(1)
        .mount(&server)
        .await;

    let page = mailboxes(&server)
        .await
        .messages(
            &ada(),
            &MailPageRequest {
                cursor: Some("next".to_owned()),
            },
        )
        .await;

    assert!(matches!(page, Err(TeamAgentError::InvalidMailPage)));
}

/// A message the index holds without a body is read from the provider on its
/// first open; when the provider is down that read is an outage, never a
/// message with an empty body.
#[tokio::test]
async fn a_message_whose_body_the_provider_cannot_fill_is_unavailable() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/internal/agent-mailboxes/user/macro%7Cada-1%40agents.macro.invalid/messages/msg-1",
        ))
        .respond_with(ResponseTemplate::new(503).set_body_json(serde_json::json!({
            "code": "provider_unavailable",
            "message": "provider unavailable",
        })))
        .expect(1)
        .mount(&server)
        .await;

    let message = mailboxes(&server).await.message(&ada(), "msg-1").await;

    assert!(matches!(message, Err(TeamAgentError::MailUnavailable(_))));
}
