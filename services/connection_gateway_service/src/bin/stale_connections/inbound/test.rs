use chrono::DateTime;
use clap::{CommandFactory as _, error::ErrorKind};

use crate::core::EntityTypeCount;

use super::*;

#[test]
fn cli_grammar_is_valid_and_enforces_typed_arguments() {
    Cli::command().debug_assert();

    let dry_run =
        Cli::try_parse_from(["stale_connections", "--env", "local"]).expect("local dry-run parses");
    assert_eq!(dry_run.env, TargetEnv::Local);
    assert!(matches!(Environment::from(dry_run.env), Environment::Local));
    assert_eq!(dry_run.table, None);
    assert_eq!(dry_run.timeout_ms.get(), 60_000);
    assert_eq!(dry_run.mode(), Mode::DryRun);
    assert!(!dry_run.needs_confirmation());
    assert!(!dry_run.json);

    let execute_yes = Cli::try_parse_from([
        "stale_connections",
        "--env",
        "dev",
        "--table",
        "connection-gateway-table-dev-f2b369a",
        "--timeout-ms",
        "120000",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("execute with --yes parses");
    assert_eq!(execute_yes.env, TargetEnv::Dev);
    assert!(matches!(
        Environment::from(execute_yes.env),
        Environment::Develop
    ));
    assert_eq!(
        execute_yes.table.as_deref(),
        Some("connection-gateway-table-dev-f2b369a")
    );
    assert_eq!(execute_yes.timeout_ms.get(), 120_000);
    assert_eq!(execute_yes.mode(), Mode::Execute);
    assert!(!execute_yes.needs_confirmation());
    assert!(execute_yes.json);

    let prod_execute = Cli::try_parse_from(["stale_connections", "--env", "prod", "--execute"])
        .expect("prod execute parses");
    assert!(matches!(
        Environment::from(prod_execute.env),
        Environment::Production
    ));
    assert_eq!(prod_execute.mode(), Mode::Execute);
    assert!(prod_execute.needs_confirmation());
    assert!(!prod_execute.can_confirm(false, true));
    assert!(!prod_execute.can_confirm(true, false));
    assert!(prod_execute.can_confirm(true, true));

    for invalid in [
        vec![],
        vec!["connection-gateway-table"],
        vec!["--env", "staging"],
        vec!["--env", "local", "--env", "dev"],
        vec!["--env", "local", "--yes"],
        vec!["--env", "local", "--timeout-ms", "0"],
        vec!["--env", "local", "--timeout-ms", "-1"],
    ] {
        assert!(
            Cli::try_parse_from(std::iter::once("stale_connections").chain(invalid.clone()))
                .is_err(),
            "expected parse error for {invalid:?}"
        );
    }

    let help =
        Cli::try_parse_from(["stale_connections", "--help"]).expect_err("help returns DisplayHelp");
    assert_eq!(help.kind(), ErrorKind::DisplayHelp);
    assert_eq!(help.exit_code(), 0);
}

#[test]
fn confirmation_requires_an_exact_affirmative_line_and_prompts_on_diagnostics() {
    for (input, approved) in [
        ("yes\n", true),
        ("yes\r\n", true),
        ("no\n", false),
        ("y\n", false),
        ("YES\n", false),
        ("\n", false),
        ("yes", false),
        ("", false),
    ] {
        let mut diagnostics = Vec::new();
        let result = confirm_delete(
            input.as_bytes(),
            &mut diagnostics,
            Environment::Production,
            "connection-gateway-table-prod-b7d67f7",
            12,
        )
        .expect("confirm IO succeeds");
        assert_eq!(result, approved, "input={input:?}");

        let prompt = String::from_utf8(diagnostics).expect("UTF-8 prompt");
        assert!(prompt.contains("12 stale connections"));
        assert!(prompt.contains("connection-gateway-table-prod-b7d67f7"));
        assert!(prompt.contains("prod"));
    }
}

#[test]
fn report_renders_human_and_single_line_json_outputs() {
    let report = CleanupReport {
        environment: Environment::Develop,
        table: "connection-gateway-table-dev-f2b369a".to_owned(),
        mode: Mode::Execute,
        timeout_ms: 60_000,
        scanned_at: DateTime::from_timestamp(1_700_000_000, 0).expect("timestamp"),
        total_connections: 10,
        stale_connections: 3,
        skipped_items: 1,
        stale_by_entity_type: vec![
            EntityTypeCount {
                entity_type: "document".to_owned(),
                stale_connections: 2,
            },
            EntityTypeCount {
                entity_type: "user".to_owned(),
                stale_connections: 1,
            },
        ],
        deleted_connections: 2,
        failed_deletions: 1,
    };

    let mut human = Vec::new();
    write_report(&mut human, false, &report).expect("human render");
    let human_text = String::from_utf8(human).expect("UTF-8");
    assert!(human_text.contains("Environment: dev\n"));
    assert!(human_text.contains("Table: connection-gateway-table-dev-f2b369a\n"));
    assert!(human_text.contains("Mode: execute\n"));
    assert!(human_text.contains("Total connections: 10\n"));
    assert!(human_text.contains("Stale connections: 3 (30.0%)\n"));
    assert!(human_text.contains("Skipped malformed items: 1\n"));
    assert!(human_text.contains("Deleted connections: 2\n"));
    assert!(human_text.contains("Failed deletions: 1\n"));
    assert!(human_text.contains("document"));

    let mut json_buf = Vec::new();
    write_report(&mut json_buf, true, &report).expect("json render");
    let json_text = String::from_utf8(json_buf).expect("UTF-8");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);

    let parsed: serde_json::Value = serde_json::from_str(&json_text).expect("valid JSON");
    assert_eq!(parsed["environment"], "dev");
    assert_eq!(parsed["table"], "connection-gateway-table-dev-f2b369a");
    assert_eq!(parsed["mode"], "execute");
    assert_eq!(parsed["timeout_ms"], 60_000);
    assert_eq!(parsed["total_connections"], 10);
    assert_eq!(parsed["stale_connections"], 3);
    assert_eq!(parsed["skipped_items"], 1);
    assert_eq!(parsed["deleted_connections"], 2);
    assert_eq!(parsed["failed_deletions"], 1);
    assert_eq!(parsed["stale_by_entity_type"][0]["entity_type"], "document");
    assert_eq!(parsed["stale_by_entity_type"][0]["stale_connections"], 2);
}

#[test]
fn outcomes_map_to_expected_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
