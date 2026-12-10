//! Process-level tests for `find_used_sfs_ids` exit codes, stream separation,
//! target safety refusals, SFS domain validation, overwrite/symlink protection,
//! and secret redaction.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use uuid::Uuid;

const BIN: &str = env!("CARGO_BIN_EXE_find_used_sfs_ids");

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "find_used_sfs_ids_cli_test_{label}_{}",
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
    assert!(stdout.contains("--sfs-domain"));
    assert!(stdout.contains("--message-ids-file"));
    assert!(stdout.contains("--used-uuids-file"));
    assert!(stdout.contains("--fetch-batch-size"));
    assert!(stdout.contains("--progress-batch-size"));
    assert!(stdout.contains("--batch-size"));
    assert!(stdout.contains("--prefetch-batches"));
    assert!(stdout.contains("--overwrite"));
    assert!(stdout.contains("--yes"));
    assert!(stdout.contains("--json"));

    for bad_args in [
        vec!["--json"],
        vec!["--env", "staging"],
        vec!["--env", "local", "--yes"],
        vec!["--env", "local", "--fetch-batch-size", "0"],
        vec!["--env", "local", "--fetch-batch-size", "10001"],
        vec!["--env", "local", "--progress-batch-size", "0"],
        vec!["--env", "local", "--progress-batch-size", "100001"],
        vec!["--env", "local", "--batch-size", "0"],
        vec!["--env", "local", "--prefetch-batches", "0"],
        vec!["--env", "local", "--prefetch-batches", "65"],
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
}

#[test]
fn refuses_cross_env_and_malformed_sfs_domain_via_flag_or_env_with_exit_3() {
    for (env_name, domain) in [
        ("local", "static-file-service.macro.com"),
        ("local", "http://localhost:8100"),
        ("local", "localhost:8100/file"),
        ("dev", "localhost:8100"),
        ("dev", "127.0.0.1:8100"),
        ("dev", "foo.localhost"),
        ("dev", "127.1"),
        ("dev", "static-file-service.macro.com"),
        ("dev", "sfs-prod.example.com"),
        ("prod", "static-file-service-dev.macro.com"),
        ("prod", "sfs-dev.example.com"),
        ("prod", "localhost:8100"),
        ("prod", "https://static-file-service.macro.com"),
    ] {
        // Via --sfs-domain CLI flag.
        let flag_output = Command::new(BIN)
            .env_clear()
            .args(["--env", env_name, "--sfs-domain", domain, "--json"])
            .stdin(Stdio::null())
            .output()
            .expect("run --sfs-domain refusal");

        assert_eq!(
            flag_output.status.code(),
            Some(3),
            "flag env={env_name} domain={domain}"
        );
        assert!(flag_output.stdout.is_empty());
        let flag_stderr = String::from_utf8(flag_output.stderr).expect("utf-8 stderr");
        assert!(flag_stderr.contains("SFS domain"), "{flag_stderr}");

        // Via SFS_DOMAIN env var fallback.
        let env_output = Command::new(BIN)
            .env_clear()
            .env("SFS_DOMAIN", domain)
            .args(["--env", env_name, "--json"])
            .stdin(Stdio::null())
            .output()
            .expect("run SFS_DOMAIN refusal");

        assert_eq!(
            env_output.status.code(),
            Some(3),
            "env var env={env_name} domain={domain}"
        );
        assert!(env_output.stdout.is_empty());
        let env_stderr = String::from_utf8(env_output.stderr).expect("utf-8 stderr");
        assert!(env_stderr.contains("SFS domain"), "{env_stderr}");
    }
}

#[test]
fn refuses_existing_output_without_overwrite_non_tty_overwrite_colliding_paths_and_symlinks() {
    let dir = TempDir::new("overwrite_and_symlink");
    let msg_path = dir.join("message_ids.txt");
    let used_path = dir.join("used_sfs_uuids.txt");
    fs::write(&used_path, "existing-content\n").expect("create existing output");

    // 1. Existing output file without --overwrite refuses with exit 3.
    let no_overwrite = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--message-ids-file",
            msg_path.to_str().expect("utf-8 path"),
            "--used-uuids-file",
            used_path.to_str().expect("utf-8 path"),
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
        fs::read_to_string(&used_path).expect("read existing"),
        "existing-content\n"
    );

    // 2. Existing output file with --overwrite on non-TTY without --yes refuses with exit 3.
    let non_tty_overwrite = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--message-ids-file",
            msg_path.to_str().expect("utf-8 path"),
            "--used-uuids-file",
            used_path.to_str().expect("utf-8 path"),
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

    // 3. Colliding --message-ids-file and --used-uuids-file refuses with exit 3.
    let collide = Command::new(BIN)
        .env_clear()
        .args([
            "--env",
            "local",
            "--message-ids-file",
            msg_path.to_str().expect("utf-8 path"),
            "--used-uuids-file",
            msg_path.to_str().expect("utf-8 path"),
        ])
        .stdin(Stdio::null())
        .output()
        .expect("run colliding paths");
    assert_eq!(collide.status.code(), Some(3));
    assert!(collide.stdout.is_empty());

    // 4. Live and dangling symlinks on output files are refused even with --overwrite --yes.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let target_file = dir.join("real_target.txt");
        fs::write(&target_file, "do-not-clobber\n").expect("write target");

        let live_link = dir.join("live_used.txt");
        symlink(&target_file, &live_link).expect("create live symlink");

        let dangling_link = dir.join("dangling_used.txt");
        symlink(
            Path::new("/nonexistent/dangling_target.txt"),
            &dangling_link,
        )
        .expect("create dangling symlink");

        for link in [&live_link, &dangling_link] {
            let output = Command::new(BIN)
                .env_clear()
                .args([
                    "--env",
                    "local",
                    "--message-ids-file",
                    msg_path.to_str().expect("utf-8 path"),
                    "--used-uuids-file",
                    link.to_str().expect("utf-8 path"),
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

        assert_eq!(
            fs::read_to_string(&target_file).expect("read target"),
            "do-not-clobber\n"
        );
    }
}

#[test]
fn unreachable_local_loopback_connect_failure_exits_1_without_echoing_secrets_under_trace() {
    let dir = TempDir::new("unreachable_local");
    let msg_path = dir.join("message_ids.txt");
    let used_path = dir.join("used_sfs_uuids.txt");
    let existing_used_path = dir.join("existing_used_sfs_uuids.txt");
    fs::write(&existing_used_path, "keep-until-connected\n").expect("create existing");

    let pg_secret = "local-unused-port-pg-secret-777";

    for args in [
        vec![
            "--env",
            "local",
            "--message-ids-file",
            msg_path.to_str().expect("utf-8 path"),
            "--used-uuids-file",
            used_path.to_str().expect("utf-8 path"),
            "--json",
        ],
        vec![
            "--env",
            "local",
            "--message-ids-file",
            msg_path.to_str().expect("utf-8 path"),
            "--used-uuids-file",
            existing_used_path.to_str().expect("utf-8 path"),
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
        fs::read_to_string(&existing_used_path).expect("existing preserved on connect failure"),
        "keep-until-connected\n"
    );
}
