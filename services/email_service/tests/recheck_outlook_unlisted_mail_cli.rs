//! Process-level tests for `recheck_outlook_unlisted_mail` exit codes, stream
//! separation, target refusals and secret redaction. None reaches a database.

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_recheck_outlook_unlisted_mail");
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
    for flag in [
        "--env",
        "--link-id",
        "--all-links",
        "--concurrency",
        "--batch-size",
        "--execute",
        "--yes",
        "--json",
        "--tunnel-port",
    ] {
        assert!(stdout.contains(flag), "{flag}: {stdout}");
    }

    for (args, names) in [
        (vec!["--link-id", SAMPLE_UUID], "--env"),
        (vec!["--env", "staging", "--all-links"], "--env"),
        (vec!["--env", "local"], "--link-id"),
        (vec!["--env", "local", "--all-links", "--yes"], "--execute"),
        (
            vec!["--env", "local", "--link-id", SAMPLE_UUID, "--all-links"],
            "--all-links",
        ),
        (
            vec!["--env", "local", "--all-links", "--concurrency", "11"],
            "--concurrency",
        ),
        (
            vec!["--env", "local", "--all-links", "--batch-size", "0"],
            "--batch-size",
        ),
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .args(&args)
            .output()
            .expect("run with a usage error");
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(names),
            "{args:?}"
        );
    }
}

#[test]
fn refuses_an_unattended_run_without_yes_with_exit_3() {
    let output = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            "postgres://localuser:secret@127.0.0.1:5432/macrodb",
        )
        .args(["--env", "local", "--all-links", "--execute"])
        .stdin(Stdio::null())
        .output()
        .expect("run --execute without a terminal");

    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("--yes"), "{stderr}");
    assert!(!stderr.contains("secret"), "{stderr}");
}

#[test]
fn refuses_ambient_overrides_and_remote_database_urls_without_echoing_values() {
    let secret = "ambient-pg-secret-value-999";
    for (env, key, value) in [
        ("local", "PGHOST", secret.to_owned()),
        ("local", "PGPASSWORD", secret.to_owned()),
        ("dev", "AWS_ENDPOINT_URL", secret.to_owned()),
        ("dev", "LOCAL_AWS_URL", secret.to_owned()),
        ("local", "LOG_SENSITIVE_BODIES", secret.to_owned()),
        (
            "prod",
            "DATABASE_URL",
            format!("postgres://admin:{secret}@127.0.0.1:5432/macrodb"),
        ),
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(key, &value)
            .env("RUST_LOG", "trace")
            .args(["--env", env, "--all-links"])
            .stdin(Stdio::null())
            .output()
            .expect("run with an ambient override");

        assert_eq!(output.status.code(), Some(3), "{key}");
        assert!(output.stdout.is_empty(), "{key}");
        let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
        assert!(stderr.contains(key), "{key}: {stderr}");
        assert!(!stderr.contains(secret), "{key}: {stderr}");
    }

    let remote = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!(
                "postgres://admin:{secret}@macro-db-prod.abc.us-east-1.rds.amazonaws.com/macrodb"
            ),
        )
        .args(["--env", "local", "--all-links"])
        .stdin(Stdio::null())
        .output()
        .expect("run local against a remote host");
    assert_eq!(remote.status.code(), Some(1));
    assert!(remote.stdout.is_empty());
    let stderr = String::from_utf8(remote.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("loopback"), "{stderr}");
    assert!(!stderr.contains(secret), "{stderr}");

    let local_tunnel = Command::new(BIN)
        .env_clear()
        .args(["--env", "local", "--all-links", "--tunnel-port", "18041"])
        .stdin(Stdio::null())
        .output()
        .expect("run local through a tunnel");
    assert_eq!(local_tunnel.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&local_tunnel.stderr).contains("--tunnel-port"));
}
