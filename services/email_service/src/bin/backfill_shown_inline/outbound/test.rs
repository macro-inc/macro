use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest as _, Sha256};

const DEV_DSN: &str = concat!(
    "postgres://operator:placeholder",
    "@macro-db-dev.example.us-east-1.rds.amazonaws.com/macrodb"
);

#[test]
fn binds_remote_secrets_to_their_deployment_and_account() {
    assert_eq!(
        Target::new(Environment::Develop).secret(),
        Some("macro-db-dev")
    );
    assert_eq!(
        Target::new(Environment::Production).secret(),
        Some("macro-db-prod")
    );
    assert_eq!(Target::new(Environment::Local).secret(), None);

    let dev_arn = format!("{SECRET_ARN_PREFIX}macro-db-dev-Ab12Cd");
    assert!(matches_secret_arn(&dev_arn, "macro-db-dev"));
    assert!(!matches_secret_arn(&dev_arn, "macro-db-prod"));
    assert!(!matches_secret_arn(
        &dev_arn.replace("569036502058", "000000000000"),
        "macro-db-dev"
    ));
    assert!(!matches_secret_arn(
        &dev_arn.replace("dev-", "dev-copy-"),
        "macro-db-dev"
    ));
}

#[test]
fn verifies_the_rds_primary_without_echoing_the_secret() {
    let target = Target::new(Environment::Develop);
    let options = target
        .parse_remote_options("macro-db-dev", DEV_DSN)
        .expect("valid dev DSN");
    assert_eq!(
        options.get_host(),
        "macro-db-dev.example.us-east-1.rds.amazonaws.com"
    );
    assert_eq!(options.get_database(), Some("macrodb"));
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));

    for value in [
        DEV_DSN.replace("macro-db-dev", "macro-db-prod"),
        DEV_DSN.replace("macro-db-dev", "macro-db-dev-read-replica"),
        DEV_DSN.replace("amazonaws.com", "amazonaws.com.example.org"),
        DEV_DSN.replace("/macrodb", ":6432/macrodb"),
        DEV_DSN.replace("/macrodb", "/another_db"),
        DEV_DSN.replace(":placeholder", ""),
        "placeholder".to_owned(),
        format!("{DEV_DSN}?sslmode=disable"),
        format!("{DEV_DSN}?options=-c+search_path%3Dother"),
    ] {
        let Err(error) = target.parse_remote_options("macro-db-dev", &value) else {
            panic!("unexpectedly accepted database URL");
        };
        assert!(!format!("{error:?}").contains("placeholder"));
    }
}

#[test]
fn local_runs_only_reach_a_loopback_database() {
    let options = Target::parse_local_options("postgres://user:password@127.0.0.1:56474/macrodb")
        .expect("loopback database");
    assert_eq!(options.get_host(), "127.0.0.1");
    assert_eq!(options.get_port(), 56474);
    assert_eq!(options.get_database(), Some("macrodb"));
    Target::parse_local_options("postgres://user@localhost/macrodb").expect("localhost");

    for value in [
        DEV_DSN,
        "postgres://user:password@10.0.0.5/macrodb",
        "postgres://user:password@127.0.0.1/macrodb?host=elsewhere.example.org",
        "postgres://user:password@127.0.0.1/",
        "https://127.0.0.1/macrodb",
    ] {
        assert!(Target::parse_local_options(value).is_err(), "{value}");
    }
}

#[test]
fn refuses_ambient_overrides_and_allows_database_url_only_locally() {
    let local = Target::new(Environment::Local);
    let dev = Target::new(Environment::Develop);
    assert!(
        local
            .check_process_overrides(["DATABASE_URL".into(), "RUST_LOG".into()])
            .is_ok()
    );
    assert!(
        dev.check_process_overrides(["DATABASE_URL".into()])
            .is_err()
    );
    for key in [
        "PGHOST",
        "PGPASSWORD",
        "PGOPTIONS",
        "AWS_ENDPOINT_URL",
        "AWS_ENDPOINT_URL_SECRETS_MANAGER",
        "LOCAL_AWS_URL",
        "LOG_SENSITIVE_BODIES",
    ] {
        assert!(
            local.check_process_overrides([key.into()]).is_err(),
            "{key}"
        );
        assert!(dev.check_process_overrides([key.into()]).is_err(), "{key}");
    }
}

#[test]
fn embedded_rds_roots_match_the_database_collector_pin() {
    let collector = include_str!(
        "../../../../../../infra/stacks/observability/nixos/database-collector/host.nix"
    );
    let hash = STANDARD.encode(Sha256::digest(RDS_CA));
    assert!(collector.contains(&format!("hash = \"sha256-{hash}\";")));
}

#[test]
fn operator_log_directives_cannot_enable_credential_tracing() {
    let filter = EnvFilter::new(
        "trace,aws_smithy_runtime::client::orchestrator::http=trace,aws_sdk_secretsmanager=trace,sqlx=trace",
    );
    tracing::subscriber::with_default(subscriber(filter, std::io::sink), || {
        assert!(!tracing::enabled!(
            target: "aws_smithy_runtime::client::orchestrator::http", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(
            target: "aws_sdk_secretsmanager::operation::get_secret_value", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(target: "sqlx::query", tracing::Level::TRACE));
        assert!(tracing::enabled!(tracing::Level::INFO));
    });
}
