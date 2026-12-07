use std::collections::BTreeMap;

use super::*;

const APP_ORIGIN: &str = "https://build-box:20409";

fn instance() -> Instance {
    Instance::derive(Some("connector-test"), Some(20_400)).unwrap()
}

fn app_env() -> BTreeMap<String, String> {
    BTreeMap::from([("OVERRIDE_APP_SERVICE_URL".to_owned(), APP_ORIGIN.to_owned())])
}

/// A tailnet host as `tailscale status` names one (example.ts.net is no
/// real tailnet).
const TAILNET_HOST: &str = "build-box.example.ts.net";

fn tailnet() -> Forwarded {
    Forwarded::Tailnet {
        host: TAILNET_HOST.to_owned(),
    }
}

fn origins_of(forward: Option<Forwarded>) -> BTreeMap<&'static str, String> {
    origins(&instance(), forward.as_ref(), &app_env())
        .unwrap()
        .into_iter()
        .collect()
}

#[test]
fn unforwarded_pages_share_the_app_origin() {
    let origins = origins_of(None);

    for key in [
        "OVERRIDE_CONNECTOR_PUBLIC_URL",
        "OVERRIDE_CONNECTOR_LEGACY_PUBLIC_URL",
        "OVERRIDE_CONNECTOR_HOSTED_URL",
    ] {
        assert_eq!(origins[key], APP_ORIGIN, "{key}");
    }
    assert!(!origins.contains_key("OVERRIDE_APP_SERVICE_URL"));
    assert_eq!(callback_forward(&instance(), None), None);
}

#[test]
fn a_localhost_forward_sends_vendors_dev_hosts_and_the_browser_to_the_public_port() {
    let instance = instance();
    let origins = origins_of(Some(Forwarded::Localhost));
    let public_port = instance.port(Port::ConnectorPublic);

    assert_eq!(origins["OVERRIDE_CONNECTOR_PUBLIC_URL"], DEV_PUBLIC_URL);
    assert_eq!(
        origins["OVERRIDE_CONNECTOR_LEGACY_PUBLIC_URL"],
        DEV_LEGACY_PUBLIC_URL
    );
    assert_eq!(
        origins["OVERRIDE_CONNECTOR_HOSTED_URL"],
        format!("http://localhost:{public_port}")
    );
    assert_eq!(
        callback_forward(&instance, Some(&Forwarded::Localhost)),
        Some(format!("localhost:{public_port}"))
    );
}

#[test]
fn a_tailnet_forward_puts_the_app_and_the_hosted_page_on_the_tailnet_origin() {
    let instance = instance();
    let origins = origins_of(Some(tailnet()));
    let port = instance.port(Port::Proxy) + 40;
    let origin = format!("https://{TAILNET_HOST}:{port}");

    assert_eq!(tailnet_origin(&instance, TAILNET_HOST), origin);
    assert_eq!(origins["OVERRIDE_CONNECTOR_PUBLIC_URL"], DEV_PUBLIC_URL);
    assert_eq!(origins["OVERRIDE_CONNECTOR_HOSTED_URL"], origin);
    assert_eq!(origins["OVERRIDE_APP_SERVICE_URL"], origin);
    assert_eq!(
        callback_forward(&instance, Some(&tailnet())),
        Some(format!("buildbox:{port}"))
    );
}

#[test]
fn the_tailnet_host_is_the_one_tailscale_names_this_machine_by() {
    let status = serde_json::json!({
        "Self": { "DNSName": "build-box.example.ts.net." },
        "Peer": { "other": { "DNSName": "other-box.example.ts.net." } }
    });
    assert_eq!(own_host(&status).unwrap(), TAILNET_HOST);
    assert!(own_host(&serde_json::json!({ "Self": { "DNSName": "" } })).is_err());
    assert!(own_host(&serde_json::json!({})).is_err());
}

#[test]
fn the_forward_key_is_the_machine_name_without_dashes() {
    assert_eq!(forward_key("build-box.example.ts.net"), "buildbox");
    assert_eq!(forward_key("Build-Box"), "buildbox");
}

#[test]
fn a_stack_recorded_under_the_options_earlier_name_still_reads() {
    let earlier: Forward = serde_json::from_str("\"bigpickle\"").unwrap();
    assert_eq!(earlier, Forward::Tailnet);
    assert_eq!(
        serde_json::to_string(&Forward::Tailnet).unwrap(),
        "\"tailnet\""
    );
}

