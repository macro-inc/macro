//! Process-level checks for seed_jsonl CLI grammar, target refusals, and streams.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_seed_jsonl");

#[test]
fn clap_owns_help_and_argument_error_streams() {
    let help = Command::new(BIN).arg("--help").output().expect("run help");
    assert_eq!(help.status.code(), Some(0));
    let help_stdout = String::from_utf8_lossy(&help.stdout);
    assert!(help_stdout.contains("--database-url"));
    assert!(help_stdout.contains("--json"));
    assert!(!help_stdout.contains("--env"));
    assert!(help.stderr.is_empty());

    let missing = Command::new(BIN)
        .output()
        .expect("run without recording path");
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("RECORDING"));

    let bad_owner = Command::new(BIN)
        .args(["recording.jsonl", "--owner", "not-a-macro-user"])
        .output()
        .expect("run with invalid owner");
    assert_eq!(bad_owner.status.code(), Some(2));
    assert!(bad_owner.stdout.is_empty());

    let rejected_env_flag = Command::new(BIN)
        .args(["recording.jsonl", "--env", "prod"])
        .output()
        .expect("run with unsupported --env");
    assert_eq!(rejected_env_flag.status.code(), Some(2));
    assert!(rejected_env_flag.stdout.is_empty());
}

#[test]
fn refuses_remote_database_urls_and_never_echoes_credentials() {
    let secret = "do-not-echo-this-password";

    let remote_flag = Command::new(BIN)
        .env_clear()
        .args([
            "nonexistent.jsonl",
            "--database-url",
            &format!(
                "postgres://user:{secret}@macro-db-prod.example.us-east-1.rds.amazonaws.com/macrodb"
            ),
            "--json",
        ])
        .output()
        .expect("run with remote --database-url");
    assert_eq!(remote_flag.status.code(), Some(3));
    assert!(remote_flag.stdout.is_empty());
    let stderr = String::from_utf8(remote_flag.stderr).expect("UTF-8 stderr");
    assert!(stderr.contains("non-loopback"), "{stderr}");
    assert!(!stderr.contains(secret), "{stderr}");

    let remote_env = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!(
                "postgres://user:{secret}@macro-db-dev.example.us-east-1.rds.amazonaws.com/macrodb"
            ),
        )
        .args(["nonexistent.jsonl", "--json"])
        .output()
        .expect("run with remote DATABASE_URL");
    assert_eq!(remote_env.status.code(), Some(3));
    assert!(remote_env.stdout.is_empty());
    let stderr = String::from_utf8(remote_env.stderr).expect("UTF-8 stderr");
    assert!(stderr.contains("non-loopback"), "{stderr}");
    assert!(!stderr.contains(secret), "{stderr}");
}

#[test]
fn refuses_ambient_pg_overrides_without_echoing_values() {
    for key in [
        "PGHOST",
        "PGHOSTADDR",
        "PGPORT",
        "PGUSER",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGOPTIONS",
        "PGSSLCERT",
        "PGSSLKEY",
        "PGSSLROOTCERT",
        "PGSSLMODE",
        "PG_FUTURE_SETTING",
        "LOG_SENSITIVE_BODIES",
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(key, "override-secret-value")
            .env("RUST_LOG", "trace")
            .args([
                "nonexistent.jsonl",
                "--database-url",
                "postgres://user:password@localhost:5432/macrodb",
                "--json",
            ])
            .output()
            .expect("run with ambient PG override");
        assert_eq!(output.status.code(), Some(3), "{key}");
        assert!(output.stdout.is_empty(), "{key}");
        let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
        assert!(stderr.contains(key), "{stderr}");
        assert!(!stderr.contains("override-secret-value"), "{stderr}");
    }
}

#[test]
fn missing_recording_file_fails_with_operational_exit_code_and_empty_stdout() {
    let output = Command::new(BIN)
        .env_clear()
        .args([
            "/nonexistent-seed-jsonl-recording.jsonl",
            "--database-url",
            "postgres://user:password@127.0.0.1:5432/macrodb",
            "--json",
        ])
        .output()
        .expect("run with missing recording");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
    assert!(stderr.contains("failed to read recording"), "{stderr}");
}
