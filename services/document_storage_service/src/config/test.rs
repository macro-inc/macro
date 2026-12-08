use super::{Config, Environment, should_serve_internal_rpc};

#[test]
fn missing_posthog_key_fails_config_loading() {
    let error = serde_json::from_value::<Config>(serde_json::json!({}))
        .err()
        .expect("missing PostHog configuration must fail startup");

    assert!(
        error
            .to_string()
            .contains("missing field `POSTHOG_API_KEY`")
    );
}

#[test]
fn local_rpc_skips_only_when_no_credentials_are_set() {
    assert!(!should_serve_internal_rpc(Environment::Local, false, |_| Ok(None)).unwrap());

    for configured_key in [
        "INTERNAL_RPC_CERTIFICATE",
        "INTERNAL_RPC_PRIVATE_KEY",
        "INTERNAL_RPC_CA_BUNDLE",
    ] {
        let error = should_serve_internal_rpc(Environment::Local, false, |key| {
            Ok((key == configured_key).then(|| "credential contents".to_owned()))
        })
        .unwrap_err()
        .to_string();
        assert!(error.contains(configured_key));
        assert!(error.contains("LOCAL_INTERNAL_RPC_ENABLED=true"));
        assert!(!error.contains("credential contents"));
    }
}

#[test]
fn disabled_local_rpc_rejects_unreadable_credentials() {
    let error = should_serve_internal_rpc(Environment::Local, false, |key| match key {
        "INTERNAL_RPC_PRIVATE_KEY" => {
            Err(std::env::VarError::NotUnicode("credential contents".into()))
        }
        _ => Ok(None),
    })
    .unwrap_err()
    .to_string();

    assert!(error.contains("INTERNAL_RPC_PRIVATE_KEY"));
    assert!(!error.contains("credential contents"));
}

#[test]
fn enabled_local_and_deployed_rpc_require_a_listener() {
    for (environment, local_enabled) in [
        (Environment::Local, true),
        (Environment::Develop, false),
        (Environment::Production, false),
    ] {
        assert!(
            should_serve_internal_rpc(environment, local_enabled, |_| {
                panic!("the listener loads credentials when enabled")
            })
            .unwrap()
        );
    }
}