#[test]
fn the_tailnet_port_stays_inside_the_instance_window() {
    let instance = instance();
    let port = tailnet_port(&instance);

    assert!(port >= instance.port_base());
    assert!(port < instance.port_base() + xtask_ports::WINDOW_WIDTH);
    assert!(Port::all().all(|p| instance.port(p) != port));
}

#[test]
fn the_default_secrets_are_the_example_file() {
    let secrets = ConnectorArgs::default().secrets().unwrap();

    let Secrets::Plain { file, fingerprint } = &secrets else {
        panic!("the example is a plain file: {secrets:?}");
    };
    assert!(file.ends_with(EXAMPLE_SECRETS));
    assert_eq!(fingerprint.len(), 64);
}

#[test]
fn a_plain_secrets_file_inside_the_repository_is_refused() {
    let args = ConnectorArgs {
        connector_secrets: Some(repo_root().join("package.json")),
        ..Default::default()
    };

    let error = args.secrets().unwrap_err().to_string();
    assert!(error.contains("outside the repository"), "{error}");
}

#[test]
fn a_plain_secrets_file_outside_the_repository_is_mounted() {
    let dir = std::env::temp_dir().join(format!("connector-secrets-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("secrets.json");
    std::fs::write(&file, r#"{"providers": {}}"#).unwrap();
    let args = ConnectorArgs {
        connector_secrets: Some(file.clone()),
        ..Default::default()
    };

    let secrets = args.secrets().unwrap();
    let mut service = dct::Service::default();
    customize(&mut service, &secrets);

    let mount = format!(
        "{}:{SECRETS_IN_CONTAINER}:ro",
        file.canonicalize().unwrap().display()
    );
    assert!(service.volumes.contains(&dct::Volumes::Simple(mount)));
    assert_eq!(
        env_value(&service, "CONNECTOR_LOCAL_SECRETS_FILE").as_deref(),
        Some(SECRETS_IN_CONTAINER)
    );
    assert!(service.command.is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

fn env_value(service: &dct::Service, key: &str) -> Option<String> {
    match &service.environment {
        dct::Environment::KvPair(map) => map.get(key).cloned().flatten().map(|v| v.to_string()),
        dct::Environment::List(list) => list
            .iter()
            .find_map(|entry| entry.strip_prefix(&format!("{key}=")).map(str::to_owned)),
    }
}

#[test]
fn the_service_listens_on_both_ports_with_an_in_memory_tmp() {
    let mut service = dct::Service {
        environment: dct::Environment::KvPair(
            [(
                "PORT".to_owned(),
                Some(dct::SingleValue::String("1".into())),
            )]
            .into_iter()
            .collect(),
        ),
        ..Default::default()
    };
    customize(&mut service, &Secrets::example());

    assert_eq!(env_value(&service, "PORT").as_deref(), Some("8080"));
    assert_eq!(env_value(&service, "PUBLIC_PORT").as_deref(), Some("18080"));
    assert_eq!(service.tmpfs, Some(dct::Tmpfs::Simple("/tmp".into())));
    let instance = instance();
    assert_eq!(
        published_ports(&instance),
        vec![
            format!("{}:8080", instance.port(Port::ConnectorService)),
            format!("{}:18080", instance.port(Port::ConnectorPublic)),
        ]
    );
}

#[test]
fn sealed_secrets_are_decrypted_by_sops_inside_the_container() {
    let secrets = Secrets::Sealed {
        file: "/home/someone/.config/connector-dev/secrets.dev.sops.json".into(),
        age_key: "/home/someone/.config/connector-dev/age.key".into(),
        sops: "/nix/store/x-sops/bin/sops".into(),
        fingerprint: "f".into(),
    };
    let mut service = dct::Service::default();
    customize(&mut service, &secrets);

    let Some(dct::Command::Args(command)) = &service.command else {
        panic!("a sealed file runs under sops: {:?}", service.command);
    };
    assert_eq!(
        command[..6],
        [
            "/nix/store/x-sops/bin/sops",
            "exec-file",
            "--no-fifo",
            "--filename",
            "secrets.json",
            SEALED_SECRETS_IN_CONTAINER,
        ]
    );
    assert_eq!(
        command[6],
        "CONNECTOR_LOCAL_SECRETS_FILE={} exec /app/out/connector_service"
    );
    assert_eq!(
        env_value(&service, "SOPS_AGE_KEY_FILE").as_deref(),
        Some(AGE_KEY_IN_CONTAINER)
    );
    assert_eq!(env_value(&service, "CONNECTOR_LOCAL_SECRETS_FILE"), None);
    assert!(service.volumes.contains(&dct::Volumes::Simple(format!(
        "/home/someone/.config/connector-dev/age.key:{AGE_KEY_IN_CONTAINER}:ro"
    ))));
}

#[test]
fn only_this_instances_tailnet_mapping_counts_as_ours() {
    let status = serde_json::json!({
        "Web": {
            "build-box.example.ts.net:20449": {
                "Handlers": { "/": { "Proxy": "https+insecure://127.0.0.1:20409" } }
            },
            "build-box.example.ts.net:20450": {
                "Handlers": { "/": { "Proxy": "http://127.0.0.1:3000" } }
            }
        }
    });

    assert!(serves(&status, 20449, "https+insecure://127.0.0.1:20409"));
    assert!(!serves(&status, 20450, "https+insecure://127.0.0.1:20409"));
    assert!(!serves(&status, 20451, "https+insecure://127.0.0.1:20409"));
    assert!(!serves(&serde_json::json!({}), 20449, "x"));
}

#[test]
fn macro_services_call_the_connector_in_network() {
    let env = crate::local::local_env::LocalEnv::for_instance(
        crate::local::Mode::Local,
        &instance(),
        false,
        Default::default(),
    )
    .unwrap()
    .to_env();

    assert_eq!(
        env["OVERRIDE_CONNECTOR_SERVICE_URL"],
        "http://connector:8080"
    );
}

#[test]
fn every_user_is_on_the_connector_service_unless_turned_off() {
    let instance = instance();
    let mut env = app_env();
    write_env(&instance, &ConnectorArgs::default(), &mut env).unwrap();
    assert_eq!(env[ROLLOUT_VAR], "true");
    assert_eq!(env["CONNECTOR_TOKEN_SIGNING_KID"], "local-connector-test");
    // The instance's own key file, which only this stack's services read.
    let key_file = instance
        .artifact_dir()
        .join("connector/connector-token.key.pem");
    assert_eq!(
        env["CONNECTOR_TOKEN_SIGNING_KEY"],
        std::fs::read_to_string(key_file).unwrap()
    );
    let public: serde_json::Value =
        serde_json::from_str(&env["CONNECTOR_TOKEN_PUBLIC_KEYS"]).unwrap();
    assert_eq!(public[0]["kid"], "local-connector-test");
    assert!(
        public[0]["pem"]
            .as_str()
            .unwrap()
            .starts_with("-----BEGIN PUBLIC KEY-----")
    );
    assert_eq!(
        env["CONNECTOR_EVENTS_SIGNING_SECRET"],
        EVENTS_SIGNING_SECRET
    );
    assert!(!env.contains_key("CONNECTOR_CALLBACK_FORWARD"));

    let off = ConnectorArgs {
        no_connector_rollout: true,
        ..Default::default()
    };
    write_env(&instance, &off, &mut env).unwrap();
    assert_eq!(env[ROLLOUT_VAR], "false");
}

#[test]
fn the_kms_key_is_made_once_and_kept() {
    let dir = tempfile::tempdir().unwrap();

    let first = kms_key_in(dir.path()).unwrap();
    let again = kms_key_in(dir.path()).unwrap();

    assert_eq!(first, again);
    assert_eq!(first.material.len(), 44, "32 bytes of base64");
    assert!(uuid::Uuid::parse_str(&first.id).is_ok(), "{}", first.id);
}

#[test]
fn each_instance_gets_its_own_kms_key() {
    let one = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();

    let one = kms_key_in(one.path()).unwrap();
    let other = kms_key_in(other.path()).unwrap();

    assert_ne!(one.material, other.material);
    assert_ne!(one.id, other.id);
}

#[test]
fn a_damaged_kms_key_material_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("kms-key-material"), "not-a-key\n").unwrap();

    let error = kms_key_in(dir.path()).unwrap_err().to_string();

    assert!(error.contains("not 32 bytes"), "{error}");
}
