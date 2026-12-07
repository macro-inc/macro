use macro_env::Environment;

use super::*;
use crate::config::Config;
use crate::config::test::{TestSecretManager, config_values};

/// authentication_service accepts its own key, never the shared
/// `INTERNAL_API_KEY`, as an internal caller acting for the owner: the
/// invite client sends the former.
#[tokio::test]
async fn an_invite_calls_authentication_service_with_its_own_key() {
    let config: Config = serde_json::from_value(config_values()).unwrap();
    let config = config
        .resolve_remote_secrets(Environment::Develop, &TestSecretManager)
        .await
        .unwrap();

    let invites =
        AuthAgentInvites::new(&config.authentication_service_secret_key, Arc::new(())).unwrap();

    let expected: &str = config.authentication_service_secret_key.as_ref();
    assert_ne!(expected, config.internal_api_key.as_str());
    assert_eq!(invites.key.to_str().unwrap(), expected);
    assert!(invites.key.is_sensitive());
}

#[test]
fn the_invite_routes_refusals_keep_their_kind_and_message() {
    let body = |message: &str| serde_json::json!({ "message": message }).to_string();

    assert!(matches!(
        refusal(StatusCode::FORBIDDEN, body("agent teammates aren't available for this account yet").as_bytes()),
        AgentInviteError::Refused(message) if message == "agent teammates aren't available for this account yet"
    ));
    assert!(matches!(
        refusal(
            StatusCode::CONFLICT,
            serde_json::json!({ "message": "there's no room for a computer right now", "code": "no_room" })
                .to_string()
                .as_bytes()
        ),
        AgentInviteError::Conflict(message) if message == "there's no room for a computer right now"
    ));
    assert!(matches!(
        refusal(
            StatusCode::BAD_REQUEST,
            body("the name must be 1 to 64 characters").as_bytes()
        ),
        AgentInviteError::Invalid(_)
    ));
    assert!(matches!(
        refusal(StatusCode::UNAUTHORIZED, b"unauthorized"),
        AgentInviteError::Refused(message) if message.contains("not an admin of a team")
    ));
    assert!(matches!(
        refusal(StatusCode::BAD_GATEWAY, b""),
        AgentInviteError::Upstream(message) if message.contains("502")
    ));
}
