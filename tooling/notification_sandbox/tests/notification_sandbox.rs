//! Process-level CLI tests verifying exit codes, stream separation, and fail-closed refusals.

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_notification_sandbox");
const VALID_ARN: &str = "arn:aws:sns:us-east-1:123456789012:endpoint/APNS/macro-app/12345678-1234-1234-1234-123456789012";

#[test]
fn clap_owns_help_and_argument_errors() {
    let help = Command::new(BIN)
        .env_clear()
        .arg("--help")
        .output()
        .expect("run --help");
    assert_eq!(help.status.code(), Some(0));
    let help_stdout = String::from_utf8(help.stdout).expect("utf8 help");
    assert!(help_stdout.contains("--database-url"));
    assert!(help_stdout.contains("--redis-uri"));
    assert!(help_stdout.contains("--recipient-email"));
    assert!(help_stdout.contains("--from-email"));
    assert!(help_stdout.contains("--sns-mode"));
    assert!(help_stdout.contains("--endpoint-arn"));
    assert!(help_stdout.contains("--num-endpoints"));
    assert!(help_stdout.contains("--yes"));
    assert!(!help_stdout.contains("--env"));
    assert!(help.stderr.is_empty());

    let bad_env = Command::new(BIN)
        .env_clear()
        .args(["--env", "prod"])
        .output()
        .expect("run unsupported --env");
    assert_eq!(bad_env.status.code(), Some(2));
    assert!(bad_env.stdout.is_empty());
    assert!(String::from_utf8_lossy(&bad_env.stderr).contains("--env"));

    let zero_endpoints = Command::new(BIN)
        .env_clear()
        .args(["--num-endpoints", "0"])
        .output()
        .expect("run --num-endpoints 0");
    assert_eq!(zero_endpoints.status.code(), Some(2));
    assert!(zero_endpoints.stdout.is_empty());

    let bad_arn = Command::new(BIN)
        .env_clear()
        .args(["--endpoint-arn", "not-an-sns-arn"])
        .output()
        .expect("run invalid --endpoint-arn");
    assert_eq!(bad_arn.status.code(), Some(2));
    assert!(bad_arn.stdout.is_empty());
}

#[test]
fn refuses_ambient_pg_and_sensitive_logging_overrides_without_echoing_values() {
    let secret = "ambient-pg-secret-value-never-echo";
    for key in [
        "PGHOST",
        "PGHOSTADDR",
        "PGPORT",
        "PGUSER",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGDATABASE",
        "PGOPTIONS",
        "PGSERVICE",
        "PGSSLMODE",
        "PG_CUSTOM_FLAG",
        "LOG_SENSITIVE_BODIES",
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(key, secret)
            .env("RUST_LOG", "trace")
            .stdin(Stdio::null())
            .output()
            .expect("run with ambient override");

        assert_eq!(output.status.code(), Some(3), "{key}");
        assert!(output.stdout.is_empty(), "{key}");
        let stderr = String::from_utf8(output.stderr).expect("utf8 stderr");
        assert!(stderr.contains(key), "{key}: {stderr}");
        assert!(!stderr.contains(secret), "{key}: {stderr}");
    }
}

