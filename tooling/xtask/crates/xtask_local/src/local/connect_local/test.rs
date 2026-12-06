use super::*;

fn switch(value: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(SWITCH.to_string(), value.to_string())])
}

fn service_with_env() -> Option<dct::Service> {
    Some(dct::Service {
        environment: dct::Environment::KvPair(IndexMap::from([(
            "PORT".to_string(),
            Some(dct::SingleValue::String("8080".to_string())),
        )])),
        ..Default::default()
    })
}

fn stack_services() -> IndexMap<String, Option<dct::Service>> {
    [
        "agent_harness_service",
        "document_storage_service",
        "email_service",
    ]
    .into_iter()
    .map(|name| (name.to_string(), service_with_env()))
    .collect()
}

#[test]
fn local_connect_is_off_unless_a_local_stack_turns_it_on() {
    assert!(!enabled(Mode::Local, &BTreeMap::new()));
    assert!(!enabled(Mode::Local, &switch("false")));
    assert!(!enabled(Mode::Local, &switch("1")));
    assert!(enabled(Mode::Local, &switch("true")));
    // `run-dev` uses the hosted Connect.
    assert!(!enabled(Mode::Dev, &switch("true")));
}

#[test]
fn the_consumers_are_sent_to_connect_through_the_sidecar_over_tls() {
    let env = env();

    assert_eq!(
        env["OVERRIDE_CONNECT_API_URL"],
        "https://connect-local:8443"
    );
    assert_eq!(env["CONNECT_CUSTOMER_KEY"], CUSTOMER_KEY);
}

/// The rule of Connect's `CustomerApiKey::new`, as literals: this crate must
/// not depend on Connect's.
#[test]
fn the_customer_key_has_the_shape_connect_accepts() {
    let rest = CUSTOMER_KEY.strip_prefix("ck_").unwrap();
    let (id, secret) = rest.split_once('_').unwrap();

    assert!(uuid::Uuid::parse_str(id).is_ok());
    assert_eq!(secret.len(), 43);
    assert!(
        secret
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    );
}

#[test]
fn only_the_consumers_read_flags_from_the_sidecar_and_trust_its_certificate() {
    let instance = Instance::derive(Some("agent-a"), Some(20_000)).unwrap();
    let mut services = stack_services();

    add_to_compose(&mut services, &instance).unwrap();

    let compose = serde_yaml::to_value(dct::Compose {
        services: dct::Services(services),
        ..Default::default()
    })
    .unwrap();
    for name in CONSUMERS {
        let service = &compose["services"][name];
        let environment = &service["environment"];
        assert_eq!(environment["POSTHOG_HOST"], "http://connect-local:8080");
        assert_eq!(environment["PORT"], "8080");
        assert_eq!(
            environment["SSL_CERT_FILE"],
            "/etc/ssl/certs/ca-certificates.crt"
        );
        assert_eq!(environment["SSL_CERT_DIR"], "/etc/connect-local-ca");
        assert!(
            service["volumes"][0]
                .as_str()
                .unwrap()
                .ends_with("infra/local/certs/ca.pem:/etc/connect-local-ca/ca.pem:ro")
        );
    }
    let other = &compose["services"]["email_service"];
    assert!(other["environment"]["POSTHOG_HOST"].is_null());
    assert!(other["volumes"].is_null());
    let sidecar = &compose["services"][SERVICE];
    assert_eq!(sidecar["image"], CADDY_IMAGE);
    assert_eq!(
        sidecar["environment"]["CONNECT_PORT"],
        instance.port(Port::Connect).to_string()
    );
    assert_eq!(
        sidecar["extra_hosts"][0],
        "host.docker.internal:host-gateway"
    );
    assert!(
        sidecar["volumes"][0]
            .as_str()
            .unwrap()
            .ends_with("docker/connect-local/Caddyfile:/etc/caddy/Caddyfile:ro")
    );
    assert!(
        sidecar["volumes"][1]
            .as_str()
            .unwrap()
            .ends_with("connect-local/certs:/etc/caddy/certs:ro")
    );
    assert_eq!(
        sidecar["networks"]["services"]["aliases"][0],
        "connect-local"
    );
}

#[test]
fn a_stack_without_a_consumer_is_an_error() {
    let instance = Instance::derive(Some("agent-a"), Some(20_000)).unwrap();
    let mut services = IndexMap::from([("agent_harness_service".to_string(), service_with_env())]);

    assert!(add_to_compose(&mut services, &instance).is_err());
}

