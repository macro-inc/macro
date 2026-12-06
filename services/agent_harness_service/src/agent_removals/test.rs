use macro_env::Environment;

use super::*;
use crate::config::Config;
use crate::config::test::{TestSecretManager, config_values};

/// authentication_service's internal routes take its own key, never the
/// shared `INTERNAL_API_KEY`: the removal client sends the former.
#[tokio::test]
async fn removal_calls_authentication_service_with_its_own_key() {
    let config: Config = serde_json::from_value(config_values()).unwrap();
    let config = config
        .resolve_remote_secrets(Environment::Develop, &TestSecretManager)
        .await
        .unwrap();

    let removals = AuthAgentRemovals::new(&config.authentication_service_secret_key).unwrap();

    let expected: &str = config.authentication_service_secret_key.as_ref();
    assert_ne!(expected, config.internal_api_key.as_str());
    assert_eq!(removals.key.to_str().unwrap(), expected);
}

#[test]
fn a_computer_held_by_a_runtime_update_is_busy_not_an_upstream_failure() {
    let busy = serde_json::json!({
        "message": "a runtime update or recovery is holding the agent's computer; try again shortly",
        "code": "computer_busy",
    })
    .to_string();
    assert!(matches!(
        refusal(StatusCode::CONFLICT, busy.as_bytes()),
        TeamAgentError::ComputerBusy
    ));

    // Another conflict, or the code on another status, stays internal.
    let confirming = serde_json::json!({
        "message": "the agent's computer purchase is still confirming; try again in a minute",
    })
    .to_string();
    assert!(matches!(
        refusal(StatusCode::CONFLICT, confirming.as_bytes()),
        TeamAgentError::Internal(_)
    ));
    assert!(matches!(
        refusal(StatusCode::INTERNAL_SERVER_ERROR, busy.as_bytes()),
        TeamAgentError::Internal(_)
    ));
    assert!(matches!(
        refusal(StatusCode::CONFLICT, b"not json"),
        TeamAgentError::Internal(_)
    ));
    assert!(matches!(
        refusal(StatusCode::NOT_FOUND, b""),
        TeamAgentError::NotFound
    ));
}
