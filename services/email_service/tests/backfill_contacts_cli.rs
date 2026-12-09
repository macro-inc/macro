//! Process-level tests for `backfill_contacts` exit codes, stream separation,
//! target safety refusals, and secret/PII redaction.

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_backfill_contacts");

#[test]
fn clap_owns_help_and_usage_errors() {
    let help = Command::new(BIN)
        .env_clear()
        .arg("--help")
        .output()
        .expect("run --help");
    assert_eq!(help.status.code(), Some(0));
    assert!(help.stderr.is_empty());
    let stdout = String::from_utf8(help.stdout).expect("utf-8 help");
    assert!(stdout.contains("--env"));
    assert!(stdout.contains("--macro-id"));
    assert!(stdout.contains("--contacts-queue"));
    assert!(stdout.contains("--execute"));
    assert!(stdout.contains("--yes"));
    assert!(stdout.contains("--json"));

    let missing_env = Command::new(BIN)
        .env_clear()
        .args(["--macro-id", "macro|alice@example.com"])
        .output()
        .expect("run without --env");
    assert_eq!(missing_env.status.code(), Some(2));
    assert!(missing_env.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing_env.stderr).contains("--env"));

    let invalid_env = Command::new(BIN)
        .env_clear()
        .args(["--env", "staging", "--macro-id", "macro|alice@example.com"])
        .output()
        .expect("run with invalid --env");
    assert_eq!(invalid_env.status.code(), Some(2));
    assert!(invalid_env.stdout.is_empty());
    assert!(String::from_utf8_lossy(&invalid_env.stderr).contains("--env"));

    let invalid_macro_id = Command::new(BIN)
        .env_clear()
        .args(["--env", "local", "--macro-id", "not-a-macro-id"])
        .output()
        .expect("run with invalid --macro-id");
    assert_eq!(invalid_macro_id.status.code(), Some(2));
    assert!(invalid_macro_id.stdout.is_empty());
    assert!(String::from_utf8_lossy(&invalid_macro_id.stderr).contains("--macro-id"));

    let stray_yes = Command::new(BIN)
        .env_clear()
        .args(["--env", "local", "--yes"])
        .output()
        .expect("run --yes without --execute");
    assert_eq!(stray_yes.status.code(), Some(2));
    assert!(stray_yes.stdout.is_empty());
    assert!(String::from_utf8_lossy(&stray_yes.stderr).contains("--execute"));
}

#[test]
fn refuses_ambient_environment_mismatch_with_exit_3() {
    for (cli_env, ambient_env) in [("dev", "prod"), ("local", "dev"), ("prod", "staging")] {
        let output = Command::new(BIN)
            .env_clear()
            .env("ENVIRONMENT", ambient_env)
            .args([
                "--env",
                cli_env,
                "--macro-id",
                "macro|alice@example.com",
                "--json",
            ])
            .stdin(Stdio::null())
            .output()
            .expect("run with mismatched ENVIRONMENT");

        assert_eq!(
            output.status.code(),
            Some(3),
            "cli={cli_env} ambient={ambient_env}"
        );
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("ENVIRONMENT"), "{stderr}");
    }
}

