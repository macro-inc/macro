use super::*;
use std::sync::Arc;

#[test]
fn gemini_4_catalog_requires_explicit_enablement_and_a_dedicated_key() {
    let mut values = config_values();
    values["ENABLE_GEMINI_4_MODELS"] = serde_json::json!(true);
    let config: Config = serde_json::from_value(values.clone()).unwrap();
    assert!(config.gemini_4_api_key().is_none());

    values["GOOGLE_GEMINI_FRONTIER_API_KEY"] = serde_json::json!(" ");
    let config: Config = serde_json::from_value(values.clone()).unwrap();
    assert!(config.gemini_4_api_key().is_none());

    values["GOOGLE_GEMINI_FRONTIER_API_KEY"] = serde_json::json!("fixture-frontier");
    for env in ["dev", "prod"] {
        values["ENVIRONMENT"] = serde_json::json!(env);
        let config: Config = serde_json::from_value(values.clone()).unwrap();
        assert_eq!(config.gemini_4_api_key(), Some("fixture-frontier"));
    }

    values["ENVIRONMENT"] = serde_json::json!("local");
    let config: Config = serde_json::from_value(values.clone()).unwrap();
    assert!(config.gemini_4_api_key().is_none());

    values["ENVIRONMENT"] = serde_json::json!("prod");
    values
        .as_object_mut()
        .unwrap()
        .remove("ENABLE_GEMINI_4_MODELS");
    let config: Config = serde_json::from_value(values).unwrap();
    assert!(config.gemini_4_api_key().is_none());
}

#[test]
fn gemini_4_carbon_stays_unavailable_until_its_seeded_rate_is_effective() {
    let november = chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    let december = chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    assert!(!Config::gemini_4_carbon_standard_rate_started(november));
    assert!(Config::gemini_4_carbon_standard_rate_started(december));
}

pub(crate) struct TestSecretManager;

impl secretsmanager_client::SecretManager for TestSecretManager {
    type Err = std::io::Error;

    async fn get_secret_value<T: AsRef<str> + Send>(
        &self,
        secret_name: T,
    ) -> Result<Arc<str>, Self::Err> {
        if secret_name.as_ref() == "auth-secret-name" {
            Ok(Arc::from("resolved-auth-key"))
        } else {
            Ok(Arc::from(secret_name.as_ref()))
        }
    }
}

/// The local development certificate, as an internal gRPC identity for
/// tests (not a secret: see `infra/local/certs/README.md`).
pub(crate) const INTERNAL_RPC_TEST_CERTIFICATE: &str =
    include_str!("../../../../infra/local/certs/localhost.pem");
/// The private key of [`INTERNAL_RPC_TEST_CERTIFICATE`].
pub(crate) const INTERNAL_RPC_TEST_PRIVATE_KEY: &str =
    include_str!("../../../../infra/local/certs/localhost-key.pem");

/// A client of the authentication service's internal API that never
/// reaches it: nothing listens at its address in tests. Call it inside a
/// tokio runtime.
pub(crate) fn auth_rpc_client() -> authentication_service_rpc::client::AuthRpcClient {
    let config: Config = serde_json::from_value(config_values()).unwrap();
    config.auth_rpc_client().unwrap()
}

