use macro_authorization_inbound::INTERNAL_API_KEY_HEADER;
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
