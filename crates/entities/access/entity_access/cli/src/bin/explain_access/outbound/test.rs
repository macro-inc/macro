use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest as _, Sha256};

const DEV_DSN: &str = concat!(
    "postgres://operator:placeholder",
    "@macro-db-dev.example.us-east-1.rds.amazonaws.com/macrodb"
);
const PROD_DSN: &str = concat!(
    "postgres://operator:placeholder",
    "@macro-db-prod.example.us-east-1.rds.amazonaws.com/macrodb"
);
const LOCAL_DSN: &str = "postgres://user:placeholder@localhost:5432/macrodb";

#[test]
fn maps_environments_to_local_or_account_scoped_secrets() {
    assert!(matches!(
        Target::from_environment(Environment::Local),
        Target::Local
    ));
    assert!(matches!(
        Target::from_environment(Environment::Develop),
        Target::Remote {
            environment: Environment::Develop,
            secret: "macro-db-dev",
        }
    ));
    assert!(matches!(
        Target::from_environment(Environment::Production),
        Target::Remote {
            environment: Environment::Production,
            secret: "macro-db-prod",
        }
    ));

    let dev_arn = format!("{SECRET_ARN_PREFIX}macro-db-dev-Ab12Cd");
    assert!(matches_secret_arn("macro-db-dev", &dev_arn));
    assert!(!matches_secret_arn("macro-db-prod", &dev_arn));
    assert!(!matches_secret_arn(
        "macro-db-dev",
        &dev_arn.replace("569036502058", "000000000000")
    ));
    assert!(!matches_secret_arn(
        "macro-db-dev",
        &dev_arn.replace("us-east-1", "us-west-2")
    ));
    assert!(!matches_secret_arn(
        "macro-db-dev",
        &dev_arn.replace("dev-", "dev-copy-")
    ));
}

#[test]
fn verifies_remote_rds_target_enforces_verify_full_and_read_only() {
    let options = parse_remote_database_options(Environment::Develop, "macro-db-dev", DEV_DSN)
        .expect("valid dev DSN");
    assert_eq!(
        options.get_host(),
        "macro-db-dev.example.us-east-1.rds.amazonaws.com"
    );
    assert_eq!(options.get_port(), 5432);
    assert_eq!(options.get_database(), Some("macrodb"));
    assert_eq!(options.get_application_name(), Some("explain_access"));
    assert!(options.get_socket().is_none());
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
    assert!(
        options
            .get_options()
            .is_some_and(|opts| opts.contains("default_transaction_read_only=on"))
    );

    let options = parse_remote_database_options(
        Environment::Production,
        "macro-db-prod",
        &format!("{PROD_DSN}?sslmode=require"),
    )
    .expect("valid prod DSN");
    assert_eq!(
        options.get_host(),
        "macro-db-prod.example.us-east-1.rds.amazonaws.com"
    );
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
    assert!(
        options
            .get_options()
            .is_some_and(|opts| opts.contains("default_transaction_read_only=on"))
    );
}

#[test]
fn rejects_cross_environment_and_malformed_remote_targets_without_echoing_secret() {
    for value in [
        PROD_DSN.to_owned(),
        LOCAL_DSN.to_owned(),
        DEV_DSN.replace("macro-db-dev", "macro-db-dev-read-replica"),
        DEV_DSN.replace("amazonaws.com", "amazonaws.com.example.org"),
        DEV_DSN.replace("/macrodb", ":6432/macrodb"),
        DEV_DSN.replace("/macrodb", "/another_db"),
        DEV_DSN.replace("postgres://", "https://"),
        DEV_DSN.replace(":placeholder", ""),
        "placeholder".to_owned(),
        format!("{DEV_DSN}#placeholder"),
        format!("{DEV_DSN}?sslmode=disable"),
        format!("{DEV_DSN}?sslmode=require&host=elsewhere.example.org"),
        format!("{DEV_DSN}?options=-c+search_path%3Dother"),
        DEV_DSN.replace(
            "operator:",
            "operator%00default_transaction_read_only%00off:",
        ),
        DEV_DSN.replace(":placeholder", ":place%00holder"),
    ] {
        let Err(error) =
            parse_remote_database_options(Environment::Develop, "macro-db-dev", &value)
        else {
            panic!("unexpectedly accepted remote database URL: {value}");
        };
        assert!(!error.to_string().contains("placeholder"), "{error}");
    }
}

