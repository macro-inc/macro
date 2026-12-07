use std::sync::{Mutex, MutexGuard};

use macro_config::MacroConfigError;

use super::*;

const PARTITION: &str = "0123456789abcdef0123456789abcdef";

/// Every variable `Config` reads, cleared for each loading test.
const KEYS: &[&str] = &[
    "APP_SECRETS_JSON",
    "ENVIRONMENT",
    "PORT",
    "PUBLIC_PORT",
    "CONNECTOR_DATABASE_URL",
    "DATABASE_MAX_CONNECTIONS",
    "REFRESH_LOCK_MAX_CONNECTIONS",
    "CONNECTOR_KMS_KEY_ID",
    "CONNECTOR_EVENTS_SIGNING_SECRET",
    "CONNECTOR_SECRET_IDS",
    "CONNECTOR_LOCAL_SECRETS_FILE",
    "CONNECTOR_CIMD_PARTITIONS",
    "CONNECTOR_SESSION_PREFIX",
    "CONNECTOR_CALLBACK_FORWARD",
    "CONNECTOR_EXTRA_CALLBACK_ORIGINS",
    "CONNECTOR_TOKEN_ISSUER",
    "CONNECTOR_TOKEN_AUDIENCE",
    "CONNECTOR_TOKEN_PUBLIC_KEYS",
    "LOCAL_AWS_URL",
    "SESSION_TTL_SECS",
    "REFRESH_EARLY_SECS",
    "REFRESH_INTERVAL_SECS",
    "REFRESH_HORIZON_SECS",
    "REFRESH_BATCH",
    "EXPIRE_INTERVAL_SECS",
    "DELIVER_INTERVAL_SECS",
    "DELIVER_BATCH",
    "RATE_USER_BURST",
    "RATE_USER_PER_SEC",
    "RATE_CONNECTION_BURST",
    "RATE_CONNECTION_PER_SEC",
];

static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Holds the process environment for one test: clears `KEYS`, restores them
/// on drop.
struct Env {
    saved: Vec<(&'static str, Option<String>)>,
    _lock: MutexGuard<'static, ()>,
}

impl Env {
    fn clear() -> Env {
        let lock = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let saved = KEYS
            .iter()
            .map(|&key| {
                let value = macro_env_var::maybe_read_env(key);
                // SAFETY: ENV_LOCK serializes every test that touches the
                // environment; no other test in this binary reads it.
                unsafe { std::env::remove_var(key) };
                (key, value)
            })
            .collect();
        Env { saved, _lock: lock }
    }

    fn set(&self, key: &'static str, value: &str) {
        // SAFETY: as in `clear`.
        unsafe { std::env::set_var(key, value) };
    }

