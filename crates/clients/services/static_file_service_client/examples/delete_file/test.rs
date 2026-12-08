use std::cell::RefCell;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser as _, error::ErrorKind};
use macro_env::Environment;
use service_urls::StaticFileServiceUrl;
use static_file_service_client::INTERNAL_ACCESS_HEADER;
use tempfile::NamedTempFile;
use uuid::Uuid;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{
    Cli, DeleteFilePort, DeleteFileResult, Deployment, INTERNAL_API_SECRET_KEY_ENV,
    LOG_SENSITIVE_BODIES_ENV, Outcome, StaticFileServiceAdapter, Target, check_process_overrides,
    confirm, read_internal_api_key_file, run,
};

const TEST_FILE_ID: &str = "11111111-2222-4333-8444-555555555555";
const TEST_KEY_SENTINEL: &str = "sfs-test-sentinel-key-98765";

struct FakeDeletePort {
    key_result: RefCell<Option<anyhow::Result<String>>>,
    delete_result: RefCell<Option<anyhow::Result<reqwest::StatusCode>>>,
    key_reads: RefCell<Vec<PathBuf>>,
    delete_calls: RefCell<Vec<(String, String, Uuid)>>,
}

impl FakeDeletePort {
    fn succeeding(status: reqwest::StatusCode) -> Self {
        Self {
            key_result: RefCell::new(Some(Ok(TEST_KEY_SENTINEL.to_owned()))),
            delete_result: RefCell::new(Some(Ok(status))),
            key_reads: RefCell::new(Vec::new()),
            delete_calls: RefCell::new(Vec::new()),
        }
    }

    fn failing_delete(message: &str) -> Self {
        Self {
            key_result: RefCell::new(Some(Ok(TEST_KEY_SENTINEL.to_owned()))),
            delete_result: RefCell::new(Some(Err(anyhow::anyhow!("{message}")))),
            key_reads: RefCell::new(Vec::new()),
            delete_calls: RefCell::new(Vec::new()),
        }
    }

    fn failing_key_read(message: &str) -> Self {
        Self {
            key_result: RefCell::new(Some(Err(anyhow::anyhow!("{message}")))),
            delete_result: RefCell::new(Some(Ok(reqwest::StatusCode::OK))),
            key_reads: RefCell::new(Vec::new()),
            delete_calls: RefCell::new(Vec::new()),
        }
    }
}

impl DeleteFilePort for FakeDeletePort {
    fn read_internal_api_key(&self, path: &Path) -> anyhow::Result<String> {
        self.key_reads.borrow_mut().push(path.to_path_buf());
        self.key_result
            .borrow_mut()
            .take()
            .expect("key_result should only be consumed once")
    }

    async fn delete_file(
        &self,
        service_url: &StaticFileServiceUrl,
        internal_api_key: &str,
        file_id: Uuid,
    ) -> anyhow::Result<reqwest::StatusCode> {
        self.delete_calls.borrow_mut().push((
            service_url.to_string(),
            internal_api_key.to_owned(),
            file_id,
        ));
        self.delete_result
            .borrow_mut()
            .take()
            .expect("delete_result should only be consumed once")
    }
}

#[test]
fn clap_grammar_and_valid_invocations() {
    Cli::command().debug_assert();

    let cli = Cli::try_parse_from([
        "delete_file",
        "--env",
        "dev",
        "--internal-api-key-file",
        "/tmp/sfs.key",
        TEST_FILE_ID,
    ])
    .expect("valid interactive dev invocation");
    assert_eq!(cli.env, Deployment::Dev);
    assert_eq!(cli.internal_api_key_file, PathBuf::from("/tmp/sfs.key"));
    assert_eq!(cli.file_id, Uuid::parse_str(TEST_FILE_ID).unwrap());
    assert!(!cli.yes);
    assert!(!cli.json);

    let cli = Cli::try_parse_from([
        "delete_file",
        "--env",
        "prod",
        "--internal-api-key-file",
        "/tmp/prod.key",
        "--yes",
        "--json",
        TEST_FILE_ID,
    ])
    .expect("valid unattended prod json invocation");
    assert_eq!(cli.env, Deployment::Prod);
    assert!(cli.yes);
    assert!(cli.json);
}

