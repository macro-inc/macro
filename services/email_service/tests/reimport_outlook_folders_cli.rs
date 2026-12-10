//! Process-level tests for `reimport_outlook_folders` exit codes, stream separation,
//! target safety refusals, and secret redaction.

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_reimport_outlook_folders");
const SAMPLE_UUID: &str = "0196a1c2-3d4e-7000-8000-000000000001";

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
    assert!(stdout.contains("--env"), "{stdout}");
    assert!(stdout.contains("--link-id"), "{stdout}");
    assert!(stdout.contains("--all-links"), "{stdout}");
    assert!(stdout.contains("--concurrency"), "{stdout}");
    assert!(stdout.contains("--execute"), "{stdout}");
    assert!(stdout.contains("--yes"), "{stdout}");
    assert!(stdout.contains("--json"), "{stdout}");

    let missing_env = Command::new(BIN)
        .env_clear()
        .args(["--link-id", SAMPLE_UUID])
        .output()
        .expect("run without --env");
    assert_eq!(missing_env.status.code(), Some(2));
    assert!(missing_env.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing_env.stderr).contains("--env"));

    let invalid_env = Command::new(BIN)
        .env_clear()
        .args(["--env", "staging"])
        .output()
        .expect("run with invalid --env");
    assert_eq!(invalid_env.status.code(), Some(2));
    assert!(invalid_env.stdout.is_empty());
    assert!(String::from_utf8_lossy(&invalid_env.stderr).contains("--env"));

    let stray_yes = Command::new(BIN)
        .env_clear()
        .args(["--env", "local", "--yes"])
        .output()
        .expect("run --yes without --execute");
    assert_eq!(stray_yes.status.code(), Some(2));
    assert!(stray_yes.stdout.is_empty());
    assert!(String::from_utf8_lossy(&stray_yes.stderr).contains("--execute"));

    let conflicting_links = Command::new(BIN)
        .env_clear()
        .args(["--env", "local", "--link-id", SAMPLE_UUID, "--all-links"])
        .output()
        .expect("run --link-id with --all-links");
    assert_eq!(conflicting_links.status.code(), Some(2));
    assert!(conflicting_links.stdout.is_empty());
    assert!(String::from_utf8_lossy(&conflicting_links.stderr).contains("--all-links"));

    for bad_concurrency in ["0", "11"] {
        let output = Command::new(BIN)
            .env_clear()
            .args(["--env", "local", "--concurrency", bad_concurrency])
            .output()
            .expect("run with out-of-range --concurrency");
        assert_eq!(
            output.status.code(),
            Some(2),
            "concurrency={bad_concurrency}"
        );
        assert!(output.stdout.is_empty(), "concurrency={bad_concurrency}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("--concurrency"),
            "concurrency={bad_concurrency}"
        );
    }
}

#[test]
fn refuses_execute_without_link_selection_and_conflicting_env_selection_with_exit_3() {
    let bare_execute = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            "postgres://localuser:secret@127.0.0.1:5432/macrodb?sslmode=disable",
        )
        .args(["--env", "local", "--execute", "--yes", "--json"])
        .stdin(Stdio::null())
        .output()
        .expect("run --execute without link selection");

    assert_eq!(bare_execute.status.code(), Some(3));
    assert!(bare_execute.stdout.is_empty());
    let stderr = String::from_utf8(bare_execute.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("--link-id"), "{stderr}");
    assert!(stderr.contains("--all-links"), "{stderr}");
    assert!(!stderr.contains("secret"), "{stderr}");

    let conflicting_env = Command::new(BIN)
        .env_clear()
        .env("LINK_IDS", SAMPLE_UUID)
        .env("ALL_LINKS", "true")
        .env(
            "DATABASE_URL",
            "postgres://localuser:secret@127.0.0.1:5432/macrodb?sslmode=disable",
        )
        .args(["--env", "local", "--json"])
        .stdin(Stdio::null())
        .output()
        .expect("run with both LINK_IDS and ALL_LINKS=true");

    assert_eq!(conflicting_env.status.code(), Some(3));
    assert!(conflicting_env.stdout.is_empty());
    let stderr = String::from_utf8(conflicting_env.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("LINK_IDS"), "{stderr}");
    assert!(stderr.contains("ALL_LINKS=true"), "{stderr}");
    assert!(!stderr.contains("secret"), "{stderr}");
}

#[test]
fn refuses_ambient_environment_mismatch_with_exit_3() {
    for (cli_env, ambient_env) in [("dev", "prod"), ("local", "dev"), ("prod", "staging")] {
        let output = Command::new(BIN)
            .env_clear()
            .env("ENVIRONMENT", ambient_env)
            .args(["--env", cli_env, "--json"])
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
            .args(["--env", "local"])
            .stdin(Stdio::null())
            .output()
            .expect("run with ambient override");

        assert_eq!(output.status.code(), Some(3), "{key}");
        assert!(output.stdout.is_empty(), "{key}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains(key), "{key}: {stderr}");
        assert!(!stderr.contains(secret), "{key}: {stderr}");
    }
}

#[test]
fn refuses_loopback_remote_and_cross_env_database_urls_without_echoing_secrets() {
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
            "prod",
            format!("postgres://admin:{secret}@db.localhost:5432/macrodb?sslmode=require"),
        ),
        (
            "dev",
            format!("postgres://admin:{secret}@127.1:5432/macrodb?sslmode=require"),
        ),
        (
            "prod",
            format!("postgres://admin:{secret}@2130706433:5432/macrodb?sslmode=require"),
        ),
        (
            "dev",
            format!(
                "postgres://admin:{secret}@macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"
            ),
        ),
        (
            "prod",
            format!(
                "postgres://admin:{secret}@macro-db-dev.abc.us-east-1.rds.amazonaws.com:5432/macrodb"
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
            .args(["--env", env_name, "--json"])
            .stdin(Stdio::null())
            .output()
            .expect("run with mismatched DATABASE_URL");

        assert_eq!(output.status.code(), Some(3), "env={env_name} url={db_url}");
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
        .args(["--env", "local", "--all-links", "--execute", "--json"])
        .stdin(Stdio::null())
        .output()
        .expect("run non-tty --execute without --yes");

    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("--yes"), "{stderr}");
    assert!(!stderr.contains("secret"), "{stderr}");
}

#[test]
fn operational_connection_failure_exits_1_with_empty_stdout_and_no_secret_echo() {
    let pg_secret = "local-unused-port-pg-secret-777";

    let output = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
        )
        .env("RUST_LOG", "trace")
        .args(["--env", "local", "--json"])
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
    assert!(!stderr.contains("sqlx"), "{stderr}");
}
