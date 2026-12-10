//! Process-level tests for `find_unused_sfs_ids` exit codes, stream separation,
//! target safety refusals, overwrite/symlink protection, offline cached execution,
//! malformed input rejection, and secret redaction.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use uuid::Uuid;

const BIN: &str = env!("CARGO_BIN_EXE_find_unused_sfs_ids");

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "find_unused_sfs_ids_cli_test_{label}_{}",
            Uuid::now_v7()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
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
    assert!(stdout.contains("--used-uuids-file"));
    assert!(stdout.contains("--all-mappings-file"));
    assert!(stdout.contains("--unused-uuids-file"));
    assert!(stdout.contains("--extraction-concurrency"));
    assert!(stdout.contains("--overwrite"));
    assert!(stdout.contains("--yes"));
    assert!(stdout.contains("--json"));

    for bad_args in [
        vec!["--json"],
        vec!["--env", "staging"],
        vec!["--env", "local", "--yes"],
        vec!["--env", "local", "--extraction-concurrency", "0"],
        vec!["--env", "local", "--extraction-concurrency", "1001"],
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
    let dir = TempDir::new("db_url_refusal");
    let used_path = dir.join("used_sfs_uuids.txt");
    let mappings_path = dir.join("all_sfs_mappings.txt");
    let unused_path = dir.join("unused_sfs_uuids.txt");
    fs::write(&used_path, "11111111-1111-4111-8111-111111111111\n").expect("write used");
    // Even when a cached mappings file exists, a provided DATABASE_URL must still be validated.
    fs::write(&mappings_path, "11111111-1111-4111-8111-111111111111\n").expect("write mappings");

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
            .args([
                "--env",
                env_name,
                "--used-uuids-file",
                used_path.to_str().expect("utf-8"),
                "--all-mappings-file",
                mappings_path.to_str().expect("utf-8"),
                "--unused-uuids-file",
                unused_path.to_str().expect("utf-8"),
                "--json",
            ])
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
fn refuses_existing_output_without_overwrite_non_tty_overwrite_colliding_paths_and_symlinks() {
    let dir = TempDir::new("overwrite_and_symlink");
    let used_path = dir.join("used_sfs_uuids.txt");
    let mappings_path = dir.join("all_sfs_mappings.txt");
    let unused_path = dir.join("unused_sfs_uuids.txt");
    fs::write(&used_path, "11111111-1111-4111-8111-111111111111\n").expect("write used");
    fs::write(&mappings_path, "11111111-1111-4111-8111-111111111111\n").expect("write mappings");
    fs::write(&unused_path, "existing-content\n").expect("create existing output");

    // 1. Existing output file without --overwrite refuses with exit 3.
    let no_overwrite = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--used-uuids-file",
            used_path.to_str().expect("utf-8"),
            "--all-mappings-file",
            mappings_path.to_str().expect("utf-8"),
            "--unused-uuids-file",
            unused_path.to_str().expect("utf-8"),
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run existing output without --overwrite");
    assert_eq!(no_overwrite.status.code(), Some(3));
    assert!(no_overwrite.stdout.is_empty());
    let stderr = String::from_utf8(no_overwrite.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("--overwrite"), "{stderr}");
    assert_eq!(
        fs::read_to_string(&unused_path).expect("read existing"),
        "existing-content\n"
    );

    // 2. Existing output file with --overwrite on non-TTY without --yes refuses with exit 3.
    let non_tty_overwrite = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--used-uuids-file",
            used_path.to_str().expect("utf-8"),
            "--all-mappings-file",
            mappings_path.to_str().expect("utf-8"),
            "--unused-uuids-file",
            unused_path.to_str().expect("utf-8"),
            "--overwrite",
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run non-tty --overwrite without --yes");
    assert_eq!(non_tty_overwrite.status.code(), Some(3));
    assert!(non_tty_overwrite.stdout.is_empty());
    let stderr = String::from_utf8(non_tty_overwrite.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("--yes"), "{stderr}");

    // 3. Colliding pairs among the 3 artifact paths refuse with exit 3.
    for (u, m, o) in [
        (&used_path, &used_path, &unused_path),
        (&used_path, &mappings_path, &used_path),
        (&used_path, &mappings_path, &mappings_path),
    ] {
        let collide = Command::new(BIN)
            .env_clear()
            .args([
                "--env",
                "local",
                "--used-uuids-file",
                u.to_str().expect("utf-8"),
                "--all-mappings-file",
                m.to_str().expect("utf-8"),
                "--unused-uuids-file",
                o.to_str().expect("utf-8"),
            ])
            .stdin(Stdio::null())
            .output()
            .expect("run colliding paths");
        assert_eq!(collide.status.code(), Some(3));
        assert!(collide.stdout.is_empty());
    }

    // 4. Live and dangling symlinks on ALL 3 artifact paths are refused even with --overwrite --yes.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let target_file = dir.join("real_target.txt");
        fs::write(&target_file, "do-not-clobber\n").expect("write target");

        let live_link = dir.join("live_artifact.txt");
        symlink(&target_file, &live_link).expect("create live symlink");

        let dangling_link = dir.join("dangling_artifact.txt");
        symlink(
            Path::new("/nonexistent/dangling_target.txt"),
            &dangling_link,
        )
        .expect("create dangling symlink");

        for link in [&live_link, &dangling_link] {
            for (u, m, o) in [
                (link, &mappings_path, &unused_path),
                (&used_path, link, &unused_path),
                (&used_path, &mappings_path, link),
            ] {
                let output = Command::new(BIN)
                    .env_clear()
                    .args([
                        "--env",
                        "local",
                        "--used-uuids-file",
                        u.to_str().expect("utf-8"),
                        "--all-mappings-file",
                        m.to_str().expect("utf-8"),
                        "--unused-uuids-file",
                        o.to_str().expect("utf-8"),
                        "--overwrite",
                        "--yes",
                        "--json",
                    ])
                    .stdin(Stdio::null())
                    .output()
                    .expect("run symlink refusal");
                assert_eq!(output.status.code(), Some(3), "link={}", link.display());
                assert!(output.stdout.is_empty());
                let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
                assert!(stderr.contains("symlink"), "{stderr}");
            }
        }

        assert_eq!(
            fs::read_to_string(&target_file).expect("read target"),
            "do-not-clobber\n"
        );
    }
}

