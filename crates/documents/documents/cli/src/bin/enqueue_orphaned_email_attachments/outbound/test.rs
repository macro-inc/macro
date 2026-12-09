use super::*;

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
    assert!(Target::new(Environment::Local).is_err());

    let dev_arn = format!("{SECRET_ARN_PREFIX}macro-db-dev-Ab12Cd");
    assert!(dev.matches_secret_arn(&dev_arn));
    assert!(!prod.matches_secret_arn(&dev_arn));
    assert!(!dev.matches_secret_arn(&dev_arn.replace("569036502058", "000000000000")));
    assert!(!dev.matches_secret_arn(&dev_arn.replace("us-east-1", "us-west-2")));
    assert!(!dev.matches_secret_arn(&dev_arn.replace("dev-", "dev-copy-")));
}

#[test]
fn verifies_rds_hostname_and_makes_preview_connections_read_only() {
    let target = Target::new(Environment::Develop).expect("dev target");
    // SQLx reads PGOPTIONS here. The executable refuses that variable before
    // resolving the database, but this test calls the parser directly.
    let base = PgConnectOptions::new_without_pgpass();
    let expected_preview = base
        .clone()
        .options([("default_transaction_read_only", "on")]);
    let options = target
        .parse_database_options(DEV_DSN, false)
        .expect("valid dev DSN");
    assert_eq!(
        options.get_host(),
        "macro-db-dev.example.us-east-1.rds.amazonaws.com"
    );
    assert_eq!(options.get_port(), 5432);
    assert_eq!(options.get_database(), Some("macrodb"));
    assert!(options.get_socket().is_none());
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
    assert_eq!(options.get_options(), expected_preview.get_options());

    let options = target
        .parse_database_options(&format!("{DEV_DSN}?sslmode=require"), true)
        .expect("valid execute DSN");
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
    assert_eq!(options.get_options(), base.get_options());
}

#[test]
fn rejects_alternate_connection_targets_without_echoing_the_secret() {
    let target = Target::new(Environment::Develop).expect("dev target");
    for value in [
        DEV_DSN.replace("macro-db-dev", "macro-db-prod"),
        DEV_DSN.replace("macro-db-dev", "macro-db-dev-read-replica"),
        DEV_DSN.replace("amazonaws.com", "amazonaws.com.example.org"),
        DEV_DSN.replace("/macrodb", ":6432/macrodb"),
        DEV_DSN.replace("/macrodb", "/another_db"),
        DEV_DSN.replace("postgres://", "https://"),
        "placeholder".to_string(),
        format!("{DEV_DSN}#placeholder"),
        format!("{DEV_DSN}?sslmode=disable"),
        format!("{DEV_DSN}?sslmode=require&host=elsewhere.example.org"),
        format!("{DEV_DSN}?options=-c+search_path%3Dother"),
    ] {
        let Err(error) = target.parse_database_options(&value, false) else {
            panic!("unexpectedly accepted database URL");
        };
        assert!(!error.to_string().contains("placeholder"));
    }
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
        assert!(!tracing::enabled!(target: "http::headers", tracing::Level::TRACE));
        assert!(!tracing::enabled!(target: "smithy::body", tracing::Level::TRACE));
        assert!(tracing::enabled!(
            target: "documents_core::released_attachments::orphans",
            tracing::Level::INFO
        ));
        assert!(tracing::enabled!(tracing::Level::INFO));
    });
}

#[test]
fn refuses_overrides_even_when_no_value_was_supplied() {
    assert!(check_process_overrides(["RUST_LOG".into(), "ENVIRONMENT".into()]).is_ok());
    for key in [
        "DATABASE_URL",
        "PGHOSTADDR",
        "PGPASSFILE",
        "PGOPTIONS",
        "PGSSLROOTCERT",
        "LOCAL_AWS_URL",
        "AWS_ENDPOINT_URL",
        "AWS_ENDPOINT_URL_SECRETS_MANAGER",
        "LOG_SENSITIVE_BODIES",
        "QUEUE_URL",
        "RELEASED_EMAIL_ATTACHMENT_QUEUE_URL",
    ] {
        let error = check_process_overrides([key.into()]).expect_err("override refused");
        assert!(error.to_string().contains(key));
    }
}