pub(crate) fn config_values() -> serde_json::Value {
    let mut values = serde_json::json!({
        "ENVIRONMENT": "dev",
        "FUSIONAUTH_BASE_URL": "https://example.com",
        "FUSIONAUTH_CLIENT_ID": "client-id",
        "FUSIONAUTH_API_KEY_SECRET_KEY": "fusionauth-api-key",
        "FUSIONAUTH_CLIENT_SECRET_KEY": "fusionauth-client-secret",
        "GOOGLE_CLIENT_ID": "google-client-id",
        "GOOGLE_CLIENT_SECRET_KEY": "google-client-secret",
        "OPENAI_DOMAIN_VERIFICATION_TOKEN": "test-token",
        "AUTHENTICATION_SERVICE_SECRET_KEY": "auth-secret-name",
        "AI_USAGE_FREE_INCLUDED_ALLOWANCE_CENTS": 500,
        "AI_USAGE_INCLUDED_ALLOWANCE_CENTS": 2000,
        "AI_USAGE_BUSINESS_INCLUDED_ALLOWANCE_CENTS": 6000,
        "AI_USAGE_MAX_INCLUDED_ALLOWANCE_CENTS": 10000,
        "AI_USAGE_OVERAGE_MARKUP_PERCENT": 5,
        "KAFKA_BROKERS": "localhost:9092",
        "DATABASE_URL": "postgres://user:password@localhost:5432/macrodb",
        "REDIS_URI": "redis://localhost:6379",
        "MCP_OAUTH_KMS_KEY_ID": "test-kms-id",
        "AGENT_BROWSER_PROXY_KMS_KEY_ID": "test-kms-id",
        "HARNESS_BOT_ID": "00000000-0000-0000-0000-000000000001",
        "INTERNAL_API_KEY": "test-key",
        "DOCUMENT_STORAGE_SERVICE_AUTH_KEY": "test-key",
        "MACRO_API_TOKEN_PRIVATE_SECRET_KEY": "signing-secret-name",
        "MACRO_API_TOKEN_ISSUER": "test-issuer",
        "AGENT_SESSION_CHANGES_BUCKET": "test-bucket",
        "TEAMMATE_RUNTIME_BUCKET": "test-bucket",
        "GITHUB_PULL_REQUEST_PATCH_BUCKET": "test-bucket",
        "GITHUB_SYNC_APP_CLIENT_ID": "github-client-id",
        "GITHUB_SYNC_APP_PEM_SECRET_KEY": "github-secret-name",
        "REPO_STORAGE_ROOT": "/data/agent-git",
        "MAX_REPO_SIZE_BYTES": 524288000,
        "PUSHES_PER_MINUTE": 30,
        "LIVEKIT_API_KEY": "livekit-key",
        "LIVEKIT_API_SECRET": "livekit-secret",
        "OPENAI_API_KEY": "openai-key",
        "GOOGLE_GENERATIVE_AI_API_KEY": "gemini-key",
        "FIREWORK_API_KEY": "firework-key",
        "CAPSOLVER_API_KEY": "capsolver-key",
        "TEAMMATES_OPERATOR_KEY": "operator-key"
    });
    values["INTERNAL_RPC_CERTIFICATE"] = INTERNAL_RPC_TEST_CERTIFICATE.into();
    values["INTERNAL_RPC_PRIVATE_KEY"] = INTERNAL_RPC_TEST_PRIVATE_KEY.into();
    values["INTERNAL_RPC_CA_BUNDLE"] = INTERNAL_RPC_TEST_CERTIFICATE.into();
    values
}

#[test]
fn authentication_key_is_required_with_billing_disabled_or_enabled() {
    for billing in [false, true] {
        let mut values = config_values();
        values["ENABLE_AI_USAGE_BILLING"] = serde_json::json!(billing);
        values
            .as_object_mut()
            .unwrap()
            .remove("AUTHENTICATION_SERVICE_SECRET_KEY");
        let error = serde_json::from_value::<Config>(values).err().unwrap();
        assert!(
            error
                .to_string()
                .contains("AUTHENTICATION_SERVICE_SECRET_KEY")
        );

        let mut values = config_values();
        values["ENABLE_AI_USAGE_BILLING"] = serde_json::json!(billing);
        values["AUTHENTICATION_SERVICE_SECRET_KEY"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<Config>(values).is_err());
    }
}

