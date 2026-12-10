use std::io::Cursor;
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser as _};
use macro_env::Environment;
use uuid::Uuid;

use crate::core::{
    BackfillMode, BackfillReport, Concurrency, LinkResult, LinkSelection, Outcome,
    parse_concurrency, same_environment,
};

use super::*;

#[test]
fn cli_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_cli_invocations() {
    let first = Uuid::now_v7();
    let second = Uuid::now_v7();
    let third = Uuid::now_v7();

    let dry_run = Cli::try_parse_from(["backfill_outlook_snippets", "--env", "local"])
        .expect("parse bare dry-run");
    assert_eq!(dry_run.env, TargetEnv::Local);
    assert_eq!(dry_run.mode(), BackfillMode::DryRun);
    assert!(!dry_run.fail_on_stale);
    assert!(!dry_run.needs_confirmation());
    assert!(dry_run.can_confirm(false, false));
    assert!(dry_run.link_ids.is_empty());
    assert!(!dry_run.all_links);
    assert_eq!(dry_run.concurrency, None);

    let verify = Cli::try_parse_from([
        "backfill_outlook_snippets",
        "--env",
        "dev",
        "--fail-on-stale",
    ])
    .expect("parse fail-on-stale dry-run");
    assert_eq!(verify.mode(), BackfillMode::DryRun);
    assert!(verify.fail_on_stale);

    let multi = Cli::try_parse_from([
        "backfill_outlook_snippets",
        "--env",
        "dev",
        "--link-id",
        &format!("{first},{second}"),
        "--link-id",
        &third.to_string(),
        "--concurrency",
        "50",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("parse multi-link execute");
    assert_eq!(multi.env, TargetEnv::Dev);
    assert_eq!(multi.mode(), BackfillMode::Execute);
    assert!(!multi.needs_confirmation());
    assert!(multi.json);
    assert_eq!(multi.link_ids, vec![first, second, third]);
    assert_eq!(multi.concurrency.map(Concurrency::get), Some(50));

    let all_interactive = Cli::try_parse_from([
        "backfill_outlook_snippets",
        "--env",
        "prod",
        "--all-links",
        "--execute",
    ])
    .expect("parse interactive all-links execute");
    assert!(all_interactive.all_links);
    assert!(all_interactive.needs_confirmation());
    assert!(!all_interactive.can_confirm(false, true));
    assert!(!all_interactive.can_confirm(true, false));
    assert!(all_interactive.can_confirm(true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    let link_id = Uuid::now_v7().to_string();

    assert!(Cli::try_parse_from(["backfill_outlook_snippets"]).is_err());
    assert!(Cli::try_parse_from(["backfill_outlook_snippets", "--env", "staging"]).is_err());
    assert!(Cli::try_parse_from(["backfill_outlook_snippets", "--env", "local", "--yes"]).is_err());
    assert!(
        Cli::try_parse_from([
            "backfill_outlook_snippets",
            "--env",
            "local",
            "--execute",
            "--fail-on-stale",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_outlook_snippets",
            "--env",
            "local",
            "--link-id",
            &link_id,
            "--all-links",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_outlook_snippets",
            "--env",
            "local",
            "--link-id",
            "not-a-uuid",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_outlook_snippets",
            "--env",
            "local",
            "--link-id",
            "",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_outlook_snippets",
            "--env",
            "local",
            "--concurrency",
            "0",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_outlook_snippets",
            "--env",
            "local",
            "--concurrency",
            "51",
        ])
        .is_err()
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
    assert_eq!(
        ExitCode::from(Outcome::StaleSnippetsFound),
        ExitCode::FAILURE
    );
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[test]
fn confirm_execute_requires_exact_yes_and_shows_sanitized_target() {
    let selection = LinkSelection::Ids(vec![Uuid::now_v7(), Uuid::now_v7()]);
    let concurrency = parse_concurrency("3").expect("three");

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
            &selection,
            concurrency,
        )
        .expect("confirm prompt io");

        assert_eq!(approved, expected, "input={input:?}");
        let prompt = String::from_utf8(diagnostics).expect("utf-8 prompt");
        assert!(prompt.contains("prod"), "{prompt}");
        assert!(
            prompt.contains("macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"),
            "{prompt}"
        );
        assert!(prompt.contains("2 link IDs"), "{prompt}");
        assert!(prompt.contains("concurrency 3"), "{prompt}");
        assert!(prompt.contains("Backfill Outlook snippets"), "{prompt}");
    }

    let mut all_diag = Vec::new();
    let approved = confirm_execute(
        Cursor::new("yes\n"),
        &mut all_diag,
        Environment::Local,
        "127.0.0.1:5432/macrodb",
        &LinkSelection::All,
        Concurrency::ONE,
    )
    .expect("confirm all links");
    assert!(approved);
    let all_prompt = String::from_utf8(all_diag).expect("utf-8 prompt");
    assert!(all_prompt.contains("all Outlook links"), "{all_prompt}");
    assert!(all_prompt.contains("local"), "{all_prompt}");
}

#[test]
fn write_report_renders_single_line_json_and_human_text() {
    let link_id = Uuid::now_v7();
    let report = BackfillReport {
        environment: Environment::Local,
        mode: BackfillMode::DryRun,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: 2,
        fail_on_stale: true,
        total_links: 1,
        succeeded_links: 1,
        failed_links: 0,
        total_pages: 1,
        total_messages_scanned: 3,
        total_stale_snippets: 2,
        total_updated_snippets: 0,
        failures: Vec::new(),
        results: vec![LinkResult {
            link_id,
            status: "ok",
            pages: 1,
            messages_scanned: 3,
            stale_snippets: 2,
            updated_snippets: 0,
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
    assert_eq!(parsed["concurrency"], 2);
    assert_eq!(parsed["fail_on_stale"], true);
    assert_eq!(parsed["total_links"], 1);
    assert_eq!(parsed["total_stale_snippets"], 2);
    assert_eq!(parsed["total_updated_snippets"], 0);
    assert_eq!(parsed["results"][0]["link_id"], link_id.to_string());

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &report).expect("write text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Environment: local"), "{text}");
    assert!(text.contains("Mode: dry-run"), "{text}");
    assert!(text.contains("Concurrency: 2"), "{text}");
    assert!(text.contains("Stale snippets: 2"), "{text}");
    assert!(text.contains("Updated snippets: 0"), "{text}");
    assert!(text.contains(&link_id.to_string()), "{text}");
}