#[test]
fn offline_cached_run_produces_sorted_unused_uuids_and_json_stdout_without_database() {
    let dir = TempDir::new("offline_cached");
    let used_path = dir.join("used_sfs_uuids.txt");
    let mappings_path = dir.join("all_sfs_mappings.txt");
    let unused_path = dir.join("unused_sfs_uuids.txt");

    let u1 = "11111111-1111-4111-8111-111111111111";
    let u2 = "22222222-2222-4222-8222-222222222222";
    let u3 = "33333333-3333-4333-8333-333333333333";
    let u4 = "44444444-4444-4444-8444-444444444444";

    // Intentionally unsorted + uppercase + duplicate lines in inputs.
    fs::write(&used_path, format!("{}\n\n{u2}\n", u2.to_uppercase())).expect("write used");
    fs::write(
        &mappings_path,
        format!("{u4}\n{u1}\n{u3}\n{u2}\n{}\n", u1.to_uppercase()),
    )
    .expect("write mappings");

    // Note: DATABASE_URL is NOT set — cached run must succeed offline with exit 0.
    let output = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "prod",
            "--used-uuids-file",
            used_path.to_str().expect("utf-8"),
            "--all-mappings-file",
            mappings_path.to_str().expect("utf-8"),
            "--unused-uuids-file",
            unused_path.to_str().expect("utf-8"),
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run offline cached comparison");

    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    assert!(stdout.ends_with('\n'));
    assert_eq!(stdout.lines().count(), 1);

    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["environment"], "prod");
    assert!(parsed["database"].is_null());
    assert_eq!(parsed["cache_reused"], true);
    assert_eq!(parsed["total_used_uuids"], 1);
    assert_eq!(parsed["total_mapping_uuids"], 4);
    assert_eq!(parsed["unused_uuids"], 3);
    assert_eq!(parsed["unused_percentage"], 75.0);

    // Output file must contain deterministic sorted canonical lowercase UUIDs.
    let written = fs::read_to_string(&unused_path).expect("read unused output");
    assert_eq!(written, format!("{u1}\n{u3}\n{u4}\n"));

    // Re-running with --overwrite --yes replaces the file cleanly.
    fs::write(&used_path, format!("{u1}\n{u2}\n{u3}\n")).expect("update used");
    let rerun = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "prod",
            "--used-uuids-file",
            used_path.to_str().expect("utf-8"),
            "--all-mappings-file",
            mappings_path.to_str().expect("utf-8"),
            "--unused-uuids-file",
            unused_path.to_str().expect("utf-8"),
            "--overwrite",
            "--yes",
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run overwrite cached comparison");
    assert_eq!(rerun.status.code(), Some(0));
    assert_eq!(
        fs::read_to_string(&unused_path).expect("read overwritten output"),
        format!("{u4}\n")
    );
}

