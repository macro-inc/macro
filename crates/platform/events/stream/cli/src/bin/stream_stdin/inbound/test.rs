use std::process::ExitCode;

use clap::{CommandFactory, Parser};
use entity_kind::EntityType;
use rootcause::report;
use stream_core::StreamId;

use crate::{
    core::{
        DEFAULT_ENTITY_ID, DEFAULT_ENTITY_TYPE, DEFAULT_STREAM_ID, StreamSummary, TargetRefusal,
    },
    inbound::{Cli, Outcome, write_error, write_refusal, write_summary},
};

#[test]
fn cli_definition_is_valid() {
    Cli::command().debug_assert();
}

#[test]
fn parses_zero_arg_local_defaults() {
    let cli = Cli::try_parse_from(["stream_stdin"]).expect("parse defaults");

    assert_eq!(cli.redis_url, None);
    assert_eq!(cli.database_url, None);
    assert_eq!(cli.entity_type, DEFAULT_ENTITY_TYPE);
    assert_eq!(cli.entity_id, DEFAULT_ENTITY_ID);
    assert_eq!(cli.stream_id, DEFAULT_STREAM_ID);
    assert!(!cli.cleanup);
    assert!(!cli.yes);
    assert!(!cli.json);
    assert!(!cli.needs_cleanup_approval());
    assert_eq!(
        cli.stream_id(),
        StreamId {
            entity_type: EntityType::Channel,
            entity_id: DEFAULT_ENTITY_ID.to_owned(),
            stream_id: DEFAULT_STREAM_ID.to_owned(),
        }
    );
}

#[test]
fn parses_explicit_overrides_and_approved_cleanup() {
    let cli = Cli::try_parse_from([
        "stream_stdin",
        "--redis-url",
        "redis://127.0.0.1:6380/2",
        "--database-url",
        "postgres://127.0.0.1:5433/macrodb",
        "--entity-type",
        "agent_session",
        "--entity-id",
        "019467c2-49d0-7d99-b0b9-000000000001",
        "--stream-id",
        "manual-run",
        "--cleanup",
        "--yes",
        "--json",
    ])
    .expect("parse explicit flags");

    assert_eq!(cli.redis_url.as_deref(), Some("redis://127.0.0.1:6380/2"));
    assert_eq!(
        cli.database_url.as_deref(),
        Some("postgres://127.0.0.1:5433/macrodb")
    );
    assert_eq!(cli.entity_type, EntityType::AgentSession);
    assert_eq!(cli.entity_id, "019467c2-49d0-7d99-b0b9-000000000001");
    assert_eq!(cli.stream_id, "manual-run");
    assert!(cli.cleanup);
    assert!(cli.yes);
    assert!(cli.json);
    assert!(!cli.needs_cleanup_approval());
}

#[test]
fn cleanup_without_yes_requires_approval_and_stray_yes_is_rejected() {
    let cleanup_only = Cli::try_parse_from(["stream_stdin", "--cleanup"]).expect("parse --cleanup");
    assert!(cleanup_only.needs_cleanup_approval());

    let stray_yes = Cli::try_parse_from(["stream_stdin", "--yes"]);
    assert!(stray_yes.is_err());
}

#[test]
fn rejects_unsupported_env_flag_and_invalid_stream_identifiers() {
    assert!(Cli::try_parse_from(["stream_stdin", "--env", "prod"]).is_err());
    assert!(Cli::try_parse_from(["stream_stdin", "--env", "dev"]).is_err());
    assert!(Cli::try_parse_from(["stream_stdin", "--entity-type", "not_a_type"]).is_err());
    assert!(Cli::try_parse_from(["stream_stdin", "--entity-id", ""]).is_err());
    assert!(Cli::try_parse_from(["stream_stdin", "--entity-id", " leading"]).is_err());
    assert!(Cli::try_parse_from(["stream_stdin", "--stream-id", ""]).is_err());
    assert!(Cli::try_parse_from(["stream_stdin", "--stream-id", "bad:stream"]).is_err());
    assert!(Cli::try_parse_from(["stream_stdin", "--stream-id", "bad stream"]).is_err());
}

#[test]
fn maps_outcomes_to_expected_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[test]
fn renders_human_and_json_summaries_and_stderr_diagnostics() {
    let summary = StreamSummary {
        stream: "channel:019467c2-49d0-7d99-b0b9-d535811a337d:stdin".to_owned(),
        entity_type: EntityType::Channel,
        entity_id: DEFAULT_ENTITY_ID.to_owned(),
        stream_id: DEFAULT_STREAM_ID.to_owned(),
        cleaned_up: true,
        appended_lines: 2,
        skipped_empty_lines: 1,
    };

    let mut text = Vec::new();
    write_summary(&mut text, false, &summary).expect("render text summary");
    assert_eq!(
        String::from_utf8(text).expect("utf-8"),
        "stream: channel:019467c2-49d0-7d99-b0b9-d535811a337d:stdin\ncleaned_up: true\nappended_lines: 2\nskipped_empty_lines: 1\n"
    );

    let mut json = Vec::new();
    write_summary(&mut json, true, &summary).expect("render json summary");
    let json_text = String::from_utf8(json).expect("utf-8");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(json_text.trim_end()).expect("valid json");
    assert_eq!(
        parsed,
        serde_json::json!({
            "stream": "channel:019467c2-49d0-7d99-b0b9-d535811a337d:stdin",
            "entity_type": "channel",
            "entity_id": DEFAULT_ENTITY_ID,
            "stream_id": DEFAULT_STREAM_ID,
            "cleaned_up": true,
            "appended_lines": 2,
            "skipped_empty_lines": 1,
        })
    );

    let mut refusal_buf = Vec::new();
    write_refusal(&mut refusal_buf, &TargetRefusal::CleanupRequiresYes).expect("write refusal");
    assert_eq!(
        String::from_utf8(refusal_buf).expect("utf-8"),
        "stream_stdin refused: pass --yes with --cleanup because stdin carries stream lines\n"
    );

    let mut error_buf = Vec::new();
    write_error(
        &mut error_buf,
        &report!("could not connect to local PostgreSQL"),
    )
    .expect("write error");
    assert_eq!(
        String::from_utf8(error_buf).expect("utf-8"),
        "stream_stdin failed: could not connect to local PostgreSQL\n"
    );
}
