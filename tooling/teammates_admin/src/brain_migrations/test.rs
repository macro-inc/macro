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
fn status_formats_only_the_index_fields_safe_for_operator_output() {
    let decided_at = "2026-12-07T12:30:00Z".parse().unwrap();
    let answer = IndexedMigration {
        number: MigrationNumber::new(12).unwrap(),
        status: MigrationStatus::Declined,
        decided_at,
        decided_by: Some("internal actor note".to_owned()),
        reason: Some("internal decision note".to_owned()),
        commit_sha: None,
        manifest_blob: "example-blob".to_owned(),
    };
    let row = StatusRow::from(answer);

    assert_eq!(
        serde_json::to_value(&row).unwrap(),
        serde_json::json!({"number":12,"status":"declined","decided_at":"2026-12-07T12:30:00Z"})
    );
    assert_eq!(
        status_table(&[row]),
        "MIGRATION  STATUS    DECIDED AT\n12         declined  2026-12-07T12:30:00+00:00"
    );
}

#[test]
fn unanswered_prints_one_agent_per_line() {
    let first = parse_agent("macro|first@example.com").unwrap();
    let second = parse_agent("macro|second@example.com").unwrap();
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
