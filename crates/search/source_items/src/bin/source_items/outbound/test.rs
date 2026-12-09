use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest as _, Sha256};

const DEV_DSN: &str = concat!(
    "postgres://operator:placeholder",
    "@macro-db-dev.example.us-east-1.rds.amazonaws.com/macrodb"
);

#[test]
fn binds_secrets_to_deployment_and_aws_account() {
    let dev = Target::new(Environment::Develop).expect("dev target");
    assert_eq!(dev.secret, "macro-db-dev");
    let prod = Target::new(Environment::Production).expect("prod target");
    assert_eq!(prod.secret, "macro-db-prod");
    assert!(matches!(
        Target::new(Environment::Local),
        Err(TargetError::Refused(_))
    ));

    let dev_arn = format!("{SECRET_ARN_PREFIX}macro-db-dev-Ab12Cd");
    assert!(dev.matches_secret_arn(&dev_arn));
    assert!(!prod.matches_secret_arn(&dev_arn));
    assert!(!dev.matches_secret_arn(&dev_arn.replace("569036502058", "000000000000")));
    assert!(!dev.matches_secret_arn(&dev_arn.replace("us-east-1", "us-west-2")));
    assert!(!dev.matches_secret_arn(&dev_arn.replace("dev-", "dev-copy-")));
    assert!(!dev.matches_secret_arn(&format!("{SECRET_ARN_PREFIX}macro-db-dev-short")));
}

#[test]
fn verifies_rds_hostname_and_sets_read_only_for_non_mutating_modes() {
    let target = Target::new(Environment::Develop).expect("dev target");
    let options = target
        .parse_database_options(DEV_DSN, AccessMode::ReadOnly)
        .expect("valid dev DSN");
    assert_eq!(
        options.get_host(),
        "macro-db-dev.example.us-east-1.rds.amazonaws.com"
    );
    assert_eq!(options.get_port(), 5432);
    assert_eq!(options.get_database(), Some("macrodb"));
    assert!(options.get_socket().is_none());
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
    assert!(
        options
            .get_options()
            .is_some_and(|options| options.contains("default_transaction_read_only=on"))
    );

    let options = target
        .parse_database_options(&format!("{DEV_DSN}?sslmode=require"), AccessMode::ReadWrite)
        .expect("valid read-write DSN");
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
    assert!(
        options
            .get_options()
            .is_none_or(|options| !options.contains("default_transaction_read_only"))
    );
}

#[test]
fn rejects_invalid_or_cross_env_targets_as_refused_without_echoing_secret() {
    let target = Target::new(Environment::Develop).expect("dev target");
    for value in [
        DEV_DSN.replace("macro-db-dev", "macro-db-prod"),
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
    ] {
        let Err(TargetError::Refused(message)) =
            target.parse_database_options(&value, AccessMode::ReadOnly)
        else {
            panic!("expected TargetError::Refused for database URL");
        };
        assert!(!message.contains("placeholder"));
        assert!(!message.contains("operator"));
    }
}

#[test]
fn rejects_ambient_override_env_vars_and_allows_unrelated_keys() {
    assert!(check_process_overrides([OsString::from("PATH"), OsString::from("HOME")]).is_ok());
    assert!(check_process_overrides([OsString::from("pghost")]).is_ok());

    for key in [
        "DATABASE_URL",
        "PGHOST",
        "PGPASSWORD",
        "PGOPTIONS",
        "PGSSLMODE",
        "LOCAL_AWS_URL",
        "AWS_ENDPOINT_URL",
        "AWS_ENDPOINT_URL_SECRETS_MANAGER",
        "LOG_SENSITIVE_BODIES",
    ] {
        let Err(TargetError::Refused(message)) = check_process_overrides([OsString::from(key)])
        else {
            panic!("expected TargetError::Refused for ambient override {key}");
        };
        assert!(message.contains(key), "{message}");
    }
}

#[test]
fn embedded_rds_roots_match_the_database_collector_pin() {
    let collector = include_str!(
        "../../../../../../../infra/stacks/observability/nixos/database-collector/host.nix"
    );
    let hash = STANDARD.encode(Sha256::digest(RDS_CA));
    assert!(collector.contains(&format!("hash = \"sha256-{hash}\";")));
}

#[test]
fn operator_log_directives_cannot_enable_credential_tracing() {
    let filter = EnvFilter::new(
        "trace,aws_smithy_runtime::client::orchestrator::http=trace,aws_sdk_secretsmanager=trace,sqlx=trace,hyper_util=trace,http=trace",
    );
    tracing::subscriber::with_default(subscriber(filter, std::io::sink), || {
        assert!(!tracing::enabled!(
            target: "aws_smithy_runtime::client::orchestrator::http", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(
            target: "aws_sdk_secretsmanager::operation::get_secret_value", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(target: "hyper_util::client", tracing::Level::TRACE));
        assert!(!tracing::enabled!(target: "http::request", tracing::Level::TRACE));
        assert!(!tracing::enabled!(target: "sqlx::query", tracing::Level::TRACE));
        assert!(tracing::enabled!(target: "source_items", tracing::Level::INFO));
        assert!(tracing::enabled!(target: "source_items::backfill", tracing::Level::INFO));
    });
}
