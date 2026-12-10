//! Process-level tests for `backfill_attachment_flags` exit codes, stream separation,
//! target safety refusals, block-range validation, and secret/PII redaction.

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_backfill_attachment_flags");
const SAMPLE_MACRO_ID: &str = "macro|alice@example.com";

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
    assert!(stdout.contains("--macro-id"), "{stdout}");
    assert!(stdout.contains("--all-blocks"), "{stdout}");
    assert!(stdout.contains("--concurrency"), "{stdout}");
    assert!(stdout.contains("--start-block"), "{stdout}");
    assert!(stdout.contains("--end-block"), "{stdout}");
    assert!(stdout.contains("--blocks-per-batch"), "{stdout}");
    assert!(stdout.contains("--pause-ms"), "{stdout}");
    assert!(stdout.contains("--execute"), "{stdout}");
    assert!(stdout.contains("--yes"), "{stdout}");
    assert!(stdout.contains("--json"), "{stdout}");

    let missing_env = Command::new(BIN)
        .env_clear()
        .args(["--macro-id", SAMPLE_MACRO_ID])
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

    let conflicting_scope = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--macro-id",
            SAMPLE_MACRO_ID,
            "--all-blocks",
        ])
        .output()
        .expect("run --macro-id with --all-blocks");
    assert_eq!(conflicting_scope.status.code(), Some(2));
    assert!(conflicting_scope.stdout.is_empty());
    assert!(String::from_utf8_lossy(&conflicting_scope.stderr).contains("--all-blocks"));

    let conflicting_end_block = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--macro-id",
            SAMPLE_MACRO_ID,
            "--end-block",
            "100",
        ])
        .output()
        .expect("run --macro-id with --end-block");
    assert_eq!(conflicting_end_block.status.code(), Some(2));
    assert!(conflicting_end_block.stdout.is_empty());
    assert!(String::from_utf8_lossy(&conflicting_end_block.stderr).contains("--end-block"));

    let invalid_macro_id = Command::new(BIN)
        .env_clear()
        .args(["--env", "local", "--macro-id", "not-a-macro-id"])
        .output()
        .expect("run with invalid --macro-id");
    assert_eq!(invalid_macro_id.status.code(), Some(2));
    assert!(invalid_macro_id.stdout.is_empty());
    assert!(String::from_utf8_lossy(&invalid_macro_id.stderr).contains("--macro-id"));

    for bad_concurrency in ["0", "51"] {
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

    for bad_batch in ["0", "2001"] {
        let output = Command::new(BIN)
            .env_clear()
            .args(["--env", "local", "--blocks-per-batch", bad_batch])
            .output()
            .expect("run with out-of-range --blocks-per-batch");
        assert_eq!(output.status.code(), Some(2), "batch={bad_batch}");
        assert!(output.stdout.is_empty(), "batch={bad_batch}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("--blocks-per-batch"),
            "batch={bad_batch}"
        );
    }
}

#[test]
fn refuses_execute_without_scope_with_exit_3() {
    let bare_execute = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            "postgres://localuser:secret@127.0.0.1:5432/macrodb?sslmode=disable",
        )
        .args(["--env", "local", "--execute", "--yes", "--json"])
        .stdin(Stdio::null())
        .output()
        .expect("run --execute without scope");

    assert_eq!(bare_execute.status.code(), Some(3));
    assert!(bare_execute.stdout.is_empty());
    let stderr = String::from_utf8(bare_execute.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("--macro-id"), "{stderr}");
    assert!(stderr.contains("--all-blocks"), "{stderr}");
    assert!(!stderr.contains("secret"), "{stderr}");
}

#[test]
fn refuses_invalid_block_range_and_env_end_block_conflict_with_exit_3() {
    for (start, end) in [("100", "100"), ("100", "50")] {
        let output = Command::new(BIN)
            .env_clear()
            .env(
                "DATABASE_URL",
                "postgres://localuser:secret@127.0.0.1:5432/macrodb?sslmode=disable",
            )
            .args([
                "--env",
                "local",
                "--start-block",
                start,
                "--end-block",
                end,
                "--json",
            ])
            .stdin(Stdio::null())
            .output()
            .expect("run with invalid block range");

        assert_eq!(output.status.code(), Some(3), "start={start} end={end}");
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("--end-block"), "{stderr}");
        assert!(!stderr.contains("secret"), "{stderr}");
    }

    let env_conflict = Command::new(BIN)
        .env_clear()
        .env("MACRO_IDS", SAMPLE_MACRO_ID)
        .env("END_BLOCK", "100")
        .env(
            "DATABASE_URL",
            "postgres://localuser:secret@127.0.0.1:5432/macrodb?sslmode=disable",
        )
        .args(["--env", "local", "--json"])
        .stdin(Stdio::null())
        .output()
        .expect("run with MACRO_IDS and END_BLOCK");

    assert_eq!(env_conflict.status.code(), Some(3));
    assert!(env_conflict.stdout.is_empty());
    let stderr = String::from_utf8(env_conflict.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("END_BLOCK"), "{stderr}");
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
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
            .args(["--env", "local", "--macro-id", SAMPLE_MACRO_ID])
            .stdin(Stdio::null())
            .output()
            .expect("run with ambient override");

        assert_eq!(output.status.code(), Some(3), "{key}");
        assert!(output.stdout.is_empty(), "{key}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains(key), "{key}: {stderr}");
        assert!(!stderr.contains(secret), "{key}: {stderr}");
        assert!(!stderr.contains("alice@example.com"), "{key}: {stderr}");
    }
}

#[test]
fn refuses_loopback_remote_and_cross_env_database_urls_without_echoing_secrets_or_emails() {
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
            .args(["--env", env_name, "--macro-id", SAMPLE_MACRO_ID, "--json"])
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
        assert!(
            !stderr.contains("alice@example.com"),
            "env={env_name}: {stderr}"
        );
    }
}

#[test]
fn refuses_non_tty_execute_without_yes_with_exit_3() {
    for extra_args in [
        vec!["--macro-id", SAMPLE_MACRO_ID],
        vec!["--all-blocks", "--start-block", "0", "--end-block", "10"],
    ] {
        let mut args = vec!["--env", "local"];
        args.extend(extra_args);
        args.extend(["--execute", "--json"]);

        let output = Command::new(BIN)
            .env_clear()
            .env(
                "DATABASE_URL",
                "postgres://localuser:secret@127.0.0.1:5432/macrodb?sslmode=disable",
            )
            .args(&args)
            .stdin(Stdio::null())
            .output()
            .expect("run non-tty --execute without --yes");

        assert_eq!(output.status.code(), Some(3), "args={args:?}");
        assert!(output.stdout.is_empty(), "args={args:?}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("--yes"), "args={args:?}: {stderr}");
        assert!(!stderr.contains("secret"), "args={args:?}: {stderr}");
        assert!(
            !stderr.contains("alice@example.com"),
            "args={args:?}: {stderr}"
        );
    }
}

#[test]
fn operational_connection_failure_exits_1_with_empty_stdout_and_no_secret_or_email_echo() {
    let pg_secret = "local-unused-port-pg-secret-777";

    let output = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
        )
        .env("RUST_LOG", "trace")
        .args(["--env", "local", "--macro-id", SAMPLE_MACRO_ID, "--json"])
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
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
    assert!(!stderr.contains("sqlx"), "{stderr}");
}
