//! Process-level checks for refusals that must happen before network I/O.

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_source_items");

#[test]
fn clap_owns_help_and_argument_error_streams() {
    let help = Command::new(BIN).arg("--help").output().expect("run help");
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("--env"));
    assert!(help.stderr.is_empty());

    let missing = Command::new(BIN)
        .arg("audit")
        .output()
        .expect("run without --env");
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("--env"));

    let local = Command::new(BIN)
        .args(["--env", "local", "audit"])
        .output()
        .expect("run with unsupported --env local");
    assert_eq!(local.status.code(), Some(2));
    assert!(local.stdout.is_empty());
    assert!(String::from_utf8_lossy(&local.stderr).contains("local"));
}

#[test]
fn refuses_unapproved_noninteractive_execution_before_loading_aws_config() {
    let output = Command::new(BIN)
        .env_clear()
        .env("AWS_EC2_METADATA_DISABLED", "true")
        .env("AWS_ENDPOINT_URL", "http://127.0.0.1:1")
        .args(["--env", "prod", "backfill", "--execute", "--json"])
        .stdin(Stdio::null())
        .output()
        .expect("run noninteractive execute");

    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 diagnostics");
    assert!(stderr.contains("use a terminal or pass --yes with --execute"));
}

#[test]
fn ambient_overrides_fail_closed_for_audit_preview_and_approved_writes() {
    for key in [
        "DATABASE_URL",
        "PGHOST",
        "PGHOSTADDR",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGOPTIONS",
        "PGSSLCERT",
        "PGSSLKEY",
        "PGSSLROOTCERT",
        "PGSSLMODE",
        "PG_FUTURE_SETTING",
        "LOCAL_AWS_URL",
        "AWS_ENDPOINT_URL",
        "AWS_ENDPOINT_URL_SECRETS_MANAGER",
        "LOG_SENSITIVE_BODIES",
    ] {
        for args in [
            vec!["audit"],
            vec!["backfill"],
            vec!["backfill", "--yes"],
            vec!["backfill", "--dry-run"],
            vec!["backfill", "--execute", "--yes"],
        ] {
            let output = Command::new(BIN)
                .env_clear()
                .env("AWS_EC2_METADATA_DISABLED", "true")
                .env(key, "override-placeholder")
                .env("RUST_LOG", "trace")
                .args(["--env", "dev", "--json"])
                .args(args)
                .output()
                .expect("run command with an ambient override");
            assert_eq!(output.status.code(), Some(3), "{key}");
            assert!(output.stdout.is_empty(), "{key}");
            let stderr = String::from_utf8(output.stderr).expect("UTF-8 diagnostics");
            assert!(stderr.contains(key), "{stderr}");
            assert!(!stderr.contains("override-placeholder"), "{stderr}");
        }
    }
}
