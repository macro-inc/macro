//! Process-level tests for `cleanup_unused_sfs` exit codes, stream separation,
//! target safety refusals, dry-run validation, and secret redaction.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use uuid::Uuid;

const BIN: &str = env!("CARGO_BIN_EXE_cleanup_unused_sfs");

struct TempFile {
    path: PathBuf,
}

impl TempFile {
    fn new(name: &str, contents: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("cleanup_unused_sfs_cli_{}_{name}", Uuid::now_v7()));
        std::fs::write(&path, contents).expect("write temp uuid file");
        Self { path }
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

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
    assert!(stdout.contains("--uuids-file"));
    assert!(stdout.contains("--sfs-url"));
    assert!(stdout.contains("--destination-url-prefix"));
    assert!(stdout.contains("--batch-size"));
    assert!(stdout.contains("--concurrency"));
    assert!(stdout.contains("--execute"));
    assert!(stdout.contains("--yes"));
    assert!(stdout.contains("--json"));

    for bad_args in [
        vec!["--uuids-file", "unused.txt"],
        vec!["--env", "staging"],
        vec!["--env", "local", "--yes"],
        vec!["--env", "local", "--batch-size", "0"],
        vec!["--env", "local", "--batch-size", "101"],
        vec!["--env", "local", "--concurrency", "0"],
        vec!["--env", "local", "--uuids-file", ""],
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

    // Cross-env OVERRIDE_STATIC_FILE_SERVICE_URL refused even when --sfs-url matches --env.
    let cross_override = Command::new(BIN)
        .env_clear()
        .env(
            "OVERRIDE_STATIC_FILE_SERVICE_URL",
            "https://static-file-service.macro.com",
        )
        .args([
            "--env",
            "dev",
            "--sfs-url",
            "https://static-file-service-dev.macro.com",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run cross-env OVERRIDE_STATIC_FILE_SERVICE_URL");
    assert_eq!(cross_override.status.code(), Some(3));
    assert!(cross_override.stdout.is_empty());
    let stderr = String::from_utf8(cross_override.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("SFS URL"), "{stderr}");
}

#[test]
fn refuses_cross_env_database_sfs_and_destination_prefix_without_echoing_secrets() {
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

    for (env_name, sfs_url) in [
        ("local", "https://static-file-service-dev.macro.com"),
        ("dev", "https://static-file-service.macro.com"),
        ("dev", "http://static-file-service-dev.macro.com"),
        ("dev", "https://foo.localhost:8100"),
        ("prod", "https://static-file-service-dev.macro.com"),
        ("prod", "https://127.1"),
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env("SFS_URL", sfs_url)
            .args(["--env", env_name])
            .stdin(Stdio::null())
            .output()
            .expect("run invalid SFS_URL");

        assert_eq!(
            output.status.code(),
            Some(3),
            "env={env_name} sfs={sfs_url}"
        );
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("SFS URL"), "{stderr}");
    }

    for (env_name, prefix) in [
        ("dev", "https://static-file-service.macro.com/file/"),
        ("dev", "https://static-file-service-dev.macro.com/file"),
        ("dev", "https://static-file-service-dev.macro.com/other/"),
        ("local", "http://127.0.0.1:8100/file/"),
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env("DESTINATION_URL_PREFIX", prefix)
            .args(["--env", env_name])
            .stdin(Stdio::null())
            .output()
            .expect("run invalid DESTINATION_URL_PREFIX");

        assert_eq!(
            output.status.code(),
            Some(3),
            "env={env_name} prefix={prefix}"
        );
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains("destination URL prefix"), "{stderr}");
    }
}

#[test]
fn dry_run_validates_temp_uuid_file_in_human_and_json_with_zero_network_calls() {
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();
    let file = TempFile::new(
        "valid.txt",
        &format!("{}\n\n{}\n", u1.hyphenated(), u2.hyphenated()),
    );
    let pg_secret = "dry-run-pg-secret-should-not-connect";
    let auth_secret = "dry-run-auth-secret-should-not-echo";

    // Point both DB and SFS at unreachable loopback port 1: dry-run must still succeed with exit 0!
    let json_output = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
        )
        .env("INTERNAL_AUTH_KEY", auth_secret)
        .env("RUST_LOG", "trace")
        .args([
            "--env",
            "local",
            "--sfs-url",
            "http://127.0.0.1:1",
            "--uuids-file",
            file.path.to_str().expect("utf-8 path"),
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run dry-run --json");

    assert_eq!(json_output.status.code(), Some(0));
    let stdout = String::from_utf8(json_output.stdout).expect("utf-8 stdout");
    assert!(stdout.ends_with('\n'));
    assert_eq!(stdout.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["environment"], "local");
    assert_eq!(parsed["mode"], "dry-run");
    assert_eq!(parsed["database"], "127.0.0.1:1/macrodb");
    assert_eq!(parsed["sfs_url"], "http://127.0.0.1:1");
    assert_eq!(parsed["destination_url_prefix"], "http://127.0.0.1:1/file/");
    assert_eq!(parsed["total_uuids"], 2);
    assert_eq!(parsed["processed"], 0);
    assert_eq!(parsed["sfs_deleted"], 0);
    assert_eq!(parsed["db_deleted"], 0);
    assert!(!stdout.contains(pg_secret));
    assert!(!stdout.contains(auth_secret));

    let stderr = String::from_utf8(json_output.stderr).expect("utf-8 stderr");
    assert!(!stderr.contains(pg_secret), "{stderr}");
    assert!(!stderr.contains(auth_secret), "{stderr}");

    // Human-readable dry-run without DATABASE_URL or INTERNAL_AUTH_KEY also succeeds.
    let human_output = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--uuids-file",
            file.path.to_str().expect("utf-8 path"),
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run dry-run human");

    assert_eq!(human_output.status.code(), Some(0));
    let human_stdout = String::from_utf8(human_output.stdout).expect("utf-8 stdout");
    assert!(
        human_stdout.contains("Environment: local"),
        "{human_stdout}"
    );
    assert!(human_stdout.contains("Mode: dry-run"), "{human_stdout}");
    assert!(human_stdout.contains("Total UUIDs: 2"), "{human_stdout}");
}

#[test]
fn dry_run_rejects_malformed_uuid_and_path_traversal_without_echoing_line() {
    let valid = Uuid::now_v7();
    let bad_line = "../secret-traversal-payload";
    let file = TempFile::new(
        "malformed.txt",
        &format!("{}\n{bad_line}\n", valid.hyphenated()),
    );

    let output = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--uuids-file",
            file.path.to_str().expect("utf-8 path"),
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run dry-run malformed");

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("line 2"), "{stderr}");
    assert!(!stderr.contains(bad_line), "{stderr}");
}

#[test]
fn refuses_non_tty_execute_without_yes_with_exit_3() {
    let u1 = Uuid::now_v7();
    let file = TempFile::new("exec.txt", &format!("{}\n", u1.hyphenated()));
    let pg_secret = "pg-non-tty-secret";
    let auth_secret = "auth-non-tty-secret";

    let output = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://localuser:{pg_secret}@127.0.0.1:5432/macrodb?sslmode=disable"),
        )
        .env("INTERNAL_AUTH_KEY", auth_secret)
        .env("RUST_LOG", "trace")
        .args([
            "--env",
            "local",
            "--uuids-file",
            file.path.to_str().expect("utf-8 path"),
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
    assert!(!stderr.contains(pg_secret), "{stderr}");
    assert!(!stderr.contains(auth_secret), "{stderr}");
}

#[test]
fn operational_connection_failure_exits_1_without_echoing_secrets_under_trace() {
    let u1 = Uuid::now_v7();
    let file = TempFile::new("conn_fail.txt", &format!("{}\n", u1.hyphenated()));
    let pg_secret = "local-unused-port-pg-secret-777";
    let auth_secret = "local-unused-port-internal-auth-888";

    let output = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
        )
        .env("INTERNAL_AUTH_KEY", auth_secret)
        .env("RUST_LOG", "trace")
        .args([
            "--env",
            "local",
            "--sfs-url",
            "http://127.0.0.1:1",
            "--uuids-file",
            file.path.to_str().expect("utf-8 path"),
            "--execute",
            "--yes",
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
    assert!(!stderr.contains(auth_secret), "{stderr}");
}