#[test]
fn refuses_non_loopback_postgres_and_redis_urls_without_echoing_secrets() {
    let pg_secret = "pg-secret-password-abc";
    let redis_secret = "redis-secret-token-xyz";

    let remote_pg_flag = Command::new(BIN)
        .env_clear()
        .env("RUST_LOG", "trace")
        .args([
            "--database-url",
            &format!("postgres://admin:{pg_secret}@macro-db-prod.us-east-1.rds.amazonaws.com:5432/macrodb"),
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run remote postgres flag");
    assert_eq!(remote_pg_flag.status.code(), Some(3));
    assert!(remote_pg_flag.stdout.is_empty());
    let stderr = String::from_utf8(remote_pg_flag.stderr).expect("utf8");
    assert!(stderr.contains("PostgreSQL URL"));
    assert!(!stderr.contains(pg_secret), "{stderr}");
    assert!(!stderr.contains("macro-db-prod"), "{stderr}");

    let remote_pg_env = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://admin:{pg_secret}@10.0.0.5:5432/macrodb"),
        )
        .stdin(Stdio::null())
        .output()
        .expect("run remote DATABASE_URL");
    assert_eq!(remote_pg_env.status.code(), Some(3));
    assert!(remote_pg_env.stdout.is_empty());
    let stderr = String::from_utf8(remote_pg_env.stderr).expect("utf8");
    assert!(stderr.contains("PostgreSQL URL"));
    assert!(!stderr.contains(pg_secret), "{stderr}");

    let unsafe_pg_query = Command::new(BIN)
        .env_clear()
        .args([
            "--database-url",
            &format!("postgres://admin:{pg_secret}@127.0.0.1:5432/macrodb?host=evil.internal"),
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run unsafe postgres query param");
    assert_eq!(unsafe_pg_query.status.code(), Some(3));
    assert!(unsafe_pg_query.stdout.is_empty());
    let stderr = String::from_utf8(unsafe_pg_query.stderr).expect("utf8");
    assert!(stderr.contains("PostgreSQL URL"));
    assert!(!stderr.contains(pg_secret), "{stderr}");
    assert!(!stderr.contains("evil.internal"), "{stderr}");

    let remote_redis_env = Command::new(BIN)
        .env_clear()
        .env(
            "REDIS_URI",
            format!("redis://:{redis_secret}@redis.dev.internal:6379/0"),
        )
        .stdin(Stdio::null())
        .output()
        .expect("run remote REDIS_URI");
    assert_eq!(remote_redis_env.status.code(), Some(3));
    assert!(remote_redis_env.stdout.is_empty());
    let stderr = String::from_utf8(remote_redis_env.stderr).expect("utf8");
    assert!(stderr.contains("Redis URL"));
    assert!(!stderr.contains(redis_secret), "{stderr}");
    assert!(!stderr.contains("redis.dev.internal"), "{stderr}");
}

#[test]
fn refuses_real_sns_without_yes_on_non_tty_and_mock_with_endpoint_arn() {
    let unconfirmed = Command::new(BIN)
        .env_clear()
        .args([
            "--sns-mode",
            "real",
            "--endpoint-arn",
            VALID_ARN,
            "--recipient-email",
            "sandbox-user@example.com",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run real sns without --yes on non-tty");
    assert_eq!(unconfirmed.status.code(), Some(3));
    assert!(unconfirmed.stdout.is_empty());
    let stderr = String::from_utf8(unconfirmed.stderr).expect("utf8");
    assert!(stderr.contains(VALID_ARN), "{stderr}");
    assert!(stderr.contains("sandbox-user@example.com"), "{stderr}");
    assert!(stderr.contains("notification_sandbox refused:"), "{stderr}");

    let mock_with_arn = Command::new(BIN)
        .env_clear()
        .args(["--sns-mode", "mock", "--endpoint-arn", VALID_ARN])
        .stdin(Stdio::null())
        .output()
        .expect("run mock sns with endpoint arn");
    assert_eq!(mock_with_arn.status.code(), Some(3));
    assert!(mock_with_arn.stdout.is_empty());
    let stderr = String::from_utf8(mock_with_arn.stderr).expect("utf8");
    assert!(stderr.contains("--endpoint-arn"), "{stderr}");
}

#[test]
fn non_tty_missing_wizard_inputs_fails_cleanly_without_panic() {
    let output = Command::new(BIN)
        .env_clear()
        .stdin(Stdio::null())
        .output()
        .expect("run non-tty without flags");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf8");
    assert!(stderr.contains("notification_sandbox failed:"), "{stderr}");
    assert!(stderr.contains("interactive terminal required"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
}

#[test]
fn operational_connection_failure_exits_one_with_empty_stdout_and_no_secret_echo() {
    let pg_secret = "local-unused-port-secret-777";
    let hmac_secret = "local-hmac-secret-never-echo";
    let output = Command::new(BIN)
        .env_clear()
        .env("URL_SIGNING_HMAC", hmac_secret)
        .env("RUST_LOG", "trace")
        .args([
            "--database-url",
            &format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
            "--redis-uri",
            "redis://127.0.0.1:1",
            "--recipient-email",
            "sandbox-user@example.com",
            "--sns-mode",
            "mock",
            "--num-endpoints",
            "1",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run against unreachable local loopback port");

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf8");
    assert!(
        stderr.contains("notification_sandbox failed: could not connect to local PostgreSQL"),
        "{stderr}"
    );
    assert!(!stderr.contains(pg_secret), "{stderr}");
    assert!(!stderr.contains(hmac_secret), "{stderr}");
}
