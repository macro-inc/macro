use std::io::Cursor;
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser as _};
use macro_env::Environment;
use uuid::Uuid;

use crate::core::{BatchSize, Mode, Outcome, ReverseSfsReport, ScopeKind, same_environment};

use super::*;

#[test]
fn cli_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_cli_invocations() {
    let dry_run = Cli::try_parse_from(["reverse_sfs_mappings", "--env", "local"])
        .expect("parse minimal dry-run");
    assert_eq!(dry_run.env, TargetEnv::Local);
    assert_eq!(dry_run.mode(), Mode::DryRun);
    assert!(!dry_run.needs_confirmation());
    assert!(dry_run.can_confirm(false, false));
    assert!(dry_run.link_ids.is_empty());
    assert!(!dry_run.all_links);
    assert!(dry_run.batch_size.is_none());
    assert!(dry_run.offset.is_none());

    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();
    let u3 = Uuid::now_v7();
    let combo = format!("{},{}", u1.hyphenated(), u2.hyphenated());
    let u3_str = u3.hyphenated().to_string();

    let with_links = Cli::try_parse_from([
        "reverse_sfs_mappings",
        "--env",
        "dev",
        "--link-id",
        &combo,
        "--link-id",
        &u3_str,
        "--batch-size",
        "250",
        "--offset",
        "50",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("parse links execute");
    assert_eq!(with_links.env, TargetEnv::Dev);
    assert_eq!(with_links.mode(), Mode::Execute);
    assert!(!with_links.needs_confirmation());
    assert!(with_links.json);
    assert_eq!(with_links.link_ids, vec![u1, u2, u3]);
    assert_eq!(with_links.batch_size.map(BatchSize::get), Some(250));
    assert_eq!(with_links.offset, Some(50));

    let all_interactive = Cli::try_parse_from([
        "reverse_sfs_mappings",
        "--env",
        "prod",
        "--all-links",
        "--execute",
    ])
    .expect("parse all-links interactive execute");
    assert!(all_interactive.all_links);
    assert!(all_interactive.needs_confirmation());
    assert!(!all_interactive.can_confirm(false, true));
    assert!(!all_interactive.can_confirm(true, false));
    assert!(all_interactive.can_confirm(true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    let u1 = Uuid::now_v7().hyphenated().to_string();

    assert!(Cli::try_parse_from(["reverse_sfs_mappings"]).is_err());
    assert!(Cli::try_parse_from(["reverse_sfs_mappings", "--env", "staging"]).is_err());
    assert!(Cli::try_parse_from(["reverse_sfs_mappings", "--env", "local", "--yes"]).is_err());
    assert!(
        Cli::try_parse_from([
            "reverse_sfs_mappings",
            "--env",
            "local",
            "--link-id",
            &u1,
            "--all-links",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "reverse_sfs_mappings",
            "--env",
            "local",
            "--link-id",
            "not-a-uuid",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "reverse_sfs_mappings",
            "--env",
            "local",
            "--batch-size",
            "0"
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "reverse_sfs_mappings",
            "--env",
            "local",
            "--batch-size",
            "1001",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from(["reverse_sfs_mappings", "--env", "local", "--offset", "-1"]).is_err()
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
fn confirm_execute_requires_exact_yes_and_shows_all_sanitized_target_details() {
    let target = ConfirmationTarget {
        environment: Environment::Production,
        database: "macro-db-prod.abc.example.com:5432/macrodb",
        scope: "3 link IDs",
        batch_size: BatchSize::try_new(25).expect("valid batch size"),
        offset: 100,
    };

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
        let approved =
            confirm_execute(Cursor::new(input), &mut diagnostics, &target).expect("confirm io");

        assert_eq!(approved, expected, "input={input:?}");
        let prompt = String::from_utf8(diagnostics).expect("utf-8 prompt");
        assert!(prompt.contains("reverse SFS URL mappings"), "{prompt}");
        assert!(prompt.contains("prod"), "{prompt}");
        assert!(
            prompt.contains("macro-db-prod.abc.example.com:5432/macrodb"),
            "{prompt}"
        );
        assert!(prompt.contains("3 link IDs"), "{prompt}");
        assert!(prompt.contains("25"), "{prompt}");
        assert!(prompt.contains("100"), "{prompt}");
    }
}

#[test]
fn write_report_renders_single_line_json_and_human_text() {
    let report = ReverseSfsReport {
        environment: Environment::Local,
        mode: Mode::DryRun,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        scope: ScopeKind::Links,
        link_count: Some(2),
        batch_size: 10,
        offset: 5,
        total_messages: 40,
        messages_scanned: 35,
        messages_with_sfs_urls: 12,
        messages_would_update: 10,
        messages_updated: 0,
        urls_reversed: 18,
        urls_not_found: 3,
    };

    let mut json_buf = Vec::new();
    write_report(&mut json_buf, true, &report).expect("write json");
    let json_text = String::from_utf8(json_buf).expect("utf-8 json");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).expect("valid json");
    assert_eq!(parsed["environment"], "local");
    assert_eq!(parsed["mode"], "dry-run");
    assert_eq!(parsed["database"], "127.0.0.1:5432/macrodb");
    assert_eq!(parsed["scope"], "links");
    assert_eq!(parsed["link_count"], 2);
    assert_eq!(parsed["messages_scanned"], 35);
    assert_eq!(parsed["messages_would_update"], 10);
    assert_eq!(parsed["messages_updated"], 0);
    assert_eq!(parsed["urls_reversed"], 18);
    assert_eq!(parsed["urls_not_found"], 3);

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &report).expect("write text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Environment: local"), "{text}");
    assert!(text.contains("Mode: dry-run"), "{text}");
    assert!(text.contains("Database: 127.0.0.1:5432/macrodb"), "{text}");
    assert!(text.contains("Scope: 2 link IDs"), "{text}");
    assert!(text.contains("Messages would update: 10"), "{text}");
    assert!(text.contains("URLs reversed: 18"), "{text}");
    assert!(text.contains("URLs not found: 3"), "{text}");
}