/// The flag's key is named only by the connectors crate and the Caddyfile
/// (ast-grep `rust-macro-connect-flag-in-policy`): this checks the stub's
/// answer is PostHog's shape with every flag on.
#[test]
fn the_sidecar_answers_flags_on_and_forwards_tls_to_the_host() {
    let caddyfile =
        std::fs::read_to_string(super::super::repo_root().join("docker/connect-local/Caddyfile"))
            .unwrap();
    let answer = caddyfile
        .split_once("respond `")
        .and_then(|(_, rest)| rest.split_once('`'))
        .map(|(answer, _)| answer)
        .unwrap();
    let answer: serde_json::Value = serde_json::from_str(answer).unwrap();

    let flags = answer["flags"].as_object().unwrap();
    assert_eq!(flags.len(), 1);
    for (key, flag) in flags {
        assert_eq!(flag["key"], key.as_str());
        assert_eq!(flag["enabled"], true);
    }
    assert_eq!(answer["errorsWhileComputingFlags"], false);
    assert!(caddyfile.contains("reverse_proxy host.docker.internal:{$CONNECT_PORT}"));
}

#[test]
fn a_rendered_compose_is_checked_for_the_wiring() {
    let rendered = serde_json::json!({
        "agent_harness_service": {
            "environment": {
                "POSTHOG_HOST": "http://connect-local:8080",
                "SSL_CERT_DIR": "/etc/connect-local-ca",
            },
            "volumes": [{"type": "bind", "source": "/repo/infra/local/certs/ca.pem", "target": "/etc/connect-local-ca/ca.pem"}],
        },
        "document_storage_service": {
            "environment": {"POSTHOG_HOST": "https://us.i.posthog.com"},
        },
    });

    let failures = compose_failures(rendered.as_object().unwrap());

    assert_eq!(
        failures,
        [
            "connect-local is absent although CONNECT_LOCAL=true",
            "document_storage_service does not read its flags from http://connect-local:8080",
            "document_storage_service does not trust the development CA",
        ]
    );
}

#[test]
fn the_seeded_customer_allows_the_stack_callback_and_frontend_origins() {
    let stack_env = BTreeMap::from([
        (
            "OVERRIDE_COGNITION_PUBLIC_URL".to_string(),
            "https://big-pickle:21809/cognition".to_string(),
        ),
        (
            "FRONTEND_ORIGIN".to_string(),
            "https://big-pickle:21810".to_string(),
        ),
    ]);

    let customers: serde_json::Value =
        serde_json::from_str(&customers(&stack_env).unwrap()).unwrap();

    assert_eq!(
        customers,
        serde_json::json!([{
            "name": "macro-local",
            "key": CUSTOMER_KEY,
            "origins": ["https://big-pickle:21809", "https://big-pickle:21810"],
        }])
    );
}

#[test]
fn one_origin_is_listed_once() {
    let stack_env = BTreeMap::from([
        (
            "OVERRIDE_COGNITION_PUBLIC_URL".to_string(),
            "https://big-pickle:21809/cognition".to_string(),
        ),
        (
            "FRONTEND_ORIGIN".to_string(),
            "https://big-pickle:21809".to_string(),
        ),
    ]);

    let customers: serde_json::Value =
        serde_json::from_str(&customers(&stack_env).unwrap()).unwrap();

    assert_eq!(
        customers[0]["origins"],
        serde_json::json!(["https://big-pickle:21809"])
    );
}

#[test]
fn a_stack_env_without_its_callback_url_is_an_error() {
    assert!(customers(&BTreeMap::new()).is_err());
}

#[test]
fn origins_keep_only_scheme_host_and_port() {
    assert_eq!(
        origin("https://big-pickle:21809/cognition?x=1").as_deref(),
        Some("https://big-pickle:21809")
    );
    assert_eq!(
        origin("http://localhost:3000").as_deref(),
        Some("http://localhost:3000")
    );
    assert_eq!(
        origin("https://Big-Pickle:443/cognition").as_deref(),
        Some("https://big-pickle")
    );
    assert_eq!(origin("ftp://example.test/"), None);
    assert_eq!(origin("not a url"), None);
}

#[test]
fn turning_the_switch_off_on_a_restart_is_only_noticed_not_refused() {
    let dir = crate::local::test_support::TempDir::new("connect-local-switch");
    let previous = dir.path().join("local.generated.env");
    std::fs::write(&previous, "CONNECT_LOCAL=true\n").unwrap();

    // Prints a note; nothing to assert beyond not failing on either input.
    warn_if_turned_off(Mode::Local, &previous, &BTreeMap::new());
    warn_if_turned_off(
        Mode::Local,
        &dir.path().join("missing.env"),
        &BTreeMap::new(),
    );
}