    /// The smallest environment a hosted deployment boots with.
    fn hosted_minimum(&self) {
        self.set("ENVIRONMENT", "dev");
        self.set("CONNECTOR_DATABASE_URL", "postgres://fake/connector");
        self.set("CONNECTOR_KMS_KEY_ID", "alias/fake-connector");
        self.set(
            "CONNECTOR_EVENTS_SIGNING_SECRET",
            "fake-events-signing-secret",
        );
        self.set("CONNECTOR_SECRET_IDS", r#"["connector/dev/service"]"#);
        self.set(
            "CONNECTOR_TOKEN_ISSUER",
            "authentication-service-dev.example.com",
        );
        self.set("CONNECTOR_TOKEN_AUDIENCE", "connector-service-dev");
        self.set("CONNECTOR_TOKEN_PUBLIC_KEYS", &public_keys(&["k1"]));
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for (key, value) in self.saved.drain(..) {
            // SAFETY: as in `clear`.
            unsafe {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}

/// A `CONNECTOR_TOKEN_PUBLIC_KEYS` value: a fresh P-256 key per `kid`.
fn public_keys(kids: &[&str]) -> String {
    let keys: Vec<PublicKey> = kids
        .iter()
        .map(|kid| PublicKey {
            kid: (*kid).to_owned(),
            pem: connector_token::generate_keypair()
                .expect("a key pair")
                .public_pem,
        })
        .collect();
    serde_json::to_string(&keys).expect("JSON")
}

fn missing(key: &'static str) -> String {
    MacroConfigError::MissingRequiredValue(key).to_string()
}

#[test]
fn a_missing_database_url_fails_naming_it() {
    let env = Env::clear();
    env.hosted_minimum();
    // SAFETY: as in `Env::clear`.
    unsafe { std::env::remove_var("CONNECTOR_DATABASE_URL") };

    let error = Config::from_env().err().map(|e| e.to_string());
    assert_eq!(error, Some(missing("CONNECTOR_DATABASE_URL")));
}

#[test]
fn a_missing_kms_key_fails_naming_it() {
    let env = Env::clear();
    env.hosted_minimum();
    // SAFETY: as in `Env::clear`.
    unsafe { std::env::remove_var("CONNECTOR_KMS_KEY_ID") };

    let error = Config::from_env().err().map(|e| e.to_string());
    assert_eq!(error, Some(missing("CONNECTOR_KMS_KEY_ID")));
}

#[test]
fn a_missing_events_signing_secret_fails_naming_it() {
    let env = Env::clear();
    env.hosted_minimum();
    // SAFETY: as in `Env::clear`.
    unsafe { std::env::remove_var("CONNECTOR_EVENTS_SIGNING_SECRET") };

    let error = Config::from_env().err().map(|e| e.to_string());
    assert_eq!(error, Some(missing("CONNECTOR_EVENTS_SIGNING_SECRET")));
}

#[test]
fn the_hosted_minimum_loads_with_defaults() {
    let env = Env::clear();
    env.hosted_minimum();

    let settings = Config::from_env()
        .expect("config loads")
        .settings()
        .expect("settings check");
    assert!(matches!(settings.environment, Environment::Develop));
    assert_eq!((settings.private_port, settings.public_port), (8080, 18080));
    assert_eq!(
        settings.secrets,
        SecretsSource::Aws(vec!["connector/dev/service".to_owned()])
    );
    assert!(settings.cimd_partitions.is_empty());
    assert_eq!(settings.session_prefix, None);
    assert_eq!(settings.callback_forward, None);
    assert_eq!(
        settings.refresh,
        Every {
            interval: Duration::from_secs(60),
            batch: 100
        }
    );
}

#[test]
fn cimd_partitions_load_as_a_json_array() {
    let env = Env::clear();
    env.hosted_minimum();
    env.set("CONNECTOR_CIMD_PARTITIONS", &format!(r#"["{PARTITION}"]"#));

    let settings = Config::from_env()
        .expect("config loads")
        .settings()
        .expect("settings check");
    let partitions: Vec<&str> = settings
        .cimd_partitions
        .iter()
        .map(CimdPartition::as_str)
        .collect();
    assert_eq!(partitions, vec![PARTITION]);
}

#[test]
fn a_malformed_cimd_partition_fails_the_load() {
    let env = Env::clear();
    env.hosted_minimum();
    env.set(
        "CONNECTOR_CIMD_PARTITIONS",
        r#"["0123456789ABCDEF0123456789ABCDEF"]"#,
    );

    let error = Config::from_env().err().map(|e| e.to_string());
    assert!(
        error
            .as_deref()
            .is_some_and(|e| e.contains("CONNECTOR_CIMD_PARTITIONS")),
        "{error:?}"
    );
}

#[test]
fn cimd_partitions_are_32_lowercase_hex() {
    assert!(CimdPartition::try_from(PARTITION.to_owned()).is_ok());
    for bad in [
        "",
        "0123",
        &PARTITION.to_uppercase(),
        &format!("{PARTITION}0"),
        "g123456789abcdef0123456789abcdef",
    ] {
        assert!(
            matches!(
                CimdPartition::try_from(bad.to_owned()),
                Err(ConfigError::CimdPartition(text)) if text == bad
            ),
            "{bad}"
        );
    }
}

#[test]
fn a_session_prefix_loads_and_a_bad_one_is_refused_naming_it() {
    let env = Env::clear();
    env.hosted_minimum();
    env.set("CONNECTOR_SESSION_PREFIX", "lcl-eric_1");
    let settings = Config::from_env()
        .expect("config loads")
        .settings()
        .expect("settings check");
    assert_eq!(
        settings.session_prefix.as_ref().map(SessionPrefix::as_str),
        Some("lcl-eric_1")
    );

    for bad in ["a.b", "a b", ""] {
        let config = Config {
            connector_session_prefix: Some(bad.to_owned()),
            ..local_config()
        };
        let error = config.settings().err().map(|e| e.to_string());
        assert!(
            error
                .as_deref()
                .is_some_and(|e| e.starts_with("CONNECTOR_SESSION_PREFIX: ")),
            "{bad:?}: {error:?}"
        );
    }
}

#[test]
fn a_callback_forward_loads_in_local_and_dev_is_refused_in_prod_and_a_bad_one_is_refused_naming_it()
{
    let env = Env::clear();
    env.set("ENVIRONMENT", "local");
    env.set("CONNECTOR_DATABASE_URL", "postgres://fake/connector");
    env.set("CONNECTOR_KMS_KEY_ID", "alias/fake-connector");
    env.set(
        "CONNECTOR_EVENTS_SIGNING_SECRET",
        "fake-events-signing-secret",
    );
    env.set("CONNECTOR_LOCAL_SECRETS_FILE", "secrets.example.json");
    env.set("CONNECTOR_TOKEN_ISSUER", "local");
    env.set("CONNECTOR_TOKEN_AUDIENCE", "connector-service-local");
    env.set("CONNECTOR_TOKEN_PUBLIC_KEYS", &public_keys(&["local"]));
    env.set("CONNECTOR_CALLBACK_FORWARD", "bigpickle:8443");
    let settings = Config::from_env()
        .expect("config loads")
        .settings()
        .expect("settings check");
    let forward = settings.callback_forward.expect("a forward");
    assert_eq!(forward.prefix(), "fwd.bigpickle.8443.");

    drop(env);

    // Dev's deployment sits behind the old dev Macro Connect's forward.
    let env = Env::clear();
    env.hosted_minimum();
    env.set("CONNECTOR_CALLBACK_FORWARD", "connectordev:443");
    let settings = Config::from_env()
        .expect("config loads")
        .settings()
        .expect("settings check");
    assert!(matches!(settings.environment, Environment::Develop));
    let forward = settings.callback_forward.expect("a forward");
    assert_eq!(forward.prefix(), "fwd.connectordev.443.");
    drop(env);

    let production = Config {
        environment: Environment::Production,
        connector_local_secrets_file: None,
        connector_secret_ids: Some(vec!["connector/prd/service".to_owned()]),
        connector_callback_forward: Some("connectordev:443".to_owned()),
        ..local_config()
    };
    assert!(matches!(
        production.settings(),
        Err(ConfigError::CallbackForwardInProduction)
    ));

    for bad in [
        "bigpickle",
        "big-pickle:8443",
        "bigpickle:0",
        "bigpickle:70000",
        "",
    ] {
        let config = Config {
            connector_callback_forward: Some(bad.to_owned()),
            ..local_config()
        };
        let error = config.settings().err().map(|e| e.to_string());
        assert!(
            error
                .as_deref()
                .is_some_and(|e| e.starts_with("CONNECTOR_CALLBACK_FORWARD: ")),
            "{bad:?}: {error:?}"
        );
    }
}

/// A config as loaded locally from a secrets file, for the checks below.
fn local_config() -> Config {
    Config {
        environment: Environment::Local,
        port: 8080,
        public_port: 18080,
        connector_database_url: ConnectorDatabaseUrl::new_testing("postgres://fake/connector"),
        database_max_connections: 10,
        refresh_lock_max_connections: 5,
        connector_kms_key_id: ConnectorKmsKeyId::new_testing("alias/fake-connector"),
        connector_events_signing_secret: ConnectorEventsSigningSecret::new_testing(
            "fake-local-events-signing-secret",
        ),
        connector_secret_ids: None,
        connector_local_secrets_file: Some(PathBuf::from("secrets.example.json")),
        connector_cimd_partitions: Vec::new(),
        connector_session_prefix: None,
        connector_callback_forward: None,
        connector_extra_callback_origins: Vec::new(),
        connector_token_issuer: "local".into(),
        connector_token_audience: "connector-service-local".into(),
        connector_token_public_keys: serde_json::from_str(&public_keys(&["local"])).expect("keys"),
        local_aws_url: None,
        session_ttl_secs: 600,
        refresh_early_secs: 120,
        refresh_interval_secs: 60,
        refresh_horizon_secs: 900,
        refresh_batch: 100,
        expire_interval_secs: 60,
        deliver_interval_secs: 5,
        deliver_batch: 100,
        rate_user_burst: 200,
        rate_user_per_sec: 20,
        rate_connection_burst: 100,
        rate_connection_per_sec: 10,
    }
}

#[test]
fn the_local_secrets_file_is_used_locally() {
    let settings = local_config().settings().expect("settings check");
    assert_eq!(
        settings.secrets,
        SecretsSource::LocalFile(PathBuf::from("secrets.example.json"))
    );
}

#[test]
fn the_events_signing_secret_comes_from_its_own_variable() {
    let settings = local_config().settings().expect("settings check");
    assert_eq!(
        settings.events_signing_secret,
        Secret("fake-local-events-signing-secret".into())
    );
    assert!(!format!("{settings:?}").contains("fake-local-events-signing-secret"));
}

#[test]
fn the_local_secrets_file_is_refused_in_a_hosted_environment() {
    for environment in [Environment::Develop, Environment::Production] {
        let config = Config {
            environment,
            ..local_config()
        };
        assert!(matches!(
            config.settings().err(),
            Some(ConfigError::LocalSecretsInHostedEnvironment(_))
        ));

        // Even with Secrets Manager configured as well: never a fallback.
        let config = Config {
            environment,
            connector_secret_ids: Some(vec!["connector/service".to_owned()]),
            ..local_config()
        };
        assert!(matches!(
            config.settings().err(),
            Some(ConfigError::LocalSecretsInHostedEnvironment(_))
        ));
    }
}

#[test]
fn exactly_one_secrets_source() {
    let both = Config {
        connector_secret_ids: Some(vec!["connector/service".to_owned()]),
        ..local_config()
    };
    assert!(matches!(
        both.settings().err(),
        Some(ConfigError::TwoSecretsSources)
    ));

    let neither = Config {
        connector_local_secrets_file: None,
        connector_secret_ids: Some(Vec::new()),
        ..local_config()
    };
    assert!(matches!(
        neither.settings().err(),
        Some(ConfigError::NoSecretsSource)
    ));
}

#[test]
fn localstack_is_refused_in_a_hosted_environment() {
    let hosted = || Config {
        environment: Environment::Production,
        connector_local_secrets_file: None,
        connector_secret_ids: Some(vec!["connector/service".to_owned()]),
        ..local_config()
    };
    assert!(hosted().settings().is_ok());

    let localstack = Config {
        local_aws_url: Some("http://localhost:4566".to_owned()),
        ..hosted()
    };
    assert!(matches!(
        localstack.settings().err(),
        Some(ConfigError::LocalAwsInHostedEnvironment(
            Environment::Production
        ))
    ));

    // Locally it is allowed.
    let local = Config {
        local_aws_url: Some("http://localhost:4566".to_owned()),
        ..local_config()
    };
    assert!(local.settings().is_ok());
}

#[test]
fn the_ports_differ_and_intervals_are_positive() {
    let same = Config {
        public_port: 8080,
        ..local_config()
    };
    assert!(matches!(same.settings().err(), Some(ConfigError::SamePort)));

    let zero = Config {
        deliver_interval_secs: 0,
        ..local_config()
    };
    assert!(matches!(
        zero.settings().err(),
        Some(ConfigError::Zero("DELIVER_INTERVAL_SECS"))
    ));
}

#[test]
fn migrate_needs_only_the_database_url() {
    let env = Env::clear();
    env.set("ENVIRONMENT", "dev");
    env.set("CONNECTOR_DATABASE_URL", "postgres://fake/connector");
    let config = MigrateConfig::from_env().expect("loads without KMS, secrets or tokens");
    assert!(matches!(config.environment, Environment::Develop));
    assert_eq!(
        config.connector_database_url.as_ref(),
        "postgres://fake/connector"
    );

    // SAFETY: as in `Env::clear`.
    unsafe { std::env::remove_var("CONNECTOR_DATABASE_URL") };
    let error = MigrateConfig::from_env().err().map(|e| e.to_string());
    assert_eq!(error, Some(missing("CONNECTOR_DATABASE_URL")));
}

#[test]
fn connector_token_settings_are_required_and_loaded() {
    for key in [
        "CONNECTOR_TOKEN_ISSUER",
        "CONNECTOR_TOKEN_AUDIENCE",
        "CONNECTOR_TOKEN_PUBLIC_KEYS",
    ] {
        let env = Env::clear();
        env.hosted_minimum();
        // SAFETY: as in `Env::clear`.
        unsafe { std::env::remove_var(key) };
        let error = Config::from_env().err().map(|e| e.to_string());
        assert_eq!(error, Some(missing(key)), "{key}");
    }

    let env = Env::clear();
    env.hosted_minimum();
    env.set("CONNECTOR_TOKEN_PUBLIC_KEYS", &public_keys(&["old", "new"]));
    let settings = Config::from_env()
        .expect("config loads")
        .settings()
        .expect("settings check");
    let mut kids: Vec<&str> = settings.token_verifier.kids().collect();
    kids.sort_unstable();
    assert_eq!(kids, vec!["new", "old"]);
}

#[test]
fn unusable_connector_token_keys_are_refused_naming_the_variables() {
    for keys in [
        "[]".to_owned(),
        public_keys(&["k1", "k1"]),
        r#"[{"kid":"k1","pem":"not a key"}]"#.to_owned(),
    ] {
        let env = Env::clear();
        env.hosted_minimum();
        env.set("CONNECTOR_TOKEN_PUBLIC_KEYS", &keys);
        let refused = Config::from_env().expect("config loads").settings();
        assert!(
            matches!(refused, Err(ConfigError::Tokens(_))),
            "{keys}: {refused:?}"
        );
        let text = refused.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(text.contains("CONNECTOR_TOKEN_PUBLIC_KEYS"), "{text}");
    }
    let env = Env::clear();
    env.hosted_minimum();
    env.set("CONNECTOR_TOKEN_AUDIENCE", "");
    assert!(matches!(
        Config::from_env().expect("config loads").settings(),
        Err(ConfigError::Tokens(KeyError::Empty("audience")))
    ));
}

#[test]
fn a_dev_test_signing_key_loads_in_local_and_dev_and_is_refused_in_prod_naming_it() {
    let keys =
        || serde_json::from_str(&public_keys(&["k1", "devtest-local-stacks"])).expect("keys");
    let hosted = |environment| Config {
        environment,
        connector_local_secrets_file: None,
        connector_secret_ids: Some(vec!["connector/service".to_owned()]),
        connector_token_public_keys: keys(),
        ..local_config()
    };

    for config in [
        Config {
            connector_token_public_keys: keys(),
            ..local_config()
        },
        hosted(Environment::Develop),
    ] {
        let environment = config.environment;
        let settings = config.settings().expect("settings check");
        assert!(
            settings
                .token_verifier
                .kids()
                .any(|kid| kid == "devtest-local-stacks"),
            "{environment:?}"
        );
    }

    let refused = hosted(Environment::Production).settings();
    assert!(
        matches!(
            &refused,
            Err(ConfigError::DevTestKeyInProduction(kid)) if kid == "devtest-local-stacks"
        ),
        "{refused:?}"
    );
    let text = refused.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(
        text.contains("CONNECTOR_TOKEN_PUBLIC_KEYS") && text.contains("devtest-local-stacks"),
        "{text}"
    );

    // Production keeps every other kid.
    let production = Config {
        connector_token_public_keys: serde_json::from_str(&public_keys(&["k1", "dev-k2"]))
            .expect("keys"),
        ..hosted(Environment::Production)
    };
    assert!(production.settings().is_ok());
}

/// A token for `user` signed by `pair` as `kid`, checked by `settings`.
async fn verify_as(
    settings: &Settings,
    kid: &str,
    pair: &connector_token::KeyPair,
    user: &str,
) -> Result<connector_token::Claims, connector_token::VerifyError> {
    let now = 1_800_000_000;
    let claims = connector_token::Claims::issue(
        connector_token::Issue {
            issuer: "local".into(),
            audience: "connector-service-local".into(),
            user: connector_core::model::MacroUserId::try_from(user.to_owned()).expect("a user"),
            agent_id: None,
            agent_session_id: None,
            routine_id: None,
            ttl_secs: 60,
        },
        now,
    )
    .expect("claims");
    let signer = connector_token::PemSigner::from_pkcs8_pem(kid, pair.private_pem.as_str())
        .expect("a signer");
    let token = connector_token::mint(&signer, &claims)
        .await
        .expect("a token");
    settings.token_verifier.verify(&token, now)
}

#[tokio::test]
async fn a_dev_test_key_verifies_only_test_users() {
    let (test, other) = (
        connector_token::generate_keypair().expect("a key pair"),
        connector_token::generate_keypair().expect("a key pair"),
    );
    let settings = Config {
        environment: Environment::Develop,
        connector_local_secrets_file: None,
        connector_secret_ids: Some(vec!["connector/service".to_owned()]),
        connector_token_public_keys: vec![
            PublicKey {
                kid: "devtest-local-1".into(),
                pem: test.public_pem.clone(),
            },
            PublicKey {
                kid: "k1".into(),
                pem: other.public_pem.clone(),
            },
        ],
        ..local_config()
    }
    .settings()
    .expect("settings check");

    let test_user = "macro|x@example.com";
    let real_user = "macro|someone@macro.com";
    let verified = verify_as(&settings, "devtest-local-1", &test, test_user).await;
    assert_eq!(
        verified.map(|claims| claims.sub.to_string()),
        Ok(test_user.to_owned())
    );
    for user in [
        real_user,
        "macro|x@sub.example.com",
        "macro|x@example.com.evil.test",
    ] {
        assert_eq!(
            verify_as(&settings, "devtest-local-1", &test, user).await,
            Err(connector_token::VerifyError::Subject),
            "{user}"
        );
    }
    // Other kids still verify any user.
    assert!(verify_as(&settings, "k1", &other, real_user).await.is_ok());
}

#[test]
fn extra_callback_origins_load_in_local_and_dev_and_are_refused_in_prod() {
    let env = Env::clear();
    env.hosted_minimum();
    env.set("ENVIRONMENT", "dev");
    env.set(
        "CONNECTOR_EXTRA_CALLBACK_ORIGINS",
        r#"["https://stack.example.com:8443"]"#,
    );
    let settings = Config::from_env()
        .expect("config loads")
        .settings()
        .expect("settings check");
    let origins: Vec<String> = settings
        .extra_callback_origins
        .iter()
        .map(|url| url.origin().ascii_serialization())
        .collect();
    assert_eq!(origins, vec!["https://stack.example.com:8443"]);

    let unset = Config {
        environment: Environment::Production,
        connector_local_secrets_file: None,
        connector_secret_ids: Some(vec!["connector/prod/service".to_owned()]),
        ..local_config()
    };
    assert!(
        unset
            .settings()
            .is_ok_and(|s| s.extra_callback_origins.is_empty())
    );
    let config = Config {
        connector_extra_callback_origins: vec!["https://stack.example.com:8443".to_owned()],
        ..unset
    };
    assert!(matches!(
        config.settings(),
        Err(ConfigError::ExtraCallbackOriginsInProduction)
    ));

    let local = Config {
        connector_extra_callback_origins: vec!["http://localhost:3000".to_owned()],
        ..local_config()
    };
    assert!(local.settings().is_ok());
}

#[test]
fn an_extra_callback_origin_must_be_a_bare_origin() {
    for bad in [
        "https://stack.example.com/app",
        "https://stack.example.com/?x=1",
        "https://user@stack.example.com",
        "stack.example.com",
        "ftp://stack.example.com",
        "",
    ] {
        let config = Config {
            connector_extra_callback_origins: vec![bad.to_owned()],
            ..local_config()
        };
        assert!(
            matches!(config.settings(), Err(ConfigError::ExtraCallbackOrigin(ref t)) if t == bad),
            "{bad:?}"
        );
    }
    let dev_http = Config {
        environment: Environment::Develop,
        connector_local_secrets_file: None,
        connector_secret_ids: Some(vec!["connector/dev/service".to_owned()]),
        connector_extra_callback_origins: vec!["http://stack.example.com".to_owned()],
        ..local_config()
    };
    assert!(matches!(
        dev_http.settings(),
        Err(ConfigError::ExtraCallbackOrigin(_))
    ));
    let dev_loopback = Config {
        connector_extra_callback_origins: vec!["http://localhost:18999".to_owned()],
        ..dev_http
    };
    assert!(dev_loopback.settings().is_ok());
}

#[test]
fn a_hosted_origin_apart_from_the_public_one_is_refused_in_prod() {
    let public = Url::parse("https://connect.example.com").expect("a URL");
    let hosted = Url::parse("https://connector.example.com").expect("a URL");
    for environment in [
        Environment::Local,
        Environment::Develop,
        Environment::Production,
    ] {
        assert_eq!(
            hosted_origin(environment, public.clone(), &public).ok(),
            Some(None),
            "{environment:?}"
        );
    }
    for environment in [Environment::Local, Environment::Develop] {
        assert_eq!(
            hosted_origin(environment, hosted.clone(), &public).ok(),
            Some(Some(hosted.clone())),
            "{environment:?}"
        );
    }
    let refused = hosted_origin(Environment::Production, hosted, &public);
    assert!(
        matches!(refused, Err(ConfigError::HostedOriginInProduction { .. })),
        "{refused:?}"
    );
}
