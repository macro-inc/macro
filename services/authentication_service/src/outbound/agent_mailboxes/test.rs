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
async fn an_agent_whose_mailbox_failed_reads_as_no_address_its_failure_and_no_message() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/internal/agent-mailboxes/user/macro%7Cada-1%40agents.macro.invalid",
        ))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "address": null,
            "notice": null,
            "setup": {
                "state": "failed",
                "reason": "mailbox_limit",
                "attempts": 2,
                "retryAt": "2026-12-02T10:00:00Z",
            },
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
    assert_eq!(
        mailbox.setup,
        TeamAgentMailboxSetup::Failed {
            reason: TeamAgentMailboxFailure::MailboxLimit,
            attempts: 2,
            retry_at: "2026-12-02T10:00:00Z".parse().unwrap(),
        }
    );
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
async fn reads_a_page_of_mail_through_the_internal_route() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/internal/agent-mailboxes/user/macro%7Cada-1%40agents.macro.invalid/messages",
        ))
        .and(wiremock::matchers::query_param("limit", "10"))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "messages": [{
                "id": "msg-1",
                "threadId": null,
                "direction": "outbound",
                "from": "ada@example.net",
                "to": ["vendor@example.com"],
                "cc": [],
                "subject": "Invoice",
                "textBody": "Attached.",
                "createdAt": "2026-11-30T09:00:00Z",
                "injectionRisk": "none",
            }],
            "nextCursor": "next",
        })))
        .expect(1)
        .mount(&server)
        .await;

    let page = mailboxes(&server)
        .await
        .messages(
            &ada(),
            &MailPageRequest {
                cursor: None,
                limit: Some(10),
            },
        )
        .await
        .unwrap();

    assert_eq!(page.next_cursor.as_deref(), Some("next"));
    assert_eq!(page.messages.len(), 1);
    assert_eq!(page.messages[0].id, "msg-1");
    assert_eq!(page.messages[0].direction, TeamAgentMailDirection::Outbound);
    assert_eq!(page.messages[0].text_body.as_deref(), Some("Attached."));
}

#[tokio::test]
async fn reads_one_message_with_its_html_body() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/internal/agent-mailboxes/user/macro%7Cada-1%40agents.macro.invalid/messages/msg-1",
        ))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "msg-1",
            "threadId": null,
            "direction": "inbound",
            "from": "vendor@example.com",
            "to": ["ada@example.net"],
            "cc": [],
            "subject": "Invoice",
            "textBody": "Attached.",
            "htmlBody": "<p>Attached.</p><blockquote>Send it?</blockquote>",
            "replylessHtmlBody": "<p>Attached.</p>",
            "createdAt": "2026-11-30T09:00:00Z",
            "injectionRisk": "none",
        })))
        .expect(1)
        .mount(&server)
        .await;

    let message = mailboxes(&server)
        .await
        .message(&ada(), "msg-1")
        .await
        .unwrap()
        .unwrap();

    assert_eq!(message.text_body.as_deref(), Some("Attached."));
    assert_eq!(
        message.html_body.as_deref(),
        Some("<p>Attached.</p><blockquote>Send it?</blockquote>")
    );
    assert_eq!(
        message.replyless_html_body.as_deref(),
        Some("<p>Attached.</p>")
    );
}
