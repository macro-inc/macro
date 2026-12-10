//! Process-level tests for `reverse_sfs_mappings` exit codes, stream separation,
//! target safety refusals, scope enforcement, and secret redaction.

use std::process::{Command, Stdio};

use uuid::Uuid;

const BIN: &str = env!("CARGO_BIN_EXE_reverse_sfs_mappings");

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
    assert!(stdout.contains("--link-id"));
    assert!(stdout.contains("--all-links"));
    assert!(stdout.contains("--batch-size"));
    assert!(stdout.contains("--offset"));
    assert!(stdout.contains("--execute"));
    assert!(stdout.contains("--yes"));
    assert!(stdout.contains("--json"));

    let sample_link = Uuid::now_v7().hyphenated().to_string();
    for bad_args in [
        vec!["--all-links"],
        vec!["--env", "staging"],
        vec!["--env", "local", "--yes"],
        vec!["--env", "local", "--link-id", &sample_link, "--all-links"],
        vec!["--env", "local", "--link-id", "not-a-uuid"],
        vec!["--env", "local", "--batch-size", "0"],
        vec!["--env", "local", "--batch-size", "1001"],
        vec!["--env", "local", "--offset", "-1"],
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .args(&bad_args)
            .stdin(Stdio::null())
            .output()
            .expect("run invalid args");
        assert_eq!(output.status.code(), Some(2), "args={bad_args:?}");
        assert!(output.stdout.is_empty(), "args={bad_args:?}");
        assert!(!output.stderr.is_empty(), "args={bad_args:?}");
    }
}

#[test]
fn refuses_execute_without_explicit_scope_with_exit_3() {
    let pg_secret = "pg-unscoped-execute-secret";

    for args in [
        vec!["--env", "local", "--execute", "--json"],
        vec!["--env", "local", "--execute", "--yes", "--json"],
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(
                "DATABASE_URL",
                format!("postgres://localuser:{pg_secret}@127.0.0.1:5432/macrodb?sslmode=disable"),
            )
            .env("RUST_LOG", "trace")
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .expect("run unscoped --execute");

        assert_eq!(output.status.code(), Some(3), "args={args:?}");
        assert!(output.stdout.is_empty(), "args={args:?}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("--link-id"), "{stderr}");
        assert!(stderr.contains("--all-links"), "{stderr}");
        assert!(!stderr.contains(pg_secret), "{stderr}");
    }
}

#[test]
fn refuses_ambient_environment_pg_and_sensitive_logging_with_exit_3() {
    for (cli_env, ambient_env) in [("dev", "prod"), ("local", "dev"), ("prod", "staging")] {
        let output = Command::new(BIN)
            .env_clear()
            .env("ENVIRONMENT", ambient_env)
            .args(["--env", cli_env, "--json"])
            .stdin(Stdio::null())
            .output()
            .expect("run mismatched ENVIRONMENT");

        assert_eq!(
            output.status.code(),
            Some(3),
            "cli={cli_env} ambient={ambient_env}"
        );
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("ENVIRONMENT"), "{stderr}");
    }

    let secret = "ambient-secret-value-555";
    for key in [
        "PGHOST",
        "PGPORT",
        "PGUSER",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGDATABASE",
        "PGOPTIONS",
        "PGSSLMODE",
        "LOG_SENSITIVE_BODIES",
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(key, secret)
            .env("RUST_LOG", "trace")
            .args(["--env", "local"])
            .stdin(Stdio::null())
            .output()
            .expect("run ambient override");

        assert_eq!(output.status.code(), Some(3), "{key}");
        assert!(output.stdout.is_empty(), "{key}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains(key), "{key}: {stderr}");
        assert!(!stderr.contains(secret), "{key}: {stderr}");
    }
}

#[test]
fn refuses_loopback_remote_and_cross_env_database_urls_without_echoing_secrets() {
    let pg_secret = "pg-secret-password-xyz-99";

    for (env_name, db_url) in [
        (
            "local",
            format!("postgres://admin:{pg_secret}@macro-db-prod.abc.example.com:5432/macrodb"),
        ),
        (
            "dev",
            format!("postgres://admin:{pg_secret}@127.0.0.1:5432/macrodb?sslmode=require"),
        ),
        (
            "dev",
            format!("postgres://admin:{pg_secret}@foo.localhost:5432/macrodb?sslmode=require"),
        ),
        (
            "prod",
            format!("postgres://admin:{pg_secret}@127.1:5432/macrodb?sslmode=require"),
        ),
        (
            "prod",
            format!("postgres://admin:{pg_secret}@2130706433:5432/macrodb?sslmode=require"),
        ),
        (
            "dev",
            format!("postgres://admin:{pg_secret}@macro-db-prod.abc.example.com:5432/macrodb"),
        ),
        (
            "prod",
            format!(
                "postgres://admin:{pg_secret}@db.prod.example.com:5432/macrodb?sslmode=disable"
            ),
        ),
        (
            "local",
            format!("postgres://admin:{pg_secret}@127.0.0.1:5432/macrodb?host=evil.internal"),
        ),
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env("DATABASE_URL", &db_url)
            .env("RUST_LOG", "trace")
            .args(["--env", env_name, "--json"])
            .stdin(Stdio::null())
            .output()
            .expect("run mismatched DATABASE_URL");

        assert_eq!(output.status.code(), Some(3), "env={env_name}");
        assert!(output.stdout.is_empty(), "env={env_name}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(
            stderr.contains("PostgreSQL URL"),
            "env={env_name}: {stderr}"
        );
        assert!(!stderr.contains(pg_secret), "env={env_name}: {stderr}");
        assert!(
            !stderr.contains("evil.internal"),
            "env={env_name}: {stderr}"
        );
    }
}

#[test]
fn refuses_non_tty_execute_without_yes_with_exit_3() {
    let pg_secret = "pg-non-tty-secret";
    let link_id = Uuid::now_v7().hyphenated().to_string();

    for args in [
        vec!["--env", "local", "--all-links", "--execute", "--json"],
        vec![
            "--env",
            "local",
            "--link-id",
            &link_id,
            "--execute",
            "--json",
        ],
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(
                "DATABASE_URL",
                format!("postgres://localuser:{pg_secret}@127.0.0.1:5432/macrodb?sslmode=disable"),
            )
            .env("RUST_LOG", "trace")
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .expect("run non-tty --execute without --yes");

        assert_eq!(output.status.code(), Some(3), "args={args:?}");
        assert!(output.stdout.is_empty(), "args={args:?}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("--yes"), "{stderr}");
        assert!(!stderr.contains(pg_secret), "{stderr}");
    }
}

#[test]
fn unreachable_local_loopback_connect_failure_exits_1_without_echoing_secrets_under_trace() {
    let pg_secret = "local-unused-port-pg-secret-777";
    let link_id = Uuid::now_v7().hyphenated().to_string();

    for args in [
        vec!["--env", "local", "--json"],
        vec![
            "--env",
            "local",
            "--link-id",
            &link_id,
            "--execute",
            "--yes",
            "--json",
        ],
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(
                "DATABASE_URL",
                format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
            )
            .env("RUST_LOG", "trace")
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .expect("run against unreachable loopback port");

        assert_eq!(output.status.code(), Some(1), "args={args:?}");
        assert!(output.stdout.is_empty(), "args={args:?}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(
            stderr.contains("could not connect to PostgreSQL at 127.0.0.1:1/macrodb"),
            "args={args:?}: {stderr}"
        );
        assert!(!stderr.contains(pg_secret), "args={args:?}: {stderr}");
    }
}
