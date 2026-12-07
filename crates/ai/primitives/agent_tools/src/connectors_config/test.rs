use super::*;

const KEY_ID: &str = "1234abcd-12ab-34cd-56ef-1234567890ab";
const ISSUER: &str = "authentication-service-local.example.com";
const AUDIENCE: &str = "connector-service-local";

fn aws() -> macro_aws_config::SdkConfig {
    macro_aws_config::SdkConfig::builder().build()
}

fn keys(kms: Option<&str>, kid: Option<&str>, key: Option<&str>) -> ConnectorTokenKeys {
    ConnectorTokenKeys {
        kms_key_id: kms.map(str::to_owned),
        signing_kid: kid.map(str::to_owned),
        signing_key: key.map(str::to_owned),
    }
}

fn config(keys: ConnectorTokenKeys) -> anyhow::Result<Option<ConnectorServiceConfig>> {
    connector_service_config(
        keys,
        Some(ISSUER.to_owned()),
        AUDIENCE.to_owned(),
        None,
        &aws(),
    )
}

#[test]
fn a_kms_key_id_signs_with_kms() {
    let config = config(keys(Some(KEY_ID), None, None)).unwrap().unwrap();
    assert!(
        matches!(&config.signing, ConnectorTokenSigning::Kms { key_id, .. } if key_id == KEY_ID)
    );
    assert_eq!(config.issuer, ISSUER);
    assert_eq!(config.audience, AUDIENCE);
}

#[test]
fn a_local_key_signs_with_it() {
    let config = config(keys(None, Some("local"), Some("pem")))
        .unwrap()
        .unwrap();
    assert!(matches!(
        &config.signing,
        ConnectorTokenSigning::Pem { kid, key } if kid == "local" && key == "pem"
    ));
}

#[test]
fn both_kinds_of_key_are_refused() {
    for keys in [
        keys(Some(KEY_ID), Some("local"), Some("pem")),
        keys(Some(KEY_ID), Some("local"), None),
        keys(Some(KEY_ID), None, Some("pem")),
    ] {
        let error = config(keys).unwrap_err().to_string();
        assert!(error.contains("not both"), "{error}");
    }
}

#[test]
fn no_key_is_no_connector_service() {
    assert!(config(keys(None, None, None)).unwrap().is_none());
    // Blank is unset.
    assert!(
        config(keys(Some(" "), Some(""), Some("\n")))
            .unwrap()
            .is_none()
    );
    assert!(
        connector_service_config(
            keys(None, None, None),
            None,
            AUDIENCE.to_owned(),
            None,
            &aws()
        )
        .unwrap()
        .is_none()
    );
}

#[test]
fn half_a_local_key_is_refused() {
    assert!(config(keys(None, Some("local"), None)).is_err());
    assert!(config(keys(None, None, Some("pem"))).is_err());
}

#[test]
fn a_key_without_an_issuer_is_refused() {
    assert!(
        connector_service_config(
            keys(Some(KEY_ID), None, None),
            None,
            AUDIENCE.to_owned(),
            None,
            &aws()
        )
        .is_err()
    );
    assert!(
        connector_service_config(
            keys(None, Some("local"), Some("pem")),
            None,
            AUDIENCE.to_owned(),
            None,
            &aws()
        )
        .is_err()
    );
}

#[test]
fn unset_audience_is_the_environments_own() {
    for environment in [
        Environment::Local,
        Environment::Develop,
        Environment::Production,
    ] {
        let derived = connectors_outbound::composition::connector_token_audience(environment);
        assert_eq!(
            connector_token_audience(environment, None).unwrap(),
            derived
        );
        // Blank is unset.
        assert_eq!(
            connector_token_audience(environment, Some("  ")).unwrap(),
            derived
        );
    }
}

#[test]
fn a_local_stack_takes_a_deployed_connectors_audience() {
    assert_eq!(
        connector_token_audience(Environment::Local, Some(" connector-service-dev\n")).unwrap(),
        "connector-service-dev"
    );
}

#[test]
fn the_audience_override_is_refused_outside_a_local_stack() {
    for (environment, other) in [
        (Environment::Develop, "connector-service-prod"),
        (Environment::Production, "connector-service-dev"),
    ] {
        let error = connector_token_audience(environment, Some(other))
            .unwrap_err()
            .to_string();
        assert!(error.contains("CONNECTOR_TOKEN_AUDIENCE"), "{error}");
    }
}

#[test]
fn a_hosted_process_accepts_its_own_audience_set_explicitly() {
    // As the connectors composition does: a value copied from the connector
    // service's own Doppler config doesn't fail the boot.
    for environment in [Environment::Develop, Environment::Production] {
        let derived = connectors_outbound::composition::connector_token_audience(environment);
        assert_eq!(
            connector_token_audience(environment, Some(derived)).unwrap(),
            derived
        );
    }
}

#[test]
fn unset_callback_origin_is_the_app_origin() {
    for environment in [
        Environment::Local,
        Environment::Develop,
        Environment::Production,
    ] {
        assert!(
            connector_callback_origin(environment, None)
                .unwrap()
                .is_none()
        );
        assert!(
            connector_callback_origin(environment, Some(" "))
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn a_local_stack_takes_a_loopback_or_https_callback_origin() {
    for origin in [
        "http://localhost:4123",
        "http://127.0.0.1:4123/",
        "https://recorder.example.com",
    ] {
        let parsed = connector_callback_origin(Environment::Local, Some(origin))
            .unwrap()
            .unwrap();
        assert_eq!(
            parsed.as_str().trim_end_matches('/'),
            origin.trim_end_matches('/')
        );
    }
    let config = connector_service_config(
        keys(None, Some("local"), Some("pem")),
        Some(ISSUER.to_owned()),
        AUDIENCE.to_owned(),
        connector_callback_origin(Environment::Local, Some("http://localhost:4123")).unwrap(),
        &aws(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        config.callback_origin.unwrap().as_str(),
        "http://localhost:4123/"
    );
}

#[test]
fn a_plain_http_or_non_origin_callback_is_refused() {
    for origin in [
        "http://recorder.example.com",
        "ftp://localhost",
        "http://localhost:4123/somewhere",
        "not a url",
    ] {
        assert!(
            connector_callback_origin(Environment::Local, Some(origin)).is_err(),
            "{origin}"
        );
    }
}

#[test]
fn the_callback_origin_is_refused_outside_a_local_stack() {
    for environment in [Environment::Develop, Environment::Production] {
        let error = connector_callback_origin(environment, Some("http://localhost:4123"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("CONNECTOR_CALLBACK_ORIGIN"), "{error}");
    }
}
