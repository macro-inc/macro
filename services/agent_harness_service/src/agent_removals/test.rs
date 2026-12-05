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
