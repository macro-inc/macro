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

fn connections(server: &MockServer) -> CognitionAgentConnections {
    let url = DocumentCognitionServiceUrl::from_owned(server.uri());
    CognitionAgentConnections::new(&url, "internal-key".to_owned()).unwrap()
}

#[tokio::test]
async fn revokes_through_the_internal_route_with_the_internal_key() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(
            "/internal/connectors/user/macro%7Cada-1%40agents.macro.invalid",
        ))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    connections(&server).revoke_all(&ada()).await.unwrap();
}

#[tokio::test]
async fn any_other_answer_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    assert!(connections(&server).revoke_all(&ada()).await.is_err());
}

#[tokio::test]
async fn a_deleted_accounts_connections_go_through_the_deletion_route() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(
            "/internal/connectors/deleted/user/macro%7Cowner%40example.com",
        ))
        .and(header(INTERNAL_API_KEY_HEADER, "internal-key"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let url = DocumentCognitionServiceUrl::from_owned(server.uri());
    let person = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();

    CognitionDeletedAccountConnections::new(&url, "internal-key".to_owned())
        .unwrap()
        .revoke_all(&person)
        .await
        .unwrap();
}