#[test]
fn accepts_valid_local_loopback_urls_and_enforces_read_only() {
    for (dsn, expected_host, expected_port) in [
        (LOCAL_DSN, "localhost", 5432),
        (
            "postgresql://devuser@127.0.0.1:5433/macrodb_test?sslmode=disable",
            "127.0.0.1",
            5433,
        ),
        ("postgres://user:placeholder@[::1]/macrodb", "::1", 5432),
    ] {
        let options = parse_local_database_options(dsn).expect("valid local DSN");
        assert_eq!(options.get_host(), expected_host);
        assert_eq!(options.get_port(), expected_port);
        assert_eq!(options.get_application_name(), Some("explain_access"));
        assert!(
            options
                .get_options()
                .is_some_and(|opts| opts.contains("default_transaction_read_only=on"))
        );
    }
}

#[test]
fn rejects_non_local_and_malformed_local_urls_without_echoing_secret() {
    for value in [
        DEV_DSN.to_owned(),
        PROD_DSN.to_owned(),
        "postgres://user:placeholder@10.0.0.1:5432/macrodb".to_owned(),
        "postgres://user:placeholder@0.0.0.0:5432/macrodb".to_owned(),
        "postgres://user:placeholder@localhost.example.com:5432/macrodb".to_owned(),
        "https://user:placeholder@localhost:5432/macrodb".to_owned(),
        "postgres://user:placeholder@localhost:5432/".to_owned(),
        "postgres://:placeholder@localhost:5432/macrodb".to_owned(),
        format!("{LOCAL_DSN}#placeholder"),
        format!("{LOCAL_DSN}?host=macro-db-prod.example.us-east-1.rds.amazonaws.com"),
        format!("{LOCAL_DSN}?options=-c+default_transaction_read_only%3Doff"),
        format!("{LOCAL_DSN}?sslmode=unknown"),
        "postgres://u%00default_transaction_read_only%00off:placeholder@localhost:5432/macrodb"
            .to_owned(),
        "postgres://user:place%00holder@localhost:5432/macrodb".to_owned(),
        "postgres://user:placeholder@localhost:5432/macrodb%00default_transaction_read_only%00off"
            .to_owned(),
        "placeholder".to_owned(),
    ] {
        let Err(error) = parse_local_database_options(&value) else {
            panic!("unexpectedly accepted local database URL: {value}");
        };
        assert!(!error.to_string().contains("placeholder"), "{error}");
    }
}

#[test]
fn ambient_override_guard_matches_selected_environment() {
    assert!(
        check_process_overrides(
            Environment::Local,
            ["DATABASE_URL".into(), "RUST_LOG".into()]
        )
        .is_ok()
    );
    for key in ["PGHOST", "PGPASSWORD", "PGOPTIONS", "LOG_SENSITIVE_BODIES"] {
        let error = check_process_overrides(Environment::Local, [key.into()])
            .expect_err("local should refuse override");
        assert!(error.to_string().contains(key));
    }

    for env in [Environment::Develop, Environment::Production] {
        assert!(check_process_overrides(env, ["RUST_LOG".into()]).is_ok());
        for key in [
            "DATABASE_URL",
            "PGHOST",
            "PGHOSTADDR",
            "PGPASSWORD",
            "PGPASSFILE",
            "PGOPTIONS",
            "PGSSLCERT",
            "PGSSLKEY",
            "LOCAL_AWS_URL",
            "AWS_ENDPOINT_URL",
            "AWS_ENDPOINT_URL_SECRETS_MANAGER",
            "LOG_SENSITIVE_BODIES",
        ] {
            let error =
                check_process_overrides(env, [key.into()]).expect_err("remote should refuse");
            assert!(error.to_string().contains(key));
        }
    }
}

#[test]
fn embedded_rds_roots_match_the_database_collector_pin() {
    let collector = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../../infra/stacks/observability/nixos/database-collector/host.nix"
    ));
    let hash = STANDARD.encode(Sha256::digest(RDS_CA));
    assert!(collector.contains(&format!("hash = \"sha256-{hash}\";")));
}

#[test]
fn operator_log_directives_cannot_enable_credential_tracing() {
    let filter = EnvFilter::new(
        "trace,aws_smithy_runtime::client::orchestrator::http=trace,aws_sdk_secretsmanager=trace,sqlx=trace,hyper_util=trace",
    );
    tracing::subscriber::with_default(subscriber(filter, std::io::sink), || {
        assert!(!tracing::enabled!(
            target: "aws_smithy_runtime::client::orchestrator::http", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(
            target: "aws_sdk_secretsmanager::operation::get_secret_value", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(target: "hyper_util::client", tracing::Level::TRACE));
        assert!(!tracing::enabled!(target: "sqlx::query", tracing::Level::TRACE));
        assert!(tracing::enabled!(target: "explain_access", tracing::Level::INFO));
    });
}
