//! Process-level tests for `backfill_gmail_attachments` exit codes, stream separation,
//! target safety refusals, and multi-secret / PII redaction.

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_backfill_gmail_attachments");
const SAMPLE_MACRO_ID: &str = "macro|alice-confidential@example.com";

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
    assert!(stdout.contains("--dss-url"), "{stdout}");
    assert!(stdout.contains("--fusionauth-base-url"), "{stdout}");
    assert!(stdout.contains("--upload-concurrency"), "{stdout}");
    assert!(stdout.contains("--execute"), "{stdout}");
    assert!(stdout.contains("--yes"), "{stdout}");
    assert!(stdout.contains("--json"), "{stdout}");

    for bad_args in [
        vec!["--macro-id", SAMPLE_MACRO_ID],
        vec!["--env", "staging"],
        vec!["--env", "local", "--yes"],
        vec!["--env", "local", "--macro-id", "not-a-macro-id"],
        vec!["--env", "local", "--macro-id", ""],
        vec!["--env", "local", "--upload-concurrency", "0"],
        vec!["--env", "local", "--upload-concurrency", "101"],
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
fn refuses_ambient_environment_pg_sensitive_and_cross_env_override_with_exit_3() {
    for (cli_env, ambient_env) in [("dev", "prod"), ("local", "dev"), ("prod", "staging")] {
        let output = Command::new(BIN)
            .env_clear()
            .env("ENVIRONMENT", ambient_env)
            .args(["--env", cli_env, "--macro-id", SAMPLE_MACRO_ID, "--json"])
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
        assert!(
            !stderr.contains("alice-confidential@example.com"),
            "{stderr}"
        );
    }

    let secret = "ambient-secret-value-555";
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
        "LOG_SENSITIVE_BODIES",
        "OVERRIDE_GMAIL_API_URL",
        "OVERRIDE_GOOGLE_OAUTH_TOKEN_URL",
        "OVERRIDE_GOOGLE_PEOPLE_API_URL",
        "OVERRIDE_GOOGLE_OAUTH_CERTS_URL",
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(key, secret)
            .env("RUST_LOG", "trace")
            .args(["--env", "local", "--macro-id", SAMPLE_MACRO_ID])
            .stdin(Stdio::null())
            .output()
            .expect("run ambient override");

        assert_eq!(output.status.code(), Some(3), "{key}");
        assert!(output.stdout.is_empty(), "{key}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains(key), "{key}: {stderr}");
        assert!(!stderr.contains(secret), "{key}: {stderr}");
        assert!(
            !stderr.contains("alice-confidential@example.com"),
            "{key}: {stderr}"
        );
    }

    // Cross-env OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL is refused even when --dss-url matches --env.
    let cross_override = Command::new(BIN)
        .env_clear()
        .env(
            "OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL",
            "https://gateway.macro.com/dss",
        )
        .args([
            "--env",
            "dev",
            "--macro-id",
            SAMPLE_MACRO_ID,
            "--dss-url",
            "https://dev-gateway.macro.com/dss",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run cross-env OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL");
    assert_eq!(cross_override.status.code(), Some(3));
    assert!(cross_override.stdout.is_empty());
    let stderr = String::from_utf8(cross_override.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("DSS URL"), "{stderr}");
    assert!(
        !stderr.contains("alice-confidential@example.com"),
        "{stderr}"
    );
}

#[test]
fn refuses_cross_env_database_dss_and_fusionauth_urls_without_echoing_secrets() {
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
            format!("postgres://admin:{pg_secret}@macro-db-dev.abc.example.com:5432/macrodb"),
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
            .args(["--env", env_name, "--macro-id", SAMPLE_MACRO_ID, "--json"])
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
        assert!(
            !stderr.contains("alice-confidential@example.com"),
            "env={env_name}: {stderr}"
        );
    }

    for (env_name, dss_url) in [
        ("local", "https://dev-gateway.macro.com/dss"),
        ("dev", "https://gateway.macro.com/dss"),
        ("dev", "http://dev-gateway.macro.com/dss"),
        ("dev", "https://foo.localhost:8086"),
        ("prod", "https://dev-gateway.macro.com/dss"),
        ("prod", "https://127.1"),
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env("DSS_URL", dss_url)
            .args(["--env", env_name, "--macro-id", SAMPLE_MACRO_ID])
            .stdin(Stdio::null())
            .output()
            .expect("run invalid DSS_URL");

        assert_eq!(
            output.status.code(),
            Some(3),
            "env={env_name} dss={dss_url}"
        );
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("DSS URL"), "{stderr}");
    }

    for (env_name, fa_url) in [
        ("local", "https://auth-dev.example.com"),
        ("dev", "http://auth-dev.example.com"),
        ("dev", "https://127.0.0.1:9011"),
        ("dev", "https://auth.localhost:9011"),
        ("dev", "https://auth-prod.example.com"),
        ("prod", "https://auth-dev.example.com"),
        ("prod", "https://user:secret-fa-pass@auth.example.com"),
        ("prod", "https://auth.example.com?token=secret-query"),
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env("FUSIONAUTH_BASE_URL", fa_url)
            .args(["--env", env_name, "--macro-id", SAMPLE_MACRO_ID])
            .stdin(Stdio::null())
            .output()
            .expect("run invalid FUSIONAUTH_BASE_URL");

        assert_eq!(output.status.code(), Some(3), "env={env_name} fa={fa_url}");
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("FusionAuth base URL"), "{stderr}");
        assert!(!stderr.contains("secret-fa-pass"), "{stderr}");
        assert!(!stderr.contains("secret-query"), "{stderr}");
    }
}

