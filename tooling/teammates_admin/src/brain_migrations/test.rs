use clap::{CommandFactory, Parser, error::ErrorKind};

use super::*;
use crate::{Cli, Command, OperatorCommand, cli::Env};

#[test]
fn parses_status_with_root_environment_and_typed_agent() {
    Cli::command().debug_assert();
    let cli = Cli::try_parse_from([
        "teammates_admin",
        "--env",
        "dev",
        "--json",
        "brain-migrations",
        "status",
        "macro|agent@example.com",
        "--internal-api-key-file",
        "key",
    ])
    .unwrap();

    assert_eq!(cli.env, Some(Env::Dev));
    assert!(cli.json);
    let Command::Operator(OperatorCommand::BrainMigrations(BrainMigrationCommand::Status {
        agent,
        internal_api_key_file,
    })) = cli.command
    else {
        panic!("expected brain migration status");
    };
    assert_eq!(agent.as_ref(), "macro|agent@example.com");
    assert_eq!(internal_api_key_file, PathBuf::from("key"));
}

#[test]
fn rejects_a_malformed_agent_id() {
    let error = match Cli::try_parse_from([
        "teammates_admin",
        "--env",
        "dev",
        "brain-migrations",
        "status",
        "invalid",
        "--internal-api-key-file",
        "key",
    ]) {
        Ok(_) => panic!("expected clap to reject the agent ID"),
        Err(error) => error,
    };
    assert_eq!(error.kind(), ErrorKind::ValueValidation);
}

#[test]
fn parses_unanswered_with_an_explicit_prod_environment() {
    let cli = Cli::try_parse_from([
        "teammates_admin",
        "--env",
        "prod",
        "brain-migrations",
        "unanswered",
        "12",
        "--internal-api-key-file",
        "key",
    ])
    .unwrap();

    assert_eq!(cli.env, Some(Env::Prod));
    let Command::Operator(OperatorCommand::BrainMigrations(BrainMigrationCommand::Unanswered {
        number,
        limit,
        ..
    })) = cli.command
    else {
        panic!("expected unanswered migrations");
    };
    assert_eq!(number.get(), 12);
    assert_eq!(limit, 100);
}

#[tokio::test]
async fn an_environment_is_required_before_dispatch() {
    let cli = Cli::try_parse_from([
        "teammates_admin",
        "brain-migrations",
        "unanswered",
        "12",
        "--internal-api-key-file",
        "key",
    ])
    .unwrap();
    let Command::Operator(command) = cli.command else {
        panic!("expected an operator command");
    };
    let code = crate::operate(cli.env, cli.json, command).await;
    assert_eq!(code, crate::cli::Exit::Usage.code());
}

#[test]
fn status_includes_decision_metadata_in_json_and_table() {
    let decided_at = "2026-12-07T12:30:00Z".parse().unwrap();
    let answer = IndexedMigration {
        number: MigrationNumber::new(12).unwrap(),
        status: MigrationStatus::Declined,
        decided_at,
        decided_by: Some("internal actor note".to_owned()),
        reason: Some("declined\nreview later".to_owned()),
        commit_sha: None,
        manifest_blob: "example-blob".to_owned(),
    };
    let row = StatusRow::from(answer);

    assert_eq!(
        serde_json::to_value(&row).unwrap(),
        serde_json::json!({
            "number": 12,
            "status": "declined",
            "decidedAt": "2026-12-07T12:30:00Z",
            "decidedBy": "internal actor note",
            "reason": "declined\nreview later"
        })
    );
    let table = status_table(&[row]);
    let mut lines = table.lines();
    assert!(lines.next().unwrap().contains("DECIDED BY"));
    assert!(
        lines
            .next()
            .unwrap()
            .ends_with(r"internal actor note  declined\nreview later")
    );
    assert_eq!(lines.next(), None);
}

#[test]
fn unanswered_prints_one_agent_per_line() {
    let first = parse_user_id("macro|first@example.com").unwrap();
    let second = parse_user_id("macro|second@example.com").unwrap();
    assert_eq!(
        unanswered_lines(&[first, second]),
        "macro|first@example.com\nmacro|second@example.com"
    );
}

#[test]
fn maps_status_failures_without_printing_response_content() {
    let failure = client_failure(AgentGitClientError::Status {
        status: StatusCode::UNAUTHORIZED,
        body: "internal response note".to_owned(),
    });

    assert_eq!(failure.exit, Exit::Unauthorized);
    assert!(
        !failure
            .report
            .to_string()
            .contains("internal response note")
    );
}

#[test]
fn maps_an_invalid_internal_credential_to_invalid() {
    let failure = client_failure(AgentGitClientError::InvalidInternalCredential);
    assert_eq!(failure.exit, Exit::Invalid);
}

#[tokio::test]
async fn key_file_read_failure_names_the_path() {
    let temp = tempfile::tempdir().unwrap();
    let key_file = temp.path().join("missing-test-key");
    let failure = run(
        BrainMigrationCommand::Unanswered {
            number: MigrationNumber::new(12).unwrap(),
            limit: 100,
            internal_api_key_file: key_file.clone(),
        },
        Context {
            env: Env::Local.into(),
            json: false,
        },
    )
    .await
    .unwrap_err();
    assert!(
        failure
            .report
            .to_string()
            .contains(key_file.to_str().unwrap())
    );
}
