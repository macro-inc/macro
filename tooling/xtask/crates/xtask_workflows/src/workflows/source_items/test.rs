//! The run script against stand-ins: `aws` answers the secret with
//! `STUB_URL`, and the CLI prints the URL and arguments it was given.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

const SCRIPT: &str = "src/workflows/scripts/source_items_run.sh";
const CREDENTIALS: &str = "macrouser:p%40ss";
const PROD_HOST: &str = "macro-db-prod.abc123.us-east-1.rds.amazonaws.com";

/// `postgres://<userinfo>@<host><rest>`.
fn url(userinfo: &str, host: &str, rest: &str) -> String {
    format!("postgres://{userinfo}@{host}{rest}")
}

fn prod() -> String {
    url(CREDENTIALS, PROD_HOST, ":5432/macrodb")
}

fn executable(path: &Path, script: &str) {
    std::fs::write(path, format!("#!/usr/bin/env bash\n{script}\n")).expect("write stub");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("executable");
}

fn sha256(path: &Path) -> String {
    let output = Command::new("sha256sum")
        .arg(path)
        .output()
        .expect("sha256sum");
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .expect("digest")
        .to_owned()
}

fn run(environment: &str, database: &str, url: &str) -> Output {
    let temp = tempfile::tempdir().expect("fixture directory");
    let bin = temp.path().join("bin");
    let cli = temp.path().join("cli");
    std::fs::create_dir_all(&bin).expect("bin");
    std::fs::create_dir_all(&cli).expect("cli");
    executable(
        &bin.join("aws"),
        r#"[ "$*" = "secretsmanager get-secret-value --secret-id $STUB_SECRET --query SecretString --output text" ] || exit 9
printf '%s\n' "$STUB_URL""#,
    );
    executable(
        &cli.join("source_items"),
        r#"printf 'url=%s\nargs=%s\n' "$DATABASE_URL" "$*""#,
    );
    let digest = sha256(&cli.join("source_items"));
    retry_busy(|| {
        Command::new("bash")
            // CI's dev shell sets BASH_ENV, which every non-interactive bash, the stub CLI
            // included, sources; it exports CI's own DATABASE_URL over the script's.
            .env_remove("BASH_ENV")
            .env_remove("DATABASE_URL")
            .args([
                "-c",
                "export PATH=\"$STUB_BIN:$PATH\"\nexec bash \"$STUB_SCRIPT\"",
            ])
            .env("STUB_BIN", &bin)
            .env(
                "STUB_SCRIPT",
                Path::new(env!("CARGO_MANIFEST_DIR")).join(SCRIPT),
            )
            .env("STUB_SECRET", format!("macro-db-{environment}"))
            .env("STUB_URL", url)
            .env("CLI_DIR", &cli)
            .env("CLI_SHA256", &digest)
            .env("ENVIRONMENT", environment)
            .env("COMMAND", "audit")
            .env("DATABASE", database)
            .output()
            .expect("run the script")
    })
}

/// Runs `command` again while executing a stub fails with ETXTBSY: a child another test forks
/// can hold a stub's write descriptor open, just after it was written, until that child execs.
fn retry_busy(command: impl Fn() -> Output) -> Output {
    let mut output = command();
    for _ in 0..5 {
        if !String::from_utf8_lossy(&output.stderr).contains("Text file busy") {
            break;
        }
        output = command();
    }
    output
}

#[test]
fn the_primary_gets_the_secrets_url_with_tls_required() {
    let output = run("prod", "primary", &prod());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert!(
        stdout.contains(&format!("url={}?sslmode=require\n", prod())),
        "{stdout}"
    );
    assert!(stdout.contains("args=--on primary audit\n"), "{stdout}");
}