#[test]
fn refuses_non_tty_execute_without_yes_with_exit_3() {
    let pg_secret = "non-tty-pg-secret-111";
    let internal_key = "non-tty-internal-key-222";
    let fa_api_key = "non-tty-fa-api-key-333";
    let gmail_secret = "non-tty-gmail-secret-444";
    let gmail_client_id = "non-tty-gmail-client-555";
    let fa_idp_id = "non-tty-fa-idp-666";

    let output = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://localuser:{pg_secret}@127.0.0.1:5432/macrodb?sslmode=disable"),
        )
        .env("INTERNAL_AUTH_KEY", internal_key)
        .env("FUSIONAUTH_BASE_URL", "http://127.0.0.1:9011")
        .env("FUSIONAUTH_API_KEY", fa_api_key)
        .env("FUSIONAUTH_IDENTITY_PROVIDER_ID", fa_idp_id)
        .env("GMAIL_CLIENT_ID", gmail_client_id)
        .env("GMAIL_CLIENT_SECRET", gmail_secret)
        .env("RUST_LOG", "trace")
        .args([
            "--env",
            "local",
            "--macro-id",
            SAMPLE_MACRO_ID,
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
    for secret in [
        pg_secret,
        internal_key,
        fa_api_key,
        gmail_secret,
        gmail_client_id,
        fa_idp_id,
        "alice-confidential@example.com",
    ] {
        assert!(!stderr.contains(secret), "{stderr}");
    }
}

#[test]
fn operational_connection_failure_exits_1_with_empty_stdout_and_zero_secret_or_macro_id_echo() {
    let pg_secret = "unreachable-pg-secret-111";
    let internal_key = "unreachable-internal-auth-key-222";
    let fa_api_key = "unreachable-fusionauth-api-key-333";
    let gmail_secret = "unreachable-gmail-client-secret-444";
    let gmail_client_id = "unreachable-gmail-client-id-555";
    let fa_idp_id = "unreachable-fusionauth-idp-id-666";

    // Dry-run does NOT require FusionAuth/Gmail/DSS secrets; fails cleanly on unreachable loopback DB.
    let dry_run = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
        )
        .env("RUST_LOG", "trace")
        .args(["--env", "local", "--macro-id", SAMPLE_MACRO_ID, "--json"])
        .stdin(Stdio::null())
        .output()
        .expect("run dry-run against unreachable loopback DB");

    assert_eq!(dry_run.status.code(), Some(1));
    assert!(dry_run.stdout.is_empty());
    let dry_stderr = String::from_utf8(dry_run.stderr).expect("utf-8 stderr");
    assert!(
        dry_stderr.contains("could not connect to PostgreSQL at 127.0.0.1:1/macrodb"),
        "{dry_stderr}"
    );
    assert!(!dry_stderr.contains(pg_secret), "{dry_stderr}");
    assert!(
        !dry_stderr.contains("alice-confidential@example.com"),
        "{dry_stderr}"
    );
    assert!(!dry_stderr.contains("sqlx"), "{dry_stderr}");

    // Execute with all secrets set fails cleanly on unreachable loopback DB without echoing ANY secret or macro ID.
    let execute = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
        )
        .env("INTERNAL_AUTH_KEY", internal_key)
        .env("FUSIONAUTH_BASE_URL", "http://127.0.0.1:1")
        .env("FUSIONAUTH_API_KEY", fa_api_key)
        .env("FUSIONAUTH_IDENTITY_PROVIDER_ID", fa_idp_id)
        .env("GMAIL_CLIENT_ID", gmail_client_id)
        .env("GMAIL_CLIENT_SECRET", gmail_secret)
        .env("RUST_LOG", "trace")
        .args([
            "--env",
            "local",
            "--dss-url",
            "http://127.0.0.1:1",
            "--macro-id",
            SAMPLE_MACRO_ID,
            "--execute",
            "--yes",
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run execute against unreachable loopback DB");

    assert_eq!(execute.status.code(), Some(1));
    assert!(execute.stdout.is_empty());
    let exec_stderr = String::from_utf8(execute.stderr).expect("utf-8 stderr");
    assert!(
        exec_stderr.contains("could not connect to PostgreSQL at 127.0.0.1:1/macrodb"),
        "{exec_stderr}"
    );
    for secret in [
        pg_secret,
        internal_key,
        fa_api_key,
        gmail_secret,
        gmail_client_id,
        fa_idp_id,
        "alice-confidential@example.com",
        "sqlx",
        "reqwest",
        "hyper",
    ] {
        assert!(
            !exec_stderr.contains(secret),
            "leaked {secret}: {exec_stderr}"
        );
    }
}

#[test]
fn rejects_missing_or_empty_macro_ids_with_exit_1() {
    for env_macro_ids in [None, Some(""), Some("   ")] {
        let mut cmd = Command::new(BIN);
        cmd.env_clear()
            .env(
                "DATABASE_URL",
                "postgres://localuser:secret@127.0.0.1:1/macrodb?sslmode=disable",
            )
            .args(["--env", "local", "--json"])
            .stdin(Stdio::null());
        if let Some(val) = env_macro_ids {
            cmd.env("MACRO_IDS", val);
        }

        let output = cmd.output().expect("run missing macro ids");
        assert_eq!(output.status.code(), Some(1), "MACRO_IDS={env_macro_ids:?}");
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("macro user IDs"), "{stderr}");
        assert!(!stderr.contains("secret"), "{stderr}");
    }
}