// The client's lazy channel spawns its worker, so it needs a runtime.
#[tokio::test]
async fn the_internal_rpc_identity_is_required_and_builds_the_auth_client() {
    auth_rpc_client();
    for key in [
        "INTERNAL_RPC_CERTIFICATE",
        "INTERNAL_RPC_PRIVATE_KEY",
        "INTERNAL_RPC_CA_BUNDLE",
    ] {
        let mut values = config_values();
        values.as_object_mut().unwrap().remove(key);
        let error = serde_json::from_value::<Config>(values).err().unwrap();
        assert!(error.to_string().contains(key), "{key} must be required");
    }

    let mut values = config_values();
    values["INTERNAL_RPC_PRIVATE_KEY"] = serde_json::json!("not a key");
    let config: Config = serde_json::from_value(values).unwrap();
    assert!(config.auth_rpc_client().is_err());
}

#[test]
fn settlement_requests_require_billing_enabled() {
    use ai_billing_outbound::composition::SettlementRoute;

    let config: Config = serde_json::from_value(config_values()).unwrap();
    assert!(matches!(config.settlement_route(()), SettlementRoute::Off));

    let mut values = config_values();
    values["ENABLE_AI_USAGE_BILLING"] = serde_json::json!(true);
    let config: Config = serde_json::from_value(values).unwrap();
    assert!(matches!(
        config.settlement_route(()),
        SettlementRoute::AuthService(())
    ));
}

#[tokio::test]
async fn authentication_key_resolves_from_secrets_manager() {
    let config: Config = serde_json::from_value(config_values()).unwrap();
    let config = config
        .resolve_remote_secrets(Environment::Develop, &TestSecretManager)
        .await
        .unwrap();
    assert_eq!(
        config.authentication_service_secret_key.as_ref(),
        "resolved-auth-key"
    );
}

#[test]
fn the_idle_timeout_defaults_to_fifteen_minutes_and_refuses_less_than_thirty_seconds() {
    let config: Config = serde_json::from_value(config_values()).unwrap();
    assert_eq!(
        config.agent_session_idle_timeout().unwrap(),
        std::time::Duration::from_secs(900)
    );

    let mut values = config_values();
    values["AGENT_SESSION_IDLE_TIMEOUT_SECS"] = serde_json::json!(30);
    let config: Config = serde_json::from_value(values).unwrap();
    assert_eq!(
        config.agent_session_idle_timeout().unwrap(),
        std::time::Duration::from_secs(30)
    );

    for too_short in [0, 29] {
        let mut values = config_values();
        values["AGENT_SESSION_IDLE_TIMEOUT_SECS"] = serde_json::json!(too_short);
        let config: Config = serde_json::from_value(values).unwrap();
        let error = config.agent_session_idle_timeout().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("AGENT_SESSION_IDLE_TIMEOUT_SECS"),
            "the error names the setting: {error}"
        );
    }
}