#[test]
fn clap_rejects_missing_env_invalid_file_id_and_conflicts() {
    for (args, expected_kind, expected_exit) in [
        (
            &[
                "delete_file",
                "--internal-api-key-file",
                "/tmp/sfs.key",
                TEST_FILE_ID,
            ][..],
            ErrorKind::MissingRequiredArgument,
            2,
        ),
        (
            &["delete_file", "--env", "dev", TEST_FILE_ID][..],
            ErrorKind::MissingRequiredArgument,
            2,
        ),
        (
            &[
                "delete_file",
                "--env",
                "dev",
                "--internal-api-key-file",
                "/tmp/sfs.key",
            ][..],
            ErrorKind::MissingRequiredArgument,
            2,
        ),
        (
            &[
                "delete_file",
                "--env",
                "staging",
                "--internal-api-key-file",
                "/tmp/sfs.key",
                TEST_FILE_ID,
            ][..],
            ErrorKind::InvalidValue,
            2,
        ),
        (
            &[
                "delete_file",
                "--env",
                "dev",
                "--internal-api-key-file",
                "/tmp/sfs.key",
                "not-a-uuid",
            ][..],
            ErrorKind::ValueValidation,
            2,
        ),
        (
            &[
                "delete_file",
                "--env",
                "dev",
                "--internal-api-key-file",
                "/tmp/sfs.key",
                "../other-file",
            ][..],
            ErrorKind::ValueValidation,
            2,
        ),
        (
            &[
                "delete_file",
                "--env",
                "dev",
                "--env",
                "prod",
                "--internal-api-key-file",
                "/tmp/sfs.key",
                TEST_FILE_ID,
            ][..],
            ErrorKind::ArgumentConflict,
            2,
        ),
        (&["delete_file", "--help"][..], ErrorKind::DisplayHelp, 0),
    ] {
        let error = Cli::try_parse_from(args).expect_err("clap should reject or exit");
        assert_eq!(error.kind(), expected_kind, "args: {args:?}");
        assert_eq!(error.exit_code(), expected_exit, "args: {args:?}");
    }
}

#[test]
fn target_resolves_fixed_default_url_per_environment() {
    let local = Target::new(Deployment::Local);
    assert_eq!(
        local.service_url.as_str(),
        StaticFileServiceUrl::default_for_environment(Environment::Local).as_str()
    );

    let dev = Target::new(Deployment::Dev);
    assert_eq!(
        dev.service_url.as_str(),
        StaticFileServiceUrl::default_for_environment(Environment::Develop).as_str()
    );

    let prod = Target::new(Deployment::Prod);
    assert_eq!(
        prod.service_url.as_str(),
        StaticFileServiceUrl::default_for_environment(Environment::Production).as_str()
    );
}

#[test]
fn process_override_guard_refuses_endpoint_secret_and_logging_overrides() {
    assert!(check_process_overrides(["RUST_LOG".into(), "ENVIRONMENT".into()]).is_ok());

    for forbidden in [
        StaticFileServiceUrl::OVERRIDE_ENV_VAR_NAME,
        INTERNAL_API_SECRET_KEY_ENV,
        LOG_SENSITIVE_BODIES_ENV,
    ] {
        let err = check_process_overrides([forbidden.into()]).expect_err("override refused");
        assert!(err.to_string().contains(forbidden));
    }
}

#[test]
fn confirmation_requires_exact_phrase_and_fails_closed_on_eof_or_decline() {
    let file_id = Uuid::parse_str(TEST_FILE_ID).unwrap();

    let local = Target::new(Deployment::Local);
    for (answer, expected) in [
        ("y\n", true),
        ("y\r\n", true),
        ("y", false),
        ("yes\n", false),
        ("n\n", false),
        ("", false),
    ] {
        let mut stderr = Vec::new();
        assert_eq!(
            confirm(answer.as_bytes(), &mut stderr, &local, file_id),
            expected,
            "local answer: {answer:?}"
        );
    }

    let prod = Target::new(Deployment::Prod);
    for (answer, expected) in [
        (format!("prod delete {file_id}\n"), true),
        (format!("prod delete {file_id}\r\n"), true),
        (format!("prod delete {file_id}"), false),
        ("y\n".to_owned(), false),
        ("prod delete\n".to_owned(), false),
        ("no\n".to_owned(), false),
        (String::new(), false),
    ] {
        let mut stderr = Vec::new();
        assert_eq!(
            confirm(answer.as_bytes(), &mut stderr, &prod, file_id),
            expected,
            "prod answer: {answer:?}"
        );
        let prompt = String::from_utf8(stderr).unwrap();
        assert!(prompt.contains("prod"));
        assert!(prompt.contains(prod.service_url.as_str()));
        assert!(prompt.contains(&file_id.to_string()));
    }
}

