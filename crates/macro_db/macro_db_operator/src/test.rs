use super::*;

#[test]
fn refuses_cross_environment_database_and_url_redirects() {
    let host = "macro-db-dev.example.us-east-1.rds.amazonaws.com";
    let url = format!("postgres://user:placeholder@{host}:5432/macrodb");
    let options = database_options("macro-db-dev", &url).expect("dev RDS connection options");
    assert_eq!(options.get_host(), host);
    assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));

    for url in [
        url.replace("macro-db-dev", "macro-db-prod"),
        url.replace("macro-db-dev", "macro-db-dev-read-replica"),
        url.replace("amazonaws.com", "amazonaws.com.example.org"),
        "invalid:placeholder".to_owned(),
        url.replace(":5432", ":6432"),
        url.replace("/macrodb", "/another-db"),
        url.replace(":placeholder", ""),
        format!("{url}?host=other"),
        format!("{url}?sslmode=disable"),
    ] {
        let error = database_options("macro-db-dev", &url).expect_err("invalid target");
        assert!(!error.to_string().contains("placeholder"));
    }
}

#[test]
fn refuses_ambient_target_and_credential_overrides() {
    assert!(check_process_overrides(["RUST_LOG".into(), "ENVIRONMENT".into()], &[]).is_ok());
    for key in [
        "DATABASE_URL",
        "PGHOSTADDR",
        "PGPASSWORD",
        "PGOPTIONS",
        "PGSSLKEY",
        "PGSSLCERT",
        "LOG_SENSITIVE_BODIES",
        "AWS_ENDPOINT_URL",
        "AWS_ENDPOINT_URL_S3",
        "LOCAL_AWS_URL",
        "CALLER_SECRET",
    ] {
        let error = check_process_overrides([key.into()], &["CALLER_SECRET"])
            .expect_err("override refused");
        assert!(error.to_string().contains(key));
    }
}

#[test]
fn operator_directives_cannot_enable_aws_credential_tracing() {
    let operator_filter = EnvFilter::new(
        "trace,aws_smithy_runtime::client::orchestrator::http=trace,aws_sdk_secretsmanager=trace",
    );
    tracing::subscriber::with_default(subscriber(operator_filter), || {
        assert!(!tracing::enabled!(
            target: "aws_smithy_runtime::client::orchestrator::http", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(
            target: "aws_sdk_secretsmanager::operation::get_secret_value", tracing::Level::TRACE
        ));
        assert!(tracing::enabled!(tracing::Level::INFO));
    });
}