#[test]
fn the_replica_gets_the_replica_endpoint_with_the_same_credentials() {
    let output = run(
        "prod",
        "replica",
        &format!("{}?sslmode=verify-full", prod()),
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    let replica = url(
        CREDENTIALS,
        "macro-db-prod-read-replica.abc123.us-east-1.rds.amazonaws.com",
        ":5432/macrodb?sslmode=verify-full",
    );
    assert!(stdout.contains(&format!("url={replica}\n")), "{stdout}");
    assert!(stdout.contains("args=--on replica audit\n"), "{stdout}");
}

/// The run failed with `error` before the CLI started.
fn refused(output: &Output, error: &str) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!output.status.success(), "{output:?}");
    assert!(stdout.contains(error), "{stdout}");
    assert!(!stdout.contains("url="), "the CLI must not run: {stdout}");
}

#[test]
fn a_host_that_is_not_the_environments_instance_stops_the_run() {
    for database in ["primary", "replica"] {
        for host in [
            // Another environment's instance.
            "macro-db-dev.abc123.us-east-1.rds.amazonaws.com",
            // A proxy or alias in front of the primary.
            "macro-db-prod-proxy.proxy-abc123.us-east-1.rds.amazonaws.com",
        ] {
            refused(
                &run("prod", database, &url(CREDENTIALS, host, "/macrodb")),
                "host is not macro-db-prod.<id>.<region>.rds.amazonaws.com",
            );
        }
    }
}

#[test]
fn another_database_stops_the_run() {
    refused(
        &run("prod", "primary", &url(CREDENTIALS, PROD_HOST, "/postgres")),
        "database is not macrodb",
    );
}

#[test]
fn a_parameter_that_could_redirect_or_log_the_connection_stops_the_run() {
    for param in [
        "host=elsewhere",
        "port=6432",
        "dbname=postgres",
        "sslpassword=x",
    ] {
        refused(
            &run(
                "prod",
                "primary",
                &url(CREDENTIALS, PROD_HOST, &format!("/macrodb?{param}")),
            ),
            "a parameter this run does not accept\n",
        );
    }
}

#[test]
fn an_sslmode_the_run_does_not_know_stops_it_rather_than_weakening_it() {
    for mode in ["VERIFY-FULL", "verify%2Dfull"] {
        refused(
            &run(
                "prod",
                "primary",
                &url(CREDENTIALS, PROD_HOST, &format!("/macrodb?sslmode={mode}")),
            ),
            "sslmode is not one this run knows",
        );
    }
}

#[test]
fn tls_is_required_even_when_the_secret_turns_it_off() {
    let output = run(
        "prod",
        "primary",
        &url(CREDENTIALS, PROD_HOST, "/macrodb?sslmode=disable"),
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    assert!(
        stdout.contains(&format!(
            "url={}\n",
            url(CREDENTIALS, PROD_HOST, "/macrodb?sslmode=require")
        )),
        "{stdout}"
    );
}

#[test]
fn the_mask_survives_workflow_command_decoding() {
    let output = run("prod", "primary", &prod());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    // The runner decodes %25 back to %, so the registered mask is the URL as the log shows it.
    assert!(
        stdout.contains("::add-mask::postgres://macrouser:p%2540ss@"),
        "{stdout}"
    );
    assert!(stdout.contains("::add-mask::p%2540ss\n"), "{stdout}");
}

#[test]
fn a_cli_that_does_not_match_its_checksum_never_runs() {
    let temp = tempfile::tempdir().expect("fixture directory");
    let cli = temp.path().join("source_items");
    executable(&cli, "echo ran");
    let output = Command::new("bash")
        .env_remove("BASH_ENV")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(SCRIPT))
        .env("CLI_DIR", temp.path())
        .env("CLI_SHA256", "0".repeat(64))
        .env("ENVIRONMENT", "prod")
        .env("COMMAND", "status")
        .env("DATABASE", "primary")
        .output()
        .expect("run the script");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!output.status.success(), "{output:?}");
    assert!(!stdout.contains("ran"), "{stdout}");
}