#[test]
fn rejects_malformed_uuid_lines_with_exit_1() {
    let dir = TempDir::new("malformed_uuid");
    let used_path = dir.join("used_sfs_uuids.txt");
    let mappings_path = dir.join("all_sfs_mappings.txt");
    let unused_path = dir.join("unused_sfs_uuids.txt");

    fs::write(
        &used_path,
        "11111111-1111-4111-8111-111111111111\nnot-a-valid-uuid-secret\n",
    )
    .expect("write malformed used");
    fs::write(&mappings_path, "11111111-1111-4111-8111-111111111111\n").expect("write mappings");

    let output = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--used-uuids-file",
            used_path.to_str().expect("utf-8"),
            "--all-mappings-file",
            mappings_path.to_str().expect("utf-8"),
            "--unused-uuids-file",
            unused_path.to_str().expect("utf-8"),
            "--json",
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run malformed used uuids");

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).expect("utf-8 stderr");
    assert!(stderr.contains("invalid UUID on line 2"), "{stderr}");
    assert!(!stderr.contains("not-a-valid-uuid-secret"), "{stderr}");
    assert!(!unused_path.exists());
}

#[test]
fn unreachable_local_loopback_connect_failure_exits_1_without_echoing_secrets_under_trace() {
    let dir = TempDir::new("unreachable_local");
    let used_path = dir.join("used_sfs_uuids.txt");
    let mappings_path = dir.join("all_sfs_mappings.txt");
    let unused_path = dir.join("unused_sfs_uuids.txt");
    let existing_unused_path = dir.join("existing_unused_sfs_uuids.txt");

    fs::write(&used_path, "11111111-1111-4111-8111-111111111111\n").expect("write used");
    fs::write(&existing_unused_path, "keep-until-connected\n").expect("create existing");

    let pg_secret = "local-unused-port-pg-secret-777";

    for args in [
        vec![
            "--env",
            "local",
            "--used-uuids-file",
            used_path.to_str().expect("utf-8"),
            "--all-mappings-file",
            mappings_path.to_str().expect("utf-8"),
            "--unused-uuids-file",
            unused_path.to_str().expect("utf-8"),
            "--json",
        ],
        vec![
            "--env",
            "local",
            "--used-uuids-file",
            used_path.to_str().expect("utf-8"),
            "--all-mappings-file",
            mappings_path.to_str().expect("utf-8"),
            "--unused-uuids-file",
            existing_unused_path.to_str().expect("utf-8"),
            "--overwrite",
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

    assert_eq!(
        fs::read_to_string(&existing_unused_path).expect("existing preserved on connect failure"),
        "keep-until-connected\n"
    );
}