#[tokio::test]
async fn refuses_non_tty_eof_decline_and_env_overrides_before_key_read_or_transport() {
    let cli = Cli::try_parse_from([
        "delete_file",
        "--env",
        "prod",
        "--internal-api-key-file",
        "/nonexistent/prod.key",
        TEST_FILE_ID,
    ])
    .unwrap();

    // Non-TTY without --yes
    {
        let port = FakeDeletePort::succeeding(reqwest::StatusCode::OK);
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let outcome = run(&cli, [], false, &b""[..], &mut stdout, &mut stderr, &port).await;
        assert_eq!(outcome, Outcome::Refused);
        assert_eq!(ExitCode::from(outcome), ExitCode::from(3));
        assert!(stdout.is_empty(), "refusal must write nothing to stdout");
        assert!(
            String::from_utf8(stderr)
                .unwrap()
                .contains("interactive terminal or --yes")
        );
        assert!(port.key_reads.borrow().is_empty());
        assert!(port.delete_calls.borrow().is_empty());
    }

    // Interactive EOF
    {
        let port = FakeDeletePort::succeeding(reqwest::StatusCode::OK);
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let outcome = run(&cli, [], true, &b""[..], &mut stdout, &mut stderr, &port).await;
        assert_eq!(outcome, Outcome::Refused);
        assert!(stdout.is_empty());
        assert!(
            String::from_utf8(stderr)
                .unwrap()
                .contains("confirmation was not received")
        );
        assert!(port.key_reads.borrow().is_empty());
        assert!(port.delete_calls.borrow().is_empty());
    }

    // Interactive wrong confirmation in prod (`y\n` is not enough for prod)
    {
        let port = FakeDeletePort::succeeding(reqwest::StatusCode::OK);
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let outcome = run(&cli, [], true, &b"y\n"[..], &mut stdout, &mut stderr, &port).await;
        assert_eq!(outcome, Outcome::Refused);
        assert!(stdout.is_empty());
        assert!(port.key_reads.borrow().is_empty());
        assert!(port.delete_calls.borrow().is_empty());
    }

    // Ambient override refused even when --yes is passed
    {
        let yes_cli = Cli::try_parse_from([
            "delete_file",
            "--env",
            "dev",
            "--internal-api-key-file",
            "/nonexistent/dev.key",
            "--yes",
            TEST_FILE_ID,
        ])
        .unwrap();
        let port = FakeDeletePort::succeeding(reqwest::StatusCode::OK);
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let outcome = run(
            &yes_cli,
            [StaticFileServiceUrl::OVERRIDE_ENV_VAR_NAME.into()],
            false,
            &b""[..],
            &mut stdout,
            &mut stderr,
            &port,
        )
        .await;
        assert_eq!(outcome, Outcome::Refused);
        assert!(stdout.is_empty());
        assert!(
            String::from_utf8(stderr)
                .unwrap()
                .contains(StaticFileServiceUrl::OVERRIDE_ENV_VAR_NAME)
        );
        assert!(port.key_reads.borrow().is_empty());
        assert!(port.delete_calls.borrow().is_empty());
    }
}

#[tokio::test]
async fn confirmed_delete_separates_stdout_json_and_stderr_prompt_without_echoing_key() {
    let file_id = Uuid::parse_str(TEST_FILE_ID).unwrap();
    let cli = Cli::try_parse_from([
        "delete_file",
        "--env",
        "prod",
        "--internal-api-key-file",
        "/tmp/prod.key",
        "--json",
        TEST_FILE_ID,
    ])
    .unwrap();

    let port = FakeDeletePort::succeeding(reqwest::StatusCode::OK);
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let answer = format!("prod delete {file_id}\n");

    let outcome = run(
        &cli,
        [],
        true,
        answer.as_bytes(),
        &mut stdout,
        &mut stderr,
        &port,
    )
    .await;

    assert_eq!(outcome, Outcome::Success);
    assert_eq!(ExitCode::from(outcome), ExitCode::SUCCESS);

    let stdout_text = String::from_utf8(stdout).unwrap();
    assert!(stdout_text.ends_with('\n'));
    assert_eq!(stdout_text.lines().count(), 1);
    assert!(!stdout_text.contains(TEST_KEY_SENTINEL));

    let parsed: DeleteFileResult = serde_json::from_str(stdout_text.trim_end()).unwrap();
    assert_eq!(
        parsed,
        DeleteFileResult {
            env: "prod".to_owned(),
            service_url: StaticFileServiceUrl::default_for_environment(Environment::Production)
                .to_string(),
            file_id,
            status: 200,
            deleted: true,
        }
    );

    let stderr_text = String::from_utf8(stderr).unwrap();
    assert!(stderr_text.contains("Permanently delete static file"));
    assert!(stderr_text.contains("prod"));
    assert!(!stderr_text.contains(TEST_KEY_SENTINEL));

    assert_eq!(
        port.key_reads.borrow().as_slice(),
        &[PathBuf::from("/tmp/prod.key")]
    );
    assert_eq!(
        port.delete_calls.borrow().as_slice(),
        &[(
            StaticFileServiceUrl::default_for_environment(Environment::Production).to_string(),
            TEST_KEY_SENTINEL.to_owned(),
            file_id,
        )]
    );
}

