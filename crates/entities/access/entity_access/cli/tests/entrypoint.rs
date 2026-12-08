//! Process-level checks for argument validation and fail-closed guards before network I/O.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_explain_access");

#[test]
fn clap_owns_help_and_argument_error_streams() {
    let help = Command::new(BIN).arg("--help").output().expect("run help");
    assert_eq!(help.status.code(), Some(0));
    let help_stdout = String::from_utf8_lossy(&help.stdout);
    assert!(help_stdout.contains("--env"));
    assert!(help_stdout.contains("--user"));
    assert!(help_stdout.contains("--entity-id"));
    assert!(help_stdout.contains("--entity-type"));
    assert!(help_stdout.contains("--format"));
    assert!(help_stdout.contains("--json"));
    assert!(help.stderr.is_empty());

    let missing_env = Command::new(BIN)
        .args([
            "--user",
            "macro|alice@example.com",
            "--entity-id",
            "doc-1",
            "--entity-type",
            "document",
        ])
        .output()
        .expect("run without --env");
    assert_eq!(missing_env.status.code(), Some(2));
    assert!(missing_env.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing_env.stderr).contains("--env"));

    let bad_user = Command::new(BIN)
        .args([
            "--env",
            "local",
            "--user",
            "not-a-macro-user",
            "--entity-id",
            "doc-1",
            "--entity-type",
            "document",
        ])
        .output()
        .expect("run with invalid user");
    assert_eq!(bad_user.status.code(), Some(2));
    assert!(bad_user.stdout.is_empty());
    assert!(String::from_utf8_lossy(&bad_user.stderr).contains("--user"));
}

#[test]
fn ambient_overrides_fail_closed_for_remote_environments_before_aws_calls() {
    for env_name in ["dev", "prod"] {
        for key in [
            "DATABASE_URL",
            "PGHOST",
            "PGHOSTADDR",
            "PGPASSWORD",
            "PGPASSFILE",
            "PGOPTIONS",
            "PGSSLCERT",
            "PGSSLKEY",
            "LOCAL_AWS_URL",
            "AWS_ENDPOINT_URL",
            "AWS_ENDPOINT_URL_SECRETS_MANAGER",
            "LOG_SENSITIVE_BODIES",
        ] {
            let output = Command::new(BIN)
                .env_clear()
                .env("AWS_EC2_METADATA_DISABLED", "true")
                .env("AWS_CONFIG_FILE", "/dev/null")
                .env("AWS_SHARED_CREDENTIALS_FILE", "/dev/null")
                .env(key, "override-placeholder")
                .env("RUST_LOG", "trace")
                .args([
                    "--env",
                    env_name,
                    "--user",
                    "macro|alice@example.com",
                    "--entity-id",
                    "doc-1",
                    "--entity-type",
                    "document",
                    "--json",
                ])
                .output()
                .expect("run command with ambient override");
            assert_eq!(output.status.code(), Some(3), "{env_name} {key}");
            assert!(output.stdout.is_empty(), "{env_name} {key}");
            let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
            assert!(stderr.contains(key), "{stderr}");
            assert!(!stderr.contains("override-placeholder"), "{stderr}");
        }
    }
}

#[test]
fn local_environment_refuses_non_local_database_url_and_pg_overrides() {
    let mismatched = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            concat!(
                "postgres://operator:secret-placeholder",
                "@macro-db-prod.example.us-east-1.rds.amazonaws.com:5432/macrodb",
            ),
        )
        .args([
            "--env",
            "local",
            "--user",
            "macro|alice@example.com",
            "--entity-id",
            "doc-1",
            "--entity-type",
            "document",
        ])
        .output()
        .expect("run local with prod DATABASE_URL");
    assert_eq!(mismatched.status.code(), Some(3));
    assert!(mismatched.stdout.is_empty());
    let stderr = String::from_utf8(mismatched.stderr).expect("UTF-8 stderr");
    assert!(stderr.contains("loopback host"), "{stderr}");
    assert!(!stderr.contains("secret-placeholder"), "{stderr}");

    let pg_override = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            "postgres://user:pass@localhost:5432/macrodb",
        )
        .env(
            "PGHOST",
            "macro-db-prod.example.us-east-1.rds.amazonaws.com",
        )
        .args([
            "--env",
            "local",
            "--user",
            "macro|alice@example.com",
            "--entity-id",
            "doc-1",
            "--entity-type",
            "document",
        ])
        .output()
        .expect("run local with PGHOST");
    assert_eq!(pg_override.status.code(), Some(3));
    assert!(pg_override.stdout.is_empty());
    let stderr = String::from_utf8(pg_override.stderr).expect("UTF-8 stderr");
    assert!(stderr.contains("PGHOST"), "{stderr}");
}
