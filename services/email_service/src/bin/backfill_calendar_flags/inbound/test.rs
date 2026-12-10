use std::io::Cursor;
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser as _};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;

use crate::core::{
    BackfillMode, BackfillReport, Concurrency, Outcome, UserResult, UserSelection, UserStatus,
    parse_concurrency, same_environment,
};

use super::*;

fn macro_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_owned()).expect("valid macro user id")
}

#[test]
fn cli_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_cli_invocations() {
    let first = macro_id("macro|alice@example.com");
    let second = macro_id("macro|bob@example.com");
    let third = macro_id("macro|carol@example.com");

    let dry_run = Cli::try_parse_from(["backfill_calendar_flags", "--env", "local"])
        .expect("parse bare dry-run");
    assert_eq!(dry_run.env, TargetEnv::Local);
    assert_eq!(dry_run.mode(), BackfillMode::DryRun);
    assert!(!dry_run.needs_confirmation());
    assert!(dry_run.can_confirm(false, false));
    assert!(dry_run.macro_ids.is_empty());
    assert!(!dry_run.all_users);
    assert_eq!(dry_run.concurrency, None);

    let multi = Cli::try_parse_from([
        "backfill_calendar_flags",
        "--env",
        "dev",
        "--macro-id",
        "macro|alice@example.com,macro|bob@example.com",
        "--macro-id",
        "macro|carol@example.com",
        "--concurrency",
        "50",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("parse multi-user execute");
    assert_eq!(multi.env, TargetEnv::Dev);
    assert_eq!(multi.mode(), BackfillMode::Execute);
    assert!(!multi.needs_confirmation());
    assert!(multi.json);
    assert_eq!(multi.macro_ids, vec![first, second, third]);
    assert_eq!(multi.concurrency.map(Concurrency::get), Some(50));

    let all_interactive = Cli::try_parse_from([
        "backfill_calendar_flags",
        "--env",
        "prod",
        "--all-users",
        "--execute",
    ])
    .expect("parse interactive all-users execute");
    assert!(all_interactive.all_users);
    assert!(all_interactive.needs_confirmation());
    assert!(!all_interactive.can_confirm(false, true));
    assert!(!all_interactive.can_confirm(true, false));
    assert!(all_interactive.can_confirm(true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    assert!(Cli::try_parse_from(["backfill_calendar_flags"]).is_err());
    assert!(Cli::try_parse_from(["backfill_calendar_flags", "--env", "staging"]).is_err());
    assert!(Cli::try_parse_from(["backfill_calendar_flags", "--env", "local", "--yes"]).is_err());
    assert!(
        Cli::try_parse_from([
            "backfill_calendar_flags",
            "--env",
            "local",
            "--macro-id",
            "macro|alice@example.com",
            "--all-users",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_calendar_flags",
            "--env",
            "local",
            "--macro-id",
            "not-a-macro-id",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_calendar_flags",
            "--env",
            "local",
            "--macro-id",
            ""
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_calendar_flags",
            "--env",
            "local",
            "--concurrency",
            "0",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_calendar_flags",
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
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[test]
fn confirm_execute_requires_exact_yes_and_never_echoes_macro_ids() {
    let selection = UserSelection::Ids(vec![
        macro_id("macro|alice@example.com"),
        macro_id("macro|bob@example.com"),
    ]);
    let concurrency = parse_concurrency("10").expect("ten");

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
        assert!(prompt.contains("2 macro IDs"), "{prompt}");
        assert!(prompt.contains("concurrency 10"), "{prompt}");
        assert!(prompt.contains("Backfill calendar flags"), "{prompt}");
        assert!(!prompt.contains("alice@example.com"), "{prompt}");
        assert!(!prompt.contains("bob@example.com"), "{prompt}");
    }

    let mut all_diag = Vec::new();
    let approved = confirm_execute(
        Cursor::new("yes\n"),
        &mut all_diag,
        Environment::Local,
        "127.0.0.1:5432/macrodb",
        &UserSelection::All,
        Concurrency::DEFAULT,
    )
    .expect("confirm all users");
    assert!(approved);
    let all_prompt = String::from_utf8(all_diag).expect("utf-8 prompt");
    assert!(all_prompt.contains("all users"), "{all_prompt}");
    assert!(all_prompt.contains("local"), "{all_prompt}");
}

#[test]
fn write_report_renders_single_line_json_and_human_text() {
    let user = macro_id("macro|alice@example.com");
    let report = BackfillReport {
        environment: Environment::Local,
        mode: BackfillMode::DryRun,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: 10,
        total_users: 1,
        succeeded_users: 1,
        no_link_users: 0,
        failed_users: 0,
        total_links: 2,
        total_unflagged_threads: 5,
        total_flagged_threads: 0,
        results: vec![UserResult {
            macro_id: user.clone(),
            status: UserStatus::Ok,
            links_found: 2,
            links_processed: 2,
            unflagged_threads: 5,
            flagged_threads: 0,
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
    assert_eq!(parsed["concurrency"], 10);
    assert_eq!(parsed["total_users"], 1);
    assert_eq!(parsed["total_links"], 2);
    assert_eq!(parsed["total_unflagged_threads"], 5);
    assert_eq!(parsed["total_flagged_threads"], 0);
    assert_eq!(parsed["results"][0]["macro_id"], user.to_string());
    assert_eq!(parsed["results"][0]["status"], "ok");

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &report).expect("write text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Environment: local"), "{text}");
    assert!(text.contains("Mode: dry-run"), "{text}");
    assert!(text.contains("Concurrency: 10"), "{text}");
    assert!(text.contains("Unflagged threads: 5"), "{text}");
    assert!(text.contains("Flagged threads: 0"), "{text}");
    assert!(text.contains(&user.to_string()), "{text}");
}
