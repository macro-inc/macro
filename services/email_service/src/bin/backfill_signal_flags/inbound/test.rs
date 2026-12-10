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

fn sample_user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).expect("valid macro user id")
}

#[test]
fn cli_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_cli_invocations() {
    let alice = "macro|alice@example.com";
    let bob = "macro|bob@example.com";
    let carol = "macro|carol@example.com";

    let dry_run = Cli::try_parse_from(["backfill_signal_flags", "--env", "local"])
        .expect("parse bare dry-run");
    assert_eq!(dry_run.env, TargetEnv::Local);
    assert_eq!(dry_run.mode(), BackfillMode::Verify);
    assert!(!dry_run.fail_on_stale);
    assert!(!dry_run.needs_confirmation());
    assert!(dry_run.can_confirm(false, false));
    assert!(dry_run.macro_ids.is_empty());
    assert!(!dry_run.all_users);
    assert_eq!(dry_run.concurrency, None);

    let verify = Cli::try_parse_from(["backfill_signal_flags", "--env", "dev", "--fail-on-stale"])
        .expect("parse fail-on-stale dry-run");
    assert_eq!(verify.mode(), BackfillMode::Verify);
    assert!(verify.fail_on_stale);

    let multi = Cli::try_parse_from([
        "backfill_signal_flags",
        "--env",
        "dev",
        "--macro-id",
        &format!("{alice},{bob}"),
        "--macro-id",
        carol,
        "--concurrency",
        "50",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("parse multi-user execute");
    assert_eq!(multi.env, TargetEnv::Dev);
    assert_eq!(multi.mode(), BackfillMode::SetTrueOnly);
    assert!(!multi.needs_confirmation());
    assert!(multi.json);
    assert_eq!(
        multi.macro_ids,
        vec![
            sample_user("alice@example.com"),
            sample_user("bob@example.com"),
            sample_user("carol@example.com"),
        ]
    );
    assert_eq!(multi.concurrency.map(Concurrency::get), Some(50));

    let recompute = Cli::try_parse_from([
        "backfill_signal_flags",
        "--env",
        "prod",
        "--all-users",
        "--execute",
        "--full-recompute",
    ])
    .expect("parse interactive all-users full-recompute");
    assert!(recompute.all_users);
    assert_eq!(recompute.mode(), BackfillMode::FullRecompute);
    assert!(recompute.needs_confirmation());
    assert!(!recompute.can_confirm(false, true));
    assert!(!recompute.can_confirm(true, false));
    assert!(recompute.can_confirm(true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    let alice = "macro|alice@example.com";

    assert!(Cli::try_parse_from(["backfill_signal_flags"]).is_err());
    assert!(Cli::try_parse_from(["backfill_signal_flags", "--env", "staging"]).is_err());
    assert!(Cli::try_parse_from(["backfill_signal_flags", "--env", "local", "--yes"]).is_err());
    assert!(
        Cli::try_parse_from([
            "backfill_signal_flags",
            "--env",
            "local",
            "--full-recompute",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_signal_flags",
            "--env",
            "local",
            "--execute",
            "--fail-on-stale",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_signal_flags",
            "--env",
            "local",
            "--macro-id",
            alice,
            "--all-users",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_signal_flags",
            "--env",
            "local",
            "--macro-id",
            "not-a-macro-id",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from(["backfill_signal_flags", "--env", "local", "--macro-id", ""]).is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_signal_flags",
            "--env",
            "local",
            "--concurrency",
            "0",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_signal_flags",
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
        ExitCode::from(Outcome::DiscrepanciesFound),
        ExitCode::FAILURE
    );
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[test]
fn confirm_execute_requires_exact_yes_shows_sanitized_target_and_never_echoes_emails() {
    let selection = UserSelection::Ids(vec![
        sample_user("alice@example.com"),
        sample_user("bob@example.com"),
    ]);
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
            BackfillMode::SetTrueOnly,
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
        assert!(prompt.contains("set-true-only"), "{prompt}");
        assert!(prompt.contains("2 macro IDs"), "{prompt}");
        assert!(prompt.contains("concurrency 3"), "{prompt}");
        assert!(prompt.contains("Backfill signal flags"), "{prompt}");
        assert!(!prompt.contains("alice@example.com"), "{prompt}");
        assert!(!prompt.contains("bob@example.com"), "{prompt}");
    }

    let mut recompute_diag = Vec::new();
    let approved = confirm_execute(
        Cursor::new("yes\n"),
        &mut recompute_diag,
        Environment::Local,
        "127.0.0.1:5432/macrodb",
        BackfillMode::FullRecompute,
        &UserSelection::All,
        Concurrency::ONE,
    )
    .expect("confirm all users full-recompute");
    assert!(approved);
    let recompute_prompt = String::from_utf8(recompute_diag).expect("utf-8 prompt");
    assert!(recompute_prompt.contains("all users"), "{recompute_prompt}");
    assert!(
        recompute_prompt.contains("full-recompute"),
        "{recompute_prompt}"
    );
    assert!(recompute_prompt.contains("local"), "{recompute_prompt}");
}

#[test]
fn write_report_renders_single_line_json_and_human_text() {
    let alice = sample_user("alice@example.com");
    let report = BackfillReport {
        environment: Environment::Local,
        mode: BackfillMode::Verify,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: 2,
        fail_on_stale: true,
        total_users: 1,
        succeeded_users: 1,
        users_without_links: 0,
        failed_users: 0,
        total_links: 2,
        total_mismatched_threads: 5,
        total_cleared_threads: 0,
        total_flagged_threads: 0,
        results: vec![UserResult {
            macro_id: alice.clone(),
            status: UserStatus::Ok,
            links_processed: 2,
            mismatched_threads: 5,
            cleared_threads: 0,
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
    assert_eq!(parsed["mode"], "verify");
    assert_eq!(parsed["concurrency"], 2);
    assert_eq!(parsed["fail_on_stale"], true);
    assert_eq!(parsed["total_users"], 1);
    assert_eq!(parsed["total_links"], 2);
    assert_eq!(parsed["total_mismatched_threads"], 5);
    assert_eq!(parsed["total_cleared_threads"], 0);
    assert_eq!(parsed["total_flagged_threads"], 0);
    assert_eq!(parsed["results"][0]["macro_id"], alice.as_ref());
    assert_eq!(parsed["results"][0]["status"], "ok");

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &report).expect("write text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Environment: local"), "{text}");
    assert!(text.contains("Mode: verify"), "{text}");
    assert!(text.contains("Concurrency: 2"), "{text}");
    assert!(text.contains("Mismatched threads: 5"), "{text}");
    assert!(text.contains("Cleared threads: 0"), "{text}");
    assert!(text.contains("Flagged threads: 0"), "{text}");
    assert!(text.contains(alice.as_ref()), "{text}");
}
