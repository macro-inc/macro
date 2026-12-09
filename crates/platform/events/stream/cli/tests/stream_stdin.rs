//! Process-level tests locking down exit codes, stream separation, and fail-closed refusals.

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_stream_stdin");

#[test]
fn clap_owns_help_and_argument_error_streams() {
    let help = Command::new(BIN)
        .env_clear()
        .arg("--help")
        .output()
        .expect("run --help");
    assert_eq!(help.status.code(), Some(0));
    let help_stdout = String::from_utf8(help.stdout).expect("utf-8 help");
    assert!(help_stdout.contains("--redis-url"));
    assert!(help_stdout.contains("--database-url"));
    assert!(help_stdout.contains("--cleanup"));
    assert!(help_stdout.contains("--json"));
    assert!(!help_stdout.contains("--env"));
    assert!(help.stderr.is_empty());

    let bad_arg = Command::new(BIN)
        .env_clear()
        .args(["--env", "prod"])
        .output()
        .expect("run with unsupported --env");
    assert_eq!(bad_arg.status.code(), Some(2));
    assert!(bad_arg.stdout.is_empty());
    assert!(String::from_utf8_lossy(&bad_arg.stderr).contains("--env"));

    let stray_yes = Command::new(BIN)
        .env_clear()
        .arg("--yes")
        .output()
        .expect("run with stray --yes");
    assert_eq!(stray_yes.status.code(), Some(2));
    assert!(stray_yes.stdout.is_empty());
    assert!(String::from_utf8_lossy(&stray_yes.stderr).contains("--cleanup"));
}

#[test]
fn refuses_cleanup_without_yes_before_connecting() {
    let output = Command::new(BIN)
        .env_clear()
        .args(["--cleanup", "--json"])
        .stdin(Stdio::null())
        .output()
        .expect("run --cleanup without --yes");

    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("pass --yes with --cleanup"));
}

#[test]
fn refuses_ambient_pg_and_sensitive_logging_overrides_without_echoing_values() {
    let secret = "ambient-override-secret-value";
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
        "PGSSLCERT",
        "PGSSLKEY",
        "PGSSLROOTCERT",
        "PG_FUTURE_SETTING",
        "LOG_SENSITIVE_BODIES",
    ] {
        let output = Command::new(BIN)
            .env_clear()
            .env(key, secret)
            .env("RUST_LOG", "trace")
            .arg("--json")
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
fn refuses_non_loopback_redis_and_postgres_targets_without_echoing_secrets() {
    let redis_secret = "redis-secret-token-xyz";
    let pg_secret = "pg-secret-password-abc";

    let remote_redis_flag = Command::new(BIN)
        .env_clear()
        .env("RUST_LOG", "trace")
        .args([
            "--redis-url",
            &format!("redis://user:{redis_secret}@redis.dev.internal:6379/0"),
            "--database-url",
            "postgres://127.0.0.1:5432/macrodb",
            "--cleanup",
            "--yes",
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run with remote redis flag");

    assert_eq!(remote_redis_flag.status.code(), Some(3));
    assert!(remote_redis_flag.stdout.is_empty());
    let stderr = String::from_utf8(remote_redis_flag.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("Redis URL"));
    assert!(!stderr.contains(redis_secret), "{stderr}");
    assert!(!stderr.contains("redis.dev.internal"), "{stderr}");

    let remote_redis_env = Command::new(BIN)
        .env_clear()
        .env("DBURL", format!("redis://:{redis_secret}@10.0.0.9:6379/0"))
        .stdin(Stdio::null())
        .output()
        .expect("run with remote DBURL");

    assert_eq!(remote_redis_env.status.code(), Some(3));
    assert!(remote_redis_env.stdout.is_empty());
    let stderr = String::from_utf8(remote_redis_env.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("Redis URL"));
    assert!(!stderr.contains(redis_secret), "{stderr}");

    let remote_pg_env = Command::new(BIN)
        .env_clear()
        .env(
            "DATABASE_URL",
            format!("postgres://admin:{pg_secret}@macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"),
        )
        .env("RUST_LOG", "trace")
        .stdin(Stdio::null())
        .output()
        .expect("run with remote DATABASE_URL");

    assert_eq!(remote_pg_env.status.code(), Some(3));
    assert!(remote_pg_env.stdout.is_empty());
    let stderr = String::from_utf8(remote_pg_env.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("PostgreSQL URL"));
    assert!(!stderr.contains(pg_secret), "{stderr}");
    assert!(!stderr.contains("macro-db-prod"), "{stderr}");

    let unsafe_pg_query = Command::new(BIN)
        .env_clear()
        .args([
            "--database-url",
            &format!("postgres://admin:{pg_secret}@127.0.0.1:5432/macrodb?host=evil.internal"),
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run with unsafe postgres query param");

    assert_eq!(unsafe_pg_query.status.code(), Some(3));
    assert!(unsafe_pg_query.stdout.is_empty());
    let stderr = String::from_utf8(unsafe_pg_query.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("PostgreSQL URL"));
    assert!(!stderr.contains(pg_secret), "{stderr}");
    assert!(!stderr.contains("evil.internal"), "{stderr}");
}

#[test]
fn operational_connection_failure_exits_one_with_empty_stdout_and_no_secret_echo() {
    let pg_secret = "local-unused-port-secret-777";
    // Port 1 on loopback fails fast with connection refused and never reaches a remote host.
    let output = Command::new(BIN)
        .env_clear()
        .args([
            "--redis-url",
            "redis://127.0.0.1:1",
            "--database-url",
            &format!("postgres://localuser:{pg_secret}@127.0.0.1:1/macrodb?sslmode=disable"),
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run against unreachable local loopback port");

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("stream_stdin failed: could not connect to local PostgreSQL"));
    assert!(!stderr.contains(pg_secret), "{stderr}");
}
