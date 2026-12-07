use clap::{CommandFactory, error::ErrorKind};

use super::*;

#[test]
fn command_definition_is_valid() {
    Cli::command().debug_assert();
}

#[test]
fn status_accepts_a_typed_agent_and_explicit_environment() {
    let cli = Cli::try_parse_from([
        "brain-migrations",
        "--env",
        "dev",
        "--internal-api-key-file",
        "key",
        "status",
        "macro|agent@example.com",
    ])
    .unwrap();

    assert!(matches!(Environment::from(cli.env), Environment::Develop));
    let Command::Status { agent } = cli.command else {
        panic!("expected status");
    };
    assert_eq!(agent.as_ref(), "macro|agent@example.com");
}

#[test]
fn requires_an_explicit_environment() {
    let error = Cli::try_parse_from([
        "brain-migrations",
        "--internal-api-key-file",
        "key",
        "unanswered",
        "1",
    ])
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
}

#[test]
fn rejects_an_unsupported_environment() {
    let error = Cli::try_parse_from([
        "brain-migrations",
        "--env",
        "local",
        "--internal-api-key-file",
        "key",
        "unanswered",
        "1",
    ])
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidValue);
}

#[test]
fn rejects_an_invalid_agent_during_parsing() {
    let error = Cli::try_parse_from([
        "brain-migrations",
        "--env",
        "prod",
        "--internal-api-key-file",
        "key",
        "status",
        "invalid",
    ])
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ValueValidation);
}