fn values() -> serde_json::Value {
    let mut values = serde_json::json!({
        "ENVIRONMENT": "local",
        "HARNESS_BOT_ID": "00000000-0000-0000-0000-000000000001",
        "AI_USAGE_FREE_INCLUDED_ALLOWANCE_CENTS": 500,
        "AI_USAGE_INCLUDED_ALLOWANCE_CENTS": 1500,
        "AI_USAGE_BUSINESS_INCLUDED_ALLOWANCE_CENTS": 4500,
        "AI_USAGE_MAX_INCLUDED_ALLOWANCE_CENTS": 15000,
        "AI_USAGE_OVERAGE_MARKUP_PERCENT": 25,
        "REPO_STORAGE_ROOT": "/data/agent-git",
        "MAX_REPO_SIZE_BYTES": 524288000,
        "PUSHES_PER_MINUTE": 30,
        "LIVEKIT_API_KEY": "livekit-key",
        "LIVEKIT_API_SECRET": "livekit-secret",
        "OPENAI_API_KEY": "openai-key",
        "GOOGLE_GENERATIVE_AI_API_KEY": "gemini-key",
        "FIREWORK_API_KEY": "firework-key",
        "CAPSOLVER_API_KEY": "capsolver-key",
        "TEAMMATES_OPERATOR_KEY": "operator-key"
    });
    for key in [
        "FUSIONAUTH_BASE_URL",
        "FUSIONAUTH_CLIENT_ID",
        "FUSIONAUTH_API_KEY_SECRET_KEY",
        "FUSIONAUTH_CLIENT_SECRET_KEY",
        "GOOGLE_CLIENT_ID",
        "GOOGLE_CLIENT_SECRET_KEY",
        "OPENAI_DOMAIN_VERIFICATION_TOKEN",
        "KAFKA_BROKERS",
        "DATABASE_URL",
        "REDIS_URI",
        "MCP_OAUTH_KMS_KEY_ID",
        "AGENT_BROWSER_PROXY_KMS_KEY_ID",
        "INTERNAL_API_KEY",
        "DOCUMENT_STORAGE_SERVICE_AUTH_KEY",
        "PIPEDREAM_CLIENT_ID",
        "PIPEDREAM_CLIENT_SECRET",
        "PIPEDREAM_PROJECT_ID",
        "MACRO_API_TOKEN_PRIVATE_SECRET_KEY",
        "MCP_CREDENTIALS_KEY_SECRET_NAME",
        "MACRO_API_TOKEN_ISSUER",
        "AGENT_SESSION_CHANGES_BUCKET",
        "TEAMMATE_RUNTIME_BUCKET",
        "GITHUB_PULL_REQUEST_PATCH_BUCKET",
        "GITHUB_SYNC_APP_CLIENT_ID",
        "GITHUB_SYNC_APP_PEM_SECRET_KEY",
        "AUTHENTICATION_SERVICE_SECRET_KEY",
        "INTERNAL_RPC_CERTIFICATE",
        "INTERNAL_RPC_PRIVATE_KEY",
        "INTERNAL_RPC_CA_BUNDLE",
    ] {
        values[key] = serde_json::json!("local");
    }
    values
}

// Run the real environment loader in a child process so these complete, dummy
// deployment configurations cannot race any other test's environment.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
struct FleetProbe {
    fleet_probe: Option<bool>,
}

#[test]
fn fleet_loader_process() {
    let probe: FleetProbe = macro_config::load().unwrap();
    if probe.fleet_probe != Some(true) {
        return;
    }
    let config = Config::from_env().unwrap();
    config.validate_fleet_selection().unwrap();
    // This is startup's selected-group loader. The Doppler binary shares the
    // same Config, selection validator and selected settings validators.
    config.computer_fleet().unwrap();
}