#[tokio::test]
async fn yes_human_mode_executes_without_tty_and_keeps_stderr_quiet() {
    let file_id = Uuid::parse_str(TEST_FILE_ID).unwrap();
    let cli = Cli::try_parse_from([
        "delete_file",
        "--env",
        "dev",
        "--internal-api-key-file",
        "/tmp/dev.key",
        "--yes",
        TEST_FILE_ID,
    ])
    .unwrap();

    let port = FakeDeletePort::succeeding(reqwest::StatusCode::OK);
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let outcome = run(&cli, [], false, &b""[..], &mut stdout, &mut stderr, &port).await;
    assert_eq!(outcome, Outcome::Success);
    assert!(stderr.is_empty());

    let stdout_text = String::from_utf8(stdout).unwrap();
    assert!(stdout_text.contains(&file_id.to_string()));
    assert!(stdout_text.contains("dev"));
    assert!(stdout_text.contains("HTTP 200"));
    assert!(!stdout_text.contains(TEST_KEY_SENTINEL));
}

#[tokio::test]
async fn operational_failures_return_exit_1_with_empty_stdout() {
    let cli = Cli::try_parse_from([
        "delete_file",
        "--env",
        "local",
        "--internal-api-key-file",
        "/tmp/local.key",
        "--yes",
        TEST_FILE_ID,
    ])
    .unwrap();

    // Key file read failure -> delete_file never called
    {
        let port = FakeDeletePort::failing_key_read("permission denied");
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let outcome = run(&cli, [], false, &b""[..], &mut stdout, &mut stderr, &port).await;
        assert_eq!(outcome, Outcome::Failed);
        assert_eq!(ExitCode::from(outcome), ExitCode::FAILURE);
        assert!(stdout.is_empty());
        assert!(
            String::from_utf8(stderr)
                .unwrap()
                .contains("permission denied")
        );
        assert!(port.delete_calls.borrow().is_empty());
    }

    // Transport failure -> exit 1, stderr has error, stdout empty, key never echoed
    {
        let port = FakeDeletePort::failing_delete("HTTP 404 Not Found");
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let outcome = run(&cli, [], false, &b""[..], &mut stdout, &mut stderr, &port).await;
        assert_eq!(outcome, Outcome::Failed);
        assert_eq!(ExitCode::from(outcome), ExitCode::FAILURE);
        assert!(stdout.is_empty());
        let stderr_text = String::from_utf8(stderr).unwrap();
        assert!(stderr_text.contains("HTTP 404 Not Found"));
        assert!(!stderr_text.contains(TEST_KEY_SENTINEL));
    }
}

#[test]
fn read_internal_api_key_file_trims_and_rejects_empty_or_missing() {
    let mut valid_file = NamedTempFile::new().unwrap();
    writeln!(valid_file, "  {TEST_KEY_SENTINEL}  ").unwrap();
    let key = read_internal_api_key_file(valid_file.path()).unwrap();
    assert_eq!(key, TEST_KEY_SENTINEL);

    let mut empty_file = NamedTempFile::new().unwrap();
    writeln!(empty_file, "   ").unwrap();
    let empty_err = read_internal_api_key_file(empty_file.path()).unwrap_err();
    assert!(empty_err.to_string().contains("empty"));

    let missing_err =
        read_internal_api_key_file(Path::new("/nonexistent/sfs-delete-file-key")).unwrap_err();
    assert!(
        missing_err
            .to_string()
            .contains("failed to read internal API key file")
    );
}

#[tokio::test]
async fn adapter_deletes_via_wiremock_and_refuses_redirects_without_leaking_key() {
    let file_id = Uuid::parse_str(TEST_FILE_ID).unwrap();
    let server = MockServer::start().await;
    let url = StaticFileServiceUrl::from_owned(server.uri());

    Mock::given(method("DELETE"))
        .and(path(format!("/internal/file/{file_id}")))
        .and(header(INTERNAL_ACCESS_HEADER, TEST_KEY_SENTINEL))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let adapter = StaticFileServiceAdapter;
    let status = adapter
        .delete_file(&url, TEST_KEY_SENTINEL, file_id)
        .await
        .expect("200 delete should succeed");
    assert_eq!(status, reqwest::StatusCode::OK);

    // Redirect must fail closed without following.
    let redirect_server = MockServer::start().await;
    let redirect_url = StaticFileServiceUrl::from_owned(redirect_server.uri());
    Mock::given(method("DELETE"))
        .and(path(format!("/internal/file/{file_id}")))
        .respond_with(
            ResponseTemplate::new(307).insert_header("location", "http://127.0.0.1:1/other"),
        )
        .expect(1)
        .mount(&redirect_server)
        .await;

    let err = adapter
        .delete_file(&redirect_url, TEST_KEY_SENTINEL, file_id)
        .await
        .expect_err("307 redirect must fail");
    let rendered = format!("{err:#} {err:?}");
    assert!(rendered.contains("307"));
    assert!(!rendered.contains(TEST_KEY_SENTINEL));
}
