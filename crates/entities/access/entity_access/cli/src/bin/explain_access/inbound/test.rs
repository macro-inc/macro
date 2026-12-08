use std::{
    io,
    sync::{Arc, Mutex},
};

use clap::{CommandFactory as _, error::ErrorKind};
use entity_access_core::models::{
    AccessError, AccessExplanation, AccessGrant, AccessLevel, Entity, EntityPermission,
};
use entity_access_management_types::EntityAccessSourceType;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use tracing::instrument::WithSubscriber as _;
use tracing_subscriber::EnvFilter;

use super::*;

#[derive(Clone)]
struct FakeExplainService {
    result: Result<AccessExplanation, FakeError>,
    log_message: Option<&'static str>,
}

#[derive(Clone, Copy)]
enum FakeError {
    BadRequest(&'static str),
    Internal(&'static str),
}

impl ExplainAccessService for FakeExplainService {
    async fn explain_access(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<AccessExplanation, AccessError> {
        if let Some(message) = self.log_message {
            tracing::info!(target: "explain_access::test", "{message}");
        }
        match &self.result {
            Ok(explanation) => Ok(explanation.clone()),
            Err(FakeError::BadRequest(msg)) => Err(AccessError::BadRequest(msg)),
            Err(FakeError::Internal(msg)) => {
                Err(AccessError::Internal(rootcause::report!("{msg}")))
            }
        }
    }
}

#[derive(Clone, Default)]
struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

impl SharedBuffer {
    fn contents(&self) -> String {
        let bytes = self.0.lock().expect("lock buffer").clone();
        String::from_utf8(bytes).expect("UTF-8 buffer")
    }
}

struct SharedWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for SharedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("lock writer").extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for SharedBuffer {
    type Writer = SharedWriter;

    fn make_writer(&'a self) -> Self::Writer {
        SharedWriter(Arc::clone(&self.0))
    }
}

fn sample_explanation() -> AccessExplanation {
    let user_id = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).expect("user id");
    AccessExplanation::from_grants(
        user_id,
        Entity {
            entity_id: "doc-123".to_owned(),
            entity_type: EntityType::Document,
        },
        vec![AccessGrant::EntityAccess {
            source_type: EntityAccessSourceType::User,
            source_id: "macro|alice@example.com".to_owned(),
            access_level: AccessLevel::Edit,
            granted_from_project_id: None,
        }],
    )
}

#[test]
fn clap_grammar_and_valid_invocations() {
    Cli::command().debug_assert();

    let cli = Cli::try_parse_from([
        "explain_access",
        "--env",
        "local",
        "--user",
        "macro|alice@example.com",
        "--entity-id",
        "doc-123",
        "--entity-type",
        "document",
    ])
    .expect("valid local invocation");
    assert_eq!(cli.env, TargetEnv::Local);
    assert!(matches!(Environment::from(cli.env), Environment::Local));
    assert_eq!(cli.user.to_string(), "macro|alice@example.com");
    assert_eq!(cli.entity_id, "doc-123");
    assert_eq!(cli.entity_type, EntityType::Document);
    assert_eq!(cli.output_format(), OutputFormat::Text);

    let cli = Cli::try_parse_from([
        "explain_access",
        "--env",
        "dev",
        "--user",
        "macro|Alice@Example.com",
        "--entity-id",
        "thread-1",
        "--entity-type",
        "thread",
        "--format",
        "json",
    ])
    .expect("valid dev thread alias with --format json");
    assert_eq!(cli.env, TargetEnv::Dev);
    assert!(matches!(Environment::from(cli.env), Environment::Develop));
    assert_eq!(cli.user.to_string(), "macro|alice@example.com");
    assert_eq!(cli.entity_type, EntityType::EmailThread);
    assert_eq!(cli.output_format(), OutputFormat::Json);

    let cli = Cli::try_parse_from([
        "explain_access",
        "--env",
        "prod",
        "--user",
        "macro|bob@example.com",
        "--entity-id",
        "doc-9",
        "--entity-type",
        "email_thread",
        "--json",
    ])
    .expect("valid prod with --json shorthand");
    assert_eq!(cli.env, TargetEnv::Prod);
    assert!(matches!(
        Environment::from(cli.env),
        Environment::Production
    ));
    assert_eq!(cli.entity_type, EntityType::EmailThread);
    assert_eq!(cli.output_format(), OutputFormat::Json);
}

#[test]
fn clap_rejects_missing_malformed_and_conflicting_arguments() {
    for (args, expected) in [
        (
            &[
                "explain_access",
                "--user",
                "macro|alice@example.com",
                "--entity-id",
                "doc-1",
                "--entity-type",
                "document",
            ][..],
            ErrorKind::MissingRequiredArgument,
        ),
        (
            &[
                "explain_access",
                "--env",
                "staging",
                "--user",
                "macro|alice@example.com",
                "--entity-id",
                "doc-1",
                "--entity-type",
                "document",
            ][..],
            ErrorKind::InvalidValue,
        ),
        (
            &[
                "explain_access",
                "--env",
                "local",
                "--user",
                "alice@example.com",
                "--entity-id",
                "doc-1",
                "--entity-type",
                "document",
            ][..],
            ErrorKind::ValueValidation,
        ),
        (
            &[
                "explain_access",
                "--env",
                "local",
                "--user",
                "macro|alice@example.com",
                "--entity-id",
                "   ",
                "--entity-type",
                "document",
            ][..],
            ErrorKind::ValueValidation,
        ),
        (
            &[
                "explain_access",
                "--env",
                "local",
                "--user",
                "macro|alice@example.com",
                "--entity-id",
                "doc-1",
                "--entity-type",
                "not_a_real_type",
            ][..],
            ErrorKind::ValueValidation,
        ),
        (
            &[
                "explain_access",
                "--env",
                "local",
                "--user",
                "macro|alice@example.com",
                "--entity-id",
                "doc-1",
                "--entity-type",
                "document",
                "--format",
                "text",
                "--json",
            ][..],
            ErrorKind::ArgumentConflict,
        ),
        (
            &[
                "explain_access",
                "--env",
                "local",
                "--user",
                "macro|alice@example.com",
                "--entity-id",
                "doc-1",
                "--entity-type",
                "document",
                "--format",
                "json",
                "--json",
            ][..],
            ErrorKind::ArgumentConflict,
        ),
        (
            &[
                "explain_access",
                "--env",
                "dev",
                "--env",
                "prod",
                "--user",
                "macro|alice@example.com",
                "--entity-id",
                "doc-1",
                "--entity-type",
                "document",
            ][..],
            ErrorKind::ArgumentConflict,
        ),
        (&["explain_access", "--help"][..], ErrorKind::DisplayHelp),
        (
            &["explain_access", "--version"][..],
            ErrorKind::DisplayVersion,
        ),
    ] {
        assert_eq!(
            Cli::try_parse_from(args).expect_err("clap response").kind(),
            expected,
            "args: {args:?}",
        );
    }
}

#[tokio::test]
async fn execute_keeps_text_result_on_stdout_and_tracing_on_stderr() {
    let cli = Cli::try_parse_from([
        "explain_access",
        "--env",
        "local",
        "--user",
        "macro|alice@example.com",
        "--entity-id",
        "doc-123",
        "--entity-type",
        "document",
    ])
    .expect("valid cli");
    let service = FakeExplainService {
        result: Ok(sample_explanation()),
        log_message: Some("diagnostic-marker"),
    };

    let stderr = SharedBuffer::default();
    let subscriber = crate::outbound::subscriber(EnvFilter::new("info"), stderr.clone());
    let mut stdout = Vec::new();
    let outcome = execute(&cli, &service, &mut stdout)
        .with_subscriber(subscriber)
        .await
        .expect("execute text");

    assert_eq!(outcome, Outcome::Success);
    let stdout = String::from_utf8(stdout).expect("UTF-8 stdout");
    assert_eq!(stdout, format!("{}", sample_explanation()));
    assert!(!stdout.contains("diagnostic-marker"));

    let stderr = stderr.contents();
    assert!(stderr.contains("diagnostic-marker"));
    assert!(!stderr.contains("entity_access user macro|alice@example.com"));
}

#[tokio::test]
async fn execute_keeps_json_result_on_stdout_for_both_format_and_json_flag() {
    let explanation = sample_explanation();
    for flag in [&["--format", "json"][..], &["--json"][..]] {
        let mut args = vec![
            "explain_access",
            "--env",
            "dev",
            "--user",
            "macro|alice@example.com",
            "--entity-id",
            "doc-123",
            "--entity-type",
            "document",
        ];
        args.extend_from_slice(flag);
        let cli = Cli::try_parse_from(args).expect("valid json cli");
        let service = FakeExplainService {
            result: Ok(explanation.clone()),
            log_message: Some("json-diagnostic-marker"),
        };

        let stderr = SharedBuffer::default();
        let subscriber = crate::outbound::subscriber(EnvFilter::new("info"), stderr.clone());
        let mut stdout = Vec::new();
        let outcome = execute(&cli, &service, &mut stdout)
            .with_subscriber(subscriber)
            .await
            .expect("execute json");

        assert_eq!(outcome, Outcome::Success);
        let stdout = String::from_utf8(stdout).expect("UTF-8 stdout");
        assert!(stdout.ends_with('\n'));
        assert!(!stdout.contains("json-diagnostic-marker"));

        let parsed: serde_json::Value =
            serde_json::from_str(&stdout).expect("stdout must be a single valid JSON document");
        assert_eq!(parsed["user_id"], "macro|alice@example.com");
        assert_eq!(parsed["entity"]["entity_id"], "doc-123");
        assert_eq!(
            parsed["effective"],
            serde_json::to_value(EntityPermission::AccessLevel {
                access_level: AccessLevel::Edit
            })
            .expect("serialize permission")
        );
        assert_eq!(parsed["grants"].as_array().map(Vec::len), Some(1));

        let stderr = stderr.contents();
        assert!(stderr.contains("json-diagnostic-marker"));
        assert!(!stderr.contains("\"entity_id\""));
    }
}

#[tokio::test]
async fn execute_renders_no_access_as_success_and_propagates_errors_without_stdout() {
    let user_id = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).expect("user id");
    let no_access = AccessExplanation::from_grants(
        user_id,
        Entity {
            entity_id: "doc-404".to_owned(),
            entity_type: EntityType::Document,
        },
        vec![],
    );

    let cli = Cli::try_parse_from([
        "explain_access",
        "--env",
        "local",
        "--user",
        "macro|alice@example.com",
        "--entity-id",
        "doc-404",
        "--entity-type",
        "document",
        "--json",
    ])
    .expect("valid cli");
    let service = FakeExplainService {
        result: Ok(no_access),
        log_message: None,
    };
    let mut stdout = Vec::new();
    let outcome = execute(&cli, &service, &mut stdout)
        .await
        .expect("no access is still success");
    assert_eq!(outcome, Outcome::Success);
    let parsed: serde_json::Value = serde_json::from_slice(&stdout).expect("valid no-access json");
    assert!(parsed["effective"].is_null());
    assert_eq!(parsed["grants"], serde_json::json!([]));

    let failing_service = FakeExplainService {
        result: Err(FakeError::BadRequest("Unsupported entity type")),
        log_message: None,
    };
    let mut stdout = Vec::new();
    let err = execute(&cli, &failing_service, &mut stdout)
        .await
        .expect_err("service error should fail");
    assert!(err.to_string().contains("Unsupported entity type"));
    assert!(stdout.is_empty());

    let internal_service = FakeExplainService {
        result: Err(FakeError::Internal("database timeout")),
        log_message: None,
    };
    let mut stdout = Vec::new();
    let err = execute(&cli, &internal_service, &mut stdout)
        .await
        .expect_err("internal error should fail");
    assert!(err.to_string().contains("database timeout"));
    assert!(stdout.is_empty());
}

#[test]
fn outcome_maps_exhaustively_to_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
