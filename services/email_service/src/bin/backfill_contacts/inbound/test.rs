use std::io::Cursor;
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser as _};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::core::{
    BackfillItemStatus, BackfillReport, MacroIdResult, Mode, Outcome, same_environment,
};

use super::*;

#[test]
fn cli_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_cli_invocations() {
    let dry_run = Cli::try_parse_from([
        "backfill_contacts",
        "--env",
        "local",
        "--macro-id",
        "macro|alice@example.com",
    ])
    .expect("parse dry-run");
    assert_eq!(dry_run.env, TargetEnv::Local);
    assert_eq!(dry_run.mode(), Mode::DryRun);
    assert!(!dry_run.needs_confirmation());
    assert!(dry_run.can_confirm(false, false));
    assert_eq!(dry_run.macro_ids.len(), 1);

    let multi = Cli::try_parse_from([
        "backfill_contacts",
        "--env",
        "dev",
        "--macro-id",
        "macro|alice@example.com,macro|bob@example.com",
        "--macro-id",
        "macro|carol@example.com",
        "--contacts-queue",
        "contacts-queue-dev",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("parse multi-id execute");
    assert_eq!(multi.env, TargetEnv::Dev);
    assert_eq!(multi.mode(), Mode::Execute);
    assert!(!multi.needs_confirmation());
    assert!(multi.json);
    assert_eq!(multi.contacts_queue.as_deref(), Some("contacts-queue-dev"));
    assert_eq!(multi.macro_ids.len(), 3);

    let interactive = Cli::try_parse_from(["backfill_contacts", "--env", "prod", "--execute"])
        .expect("parse interactive execute");
    assert!(interactive.needs_confirmation());
    assert!(!interactive.can_confirm(false, true));
    assert!(!interactive.can_confirm(true, false));
    assert!(interactive.can_confirm(true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    assert!(Cli::try_parse_from(["backfill_contacts"]).is_err());
    assert!(Cli::try_parse_from(["backfill_contacts", "--env", "staging"]).is_err());
    assert!(Cli::try_parse_from(["backfill_contacts", "--env", "local", "--yes"]).is_err());
    assert!(
        Cli::try_parse_from([
            "backfill_contacts",
            "--env",
            "local",
            "--macro-id",
            "not-valid"
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from(["backfill_contacts", "--env", "local", "--macro-id", ""]).is_err()
    );
}

#[test]
fn target_env_and_outcome_mappings_are_exhaustive() {
    assert!(same_environment(
        Environment::from(TargetEnv::Local),
        Environment::Local
    ));
    assert!(same_environment(
        Environment::from(TargetEnv::Dev),
        Environment::Develop
    ));
    assert!(same_environment(
        Environment::from(TargetEnv::Prod),
        Environment::Production
    ));

    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::PartialFailure), ExitCode::FAILURE);
    assert_eq!(
        ExitCode::from(Outcome::OperationalFailure),
        ExitCode::FAILURE
    );
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[test]
fn confirm_execute_requires_exact_yes_and_shows_sanitized_target() {
    for (input, expected) in [
        ("yes\n", true),
        ("yes\r\n", true),
        ("yes", false),
        ("y\n", false),
        ("YES\n", false),
        ("no\n", false),
        ("", false),
    ] {
        let mut diagnostics = Vec::new();
        let approved = confirm_execute(
            Cursor::new(input),
            &mut diagnostics,
            Environment::Production,
            "macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb",
            "contacts-queue-prod",
            2,
        )
        .expect("confirm prompt io");

        assert_eq!(approved, expected, "input={input:?}");
        let prompt = String::from_utf8(diagnostics).expect("utf-8 prompt");
        assert!(prompt.contains("prod"));
        assert!(prompt.contains("macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"));
        assert!(prompt.contains("contacts-queue-prod"));
        assert!(prompt.contains("2 macro IDs"));
    }
}

#[test]
fn write_report_renders_single_line_json_and_human_text() {
    let link_id = Uuid::now_v7();
    let report = BackfillReport {
        environment: Environment::Local,
        mode: Mode::DryRun,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        contacts_queue: "contacts-queue".to_owned(),
        total_requested: 1,
        succeeded: 1,
        missing_links: 0,
        failed: 0,
        contacts_discovered: 3,
        contacts_published: 0,
        results: vec![MacroIdResult {
            macro_id: MacroUserIdStr::try_from("macro|alice@example.com".to_owned())
                .expect("macro id"),
            link_id: Some(link_id),
            status: BackfillItemStatus::DryRunReady,
            contacts_discovered: 3,
            contacts_published: 0,
            error: None,
        }],
    };

    let mut json_buf = Vec::new();
    write_report(&mut json_buf, true, &report).expect("write json");
    let json_text = String::from_utf8(json_buf).expect("utf-8 json");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).expect("valid json");
    assert_eq!(parsed["environment"], "local");
    assert_eq!(parsed["mode"], "dry-run");
    assert_eq!(parsed["contacts_discovered"], 3);

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &report).expect("write text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Environment: local"));
    assert!(text.contains("Mode: dry-run"));
    assert!(text.contains("Contacts discovered: 3"));
}