#[test]
fn refuses_ambient_pg_and_sensitive_logging_overrides_without_echoing_values() {
    let secret = "ambient-pg-secret-value-999";
    for key in [
        "PGHOST",
        "PGHOSTADDR",
        "PGPORT",
        "PGUSER",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGDATABASE",
        "PGOPTIONS",
        "PGSSLMODE",
        "PG_FUTURE_VAR",
        "LOG_SENSITIVE_BODIES",
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(key, secret)
            .env("RUST_LOG", "trace")
            .args(["--env", "local", "--macro-id", "macro|alice@example.com"])
            .stdin(Stdio::null())
            .output()
            .expect("run with ambient override");

        assert_eq!(output.status.code(), Some(3), "{key}");
        assert!(output.stdout.is_empty(), "{key}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains(key), "{key}: {stderr}");
        assert!(!stderr.contains(secret), "{key}: {stderr}");
    }

    for aws_key in ["LOCAL_AWS_URL", "AWS_ENDPOINT_URL", "AWS_ENDPOINT_URL_SQS"] {
        let output = Command::new(BIN)
            .env_clear()
            .env(aws_key, "http://127.0.0.1:4566")
            .args(["--env", "prod", "--macro-id", "macro|alice@example.com"])
            .stdin(Stdio::null())
            .output()
            .expect("run prod with local AWS override");

        assert_eq!(output.status.code(), Some(3), "{aws_key}");
        assert!(output.stdout.is_empty(), "{aws_key}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains(aws_key), "{aws_key}: {stderr}");
    }
}

#[test]
fn refuses_loopback_and_remote_database_url_mismatches_without_echoing_secrets() {
    let secret = "pg-secret-password-xyz-42";

    let cases = [
        (
            "local",
            format!(
                "postgres://admin:{secret}@macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"
            ),
        ),
        (
            "prod",
            format!("postgres://admin:{secret}@127.0.0.1:5432/macrodb?sslmode=require"),
        ),
        (
            "dev",
            format!("postgres://admin:{secret}@localhost:5432/macrodb?sslmode=require"),
        ),
        (
            "dev",
            format!(
                "postgres://admin:{secret}@macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"
            ),
        ),
        (
            "local",
            format!("postgres://admin:{secret}@127.0.0.1:5432/macrodb?host=evil.internal"),
        ),
        (
            "prod",
            format!("postgres://admin:{secret}@db.prod.example.com:5432/macrodb?sslmode=disable"),
        ),
    ];

    for (env_name, db_url) in cases {
        let output = Command::new(BIN)
            .env_clear()
            .env("DATABASE_URL", &db_url)
            .env("RUST_LOG", "trace")
            .args([
                "--env",
                env_name,
                "--macro-id",
                "macro|alice@example.com",
                "--json",
            ])
            .stdin(Stdio::null())
            .output()
            .expect("run with mismatched DATABASE_URL");

        assert_eq!(output.status.code(), Some(3), "env={env_name}");
        assert!(output.stdout.is_empty(), "env={env_name}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(
            stderr.contains("PostgreSQL URL"),
            "env={env_name}: {stderr}"
        );
        assert!(!stderr.contains(secret), "env={env_name}: {stderr}");
        assert!(
            !stderr.contains("evil.internal"),
            "env={env_name}: {stderr}"
        );
        assert!(
            !stderr.contains("alice@example.com"),
            "env={env_name}: {stderr}"
        );
    }
}

#[test]
fn refuses_cross_env_contacts_queue_with_exit_3() {
    for (env_name, env_var, queue_value) in [
        ("dev", "CONTACTS_QUEUE", "contacts-queue-prod"),
        (
            "dev",
            "CONTACTS_QUEUE",
            "https://sqs.us-east-1.amazonaws.com/123456789012/contacts-queue-prod",
        ),
        ("prod", "CONTACTS_QUEUE", "contacts-queue-dev"),
        (
            "prod",
            "CONTACTS_QUEUE",
            "http://127.0.0.1:4566/000000000000/contacts-queue",
        ),
        ("local", "CONTACTS_QUEUE", "contacts-queue-prod"),
        (
            "local",
            "CONTACTS_QUEUE",
            "https://sqs.us-east-1.amazonaws.com/123456789012/contacts-queue",
        ),
        ("dev", "OVERRIDE_CONTACTS_QUEUE", "contacts-queue-prod"),
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(env_var, queue_value)
            .args(["--env", env_name, "--macro-id", "macro|alice@example.com"])
            .stdin(Stdio::null())
            .output()
            .expect("run with cross-env contacts queue");

        assert_eq!(
            output.status.code(),
            Some(3),
            "env={env_name} {env_var}={queue_value}"
        );
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("contacts queue"), "{stderr}");
    }
}

#[test]
fn refuses_non_tty_execute_without_yes_with_exit_3() {
    let output = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            "postgres://localuser:secret@127.0.0.1:5432/macrodb?sslmode=disable",
        )
        .env("LOCAL_AWS_URL", "http://127.0.0.1:4566")
        .args([
            "--env",
            "local",
            "--macro-id",
            "macro|alice@example.com",
            "--execute",
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run non-tty --execute without --yes");

    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("--yes"), "{stderr}");
    assert!(!stderr.contains("secret"), "{stderr}");
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
}

#[test]
fn operational_connection_failure_exits_1_without_echoing_secrets_or_emails() {
    let pg_secret = "local-unused-port-pg-secret-777";
    let posthog_secret = "phc_secret_posthog_key_888";

    let output = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
        )
        .env("POSTHOG_API_KEY", posthog_secret)
        .env("RUST_LOG", "trace")
        .args([
            "--env",
            "local",
            "--macro-id",
            "macro|alice@example.com",
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run against unreachable loopback port");

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert!(
        stderr.contains("could not connect to PostgreSQL at 127.0.0.1:1/macrodb"),
        "{stderr}"
    );
    assert!(!stderr.contains(pg_secret), "{stderr}");
    assert!(!stderr.contains(posthog_secret), "{stderr}");
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
}