#[test]
fn production_loader_accepts_no_fleet_and_rejects_invalid_or_incomplete_selection() {
    let mut production = values();
    production["ENVIRONMENT"] = serde_json::json!("prod");
    production["FLEET_PROBE"] = serde_json::json!(true);
    assert!(
        !production
            .as_object()
            .unwrap()
            .keys()
            .any(|key| key.starts_with("COMPUTERS_"))
    );
    for (selector, succeeds) in [
        (None, true),
        (Some("disabled"), false),
        (Some(""), false),
        (Some("off"), false),
        (Some("unknown"), false),
        // Retired: attaches no fleet and needs no settings.
        (Some("incus"), true),
        (Some("firecracker"), false),
        (Some("docker"), false),
    ] {
        let mut input = production.clone();
        if let Some(selector) = selector {
            input["COMPUTERS_FLEET"] = serde_json::json!(selector);
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "config::test::fleet_loader_process",
                "--nocapture",
            ])
            .env_clear()
            // Preserve only the dynamic loader's search paths, never inherited
            // application configuration or credentials from the parent test.
            .envs(
                [
                    "LD_LIBRARY_PATH",
                    "NIX_LD",
                    "NIX_LD_LIBRARY_PATH",
                    "DYLD_LIBRARY_PATH",
                    "DYLD_FALLBACK_LIBRARY_PATH",
                ]
                .into_iter()
                .filter_map(|key| std::env::var_os(key).map(|value| (key, value))),
            )
            .env("ENVIRONMENT", "prod")
            .env("APP_SECRETS_JSON", input.to_string())
            .output()
            .unwrap();
        assert_eq!(
            output.status.success(),
            succeeds,
            "selector {selector:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn computer_fleet_settings_require_the_selected_groups() {
    let error = serde_json::from_str::<DockerFleetSettings>("{}")
        .err()
        .unwrap();
    assert!(error.to_string().contains("COMPUTERS_CONTROL_PLANE_ID"));
    let settings = serde_json::json!({
        "COMPUTERS_CONTROL_PLANE_ID": "local-test",
        "COMPUTERS_HOST_NAME": "local-docker",
        "COMPUTERS_IMAGE": "macro-box:latest",
        "COMPUTERS_AGENT_IMAGE": "macro-box-agent:latest",
        "COMPUTERS_DOCKER_NETWORK": "test-services",
        "COMPUTERS_DOCKER_ENROLLMENT_DIR": "/tmp/enrollments",
        "COMPUTERS_DOCKER_MEMORY_GB": 32
    });
    let config: DockerFleetSettings = serde_json::from_value(settings.clone()).unwrap();
    config.validate().unwrap();
    let mut missing = settings.clone();
    missing
        .as_object_mut()
        .unwrap()
        .remove("COMPUTERS_DOCKER_MEMORY_GB");
    let error = serde_json::from_value::<DockerFleetSettings>(missing)
        .err()
        .unwrap();
    assert!(error.to_string().contains("COMPUTERS_DOCKER_MEMORY_GB"));
    // No agent image is a startup failure, never the regular image.
    let mut no_agent_image = settings.clone();
    no_agent_image
        .as_object_mut()
        .unwrap()
        .remove("COMPUTERS_AGENT_IMAGE");
    let error = serde_json::from_value::<DockerFleetSettings>(no_agent_image)
        .err()
        .unwrap();
    assert!(error.to_string().contains("COMPUTERS_AGENT_IMAGE"));
    let mut blank_agent_image = settings.clone();
    blank_agent_image["COMPUTERS_AGENT_IMAGE"] = serde_json::json!(" ");
    assert!(
        serde_json::from_value::<DockerFleetSettings>(blank_agent_image)
            .unwrap()
            .validate()
            .unwrap_err()
            .to_string()
            .contains("COMPUTERS_AGENT_IMAGE")
    );
    let mut blank = settings;
    blank["COMPUTERS_IMAGE"] = serde_json::json!("");
    assert!(
        serde_json::from_value::<DockerFleetSettings>(blank)
            .unwrap()
            .validate()
            .unwrap_err()
            .to_string()
            .contains("COMPUTERS_IMAGE")
    );
}

#[test]
fn agent_repo_storage_limits_and_provider_credentials_are_required() {
    for key in [
        "REPO_STORAGE_ROOT",
        "MAX_REPO_SIZE_BYTES",
        "PUSHES_PER_MINUTE",
        "LIVEKIT_API_KEY",
        "LIVEKIT_API_SECRET",
        "OPENAI_API_KEY",
        "GOOGLE_GENERATIVE_AI_API_KEY",
        "FIREWORK_API_KEY",
        "CAPSOLVER_API_KEY",
        "TEAMMATES_OPERATOR_KEY",
        "AGENT_BROWSER_PROXY_KMS_KEY_ID",
    ] {
        let mut incomplete = values();
        incomplete.as_object_mut().unwrap().remove(key);
        let error = serde_json::from_value::<Config>(incomplete).err().unwrap();
        assert!(error.to_string().contains(key), "{error}");
    }
}

#[test]
fn a_blank_captcha_key_fails_validation() {
    let config: Config = serde_json::from_value(config_values()).unwrap();
    assert!(config.validate_captcha_keys().is_ok());

    for key in ["CAPSOLVER_API_KEY", "FIREWORK_API_KEY"] {
        let mut blank = config_values();
        blank[key] = serde_json::json!("  ");
        let config: Config = serde_json::from_value(blank).unwrap();
        let error = config.validate_captcha_keys().unwrap_err();
        assert!(error.to_string().contains(key), "{error}");
    }
}
