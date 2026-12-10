use std::io::Cursor;
use std::process::ExitCode;
use std::time::Duration;

use clap::{CommandFactory as _, Parser as _};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;

use crate::core::{
    BackfillMode, BackfillReport, BackfillScope, BlockNumber, BlockPassConfig, BlockPassReport,
    BlocksPerBatch, Concurrency, Outcome, PassReport, UserPassReport, UserResult, UserStatus,
    parse_blocks_per_batch, parse_concurrency, same_environment,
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

    let dry_run = Cli::try_parse_from(["backfill_attachment_flags", "--env", "local"])
        .expect("parse bare dry-run");
    assert_eq!(dry_run.env, TargetEnv::Local);
    assert_eq!(dry_run.mode(), BackfillMode::DryRun);
    assert!(!dry_run.needs_confirmation());
    assert!(dry_run.can_confirm(false, false));
    assert!(dry_run.macro_ids.is_empty());
    assert!(!dry_run.all_blocks);
    assert_eq!(dry_run.concurrency, None);
    assert_eq!(dry_run.start_block, None);
    assert_eq!(dry_run.end_block, None);
    assert_eq!(dry_run.blocks_per_batch, None);
    assert_eq!(dry_run.pause_ms, None);

    let multi = Cli::try_parse_from([
        "backfill_attachment_flags",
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

    let blocks_interactive = Cli::try_parse_from([
        "backfill_attachment_flags",
        "--env",
        "prod",
        "--all-blocks",
        "--start-block",
        "100",
        "--end-block",
        "500",
        "--blocks-per-batch",
        "2000",
        "--pause-ms",
        "350",
        "--execute",
    ])
    .expect("parse interactive all-blocks execute");
    assert!(blocks_interactive.all_blocks);
    assert_eq!(
        blocks_interactive.start_block.map(BlockNumber::get),
        Some(100)
    );
    assert_eq!(
        blocks_interactive.end_block.map(BlockNumber::get),
        Some(500)
    );
    assert_eq!(
        blocks_interactive.blocks_per_batch.map(BlocksPerBatch::get),
        Some(2_000)
    );
    assert_eq!(blocks_interactive.pause_ms, Some(350));
    assert!(blocks_interactive.needs_confirmation());
    assert!(!blocks_interactive.can_confirm(false, true));
    assert!(!blocks_interactive.can_confirm(true, false));
    assert!(blocks_interactive.can_confirm(true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    let invalid_invocations: &[&[&str]] = &[
        &["backfill_attachment_flags"],
        &["backfill_attachment_flags", "--env", "staging"],
        &["backfill_attachment_flags", "--env", "local", "--yes"],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--macro-id",
            "macro|alice@example.com",
            "--all-blocks",
        ],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--macro-id",
            "macro|alice@example.com",
            "--end-block",
            "100",
        ],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--macro-id",
            "not-a-macro-id",
        ],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--macro-id",
            "",
        ],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--concurrency",
            "0",
        ],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--concurrency",
            "51",
        ],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--blocks-per-batch",
            "0",
        ],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--blocks-per-batch",
            "2001",
        ],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--start-block",
            "9223372036854775808",
        ],
        &[
            "backfill_attachment_flags",
            "--env",
            "local",
            "--end-block",
            "9223372036854775808",
        ],
    ];

    for argv in invalid_invocations {
        assert!(
            Cli::try_parse_from(*argv).is_err(),
            "expected parse error for {argv:?}"
        );
    }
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
    let users_scope = BackfillScope::Users(vec![
        macro_id("macro|alice@example.com"),
        macro_id("macro|bob@example.com"),
    ]);
    let concurrency = parse_concurrency("4").expect("four");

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
            &users_scope,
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
        assert!(prompt.contains("concurrency 4"), "{prompt}");
        assert!(prompt.contains("Backfill attachment flags"), "{prompt}");
        assert!(!prompt.contains("alice@example.com"), "{prompt}");
        assert!(!prompt.contains("bob@example.com"), "{prompt}");
    }

    let blocks_scope = BackfillScope::Blocks(BlockPassConfig {
        start_block: BlockNumber::try_from_i64(100).expect("100"),
        end_block: Some(BlockNumber::try_from_i64(500).expect("500")),
        blocks_per_batch: parse_blocks_per_batch("25").expect("25"),
        pause: Duration::from_millis(150),
    });
    let mut block_diag = Vec::new();
    let approved = confirm_execute(
        Cursor::new("yes\n"),
        &mut block_diag,
        Environment::Local,
        "127.0.0.1:5432/macrodb",
        &blocks_scope,
        Concurrency::DEFAULT,
    )
    .expect("confirm blocks");
    assert!(approved);
    let block_prompt = String::from_utf8(block_diag).expect("utf-8 prompt");
    assert!(
        block_prompt.contains("heap-block pass [100..500]"),
        "{block_prompt}"
    );
    assert!(
        block_prompt.contains("blocks-per-batch 25, pause 150ms, concurrency 1"),
        "{block_prompt}"
    );
    assert!(block_prompt.contains("local"), "{block_prompt}");
}

#[test]
fn write_report_renders_single_line_json_and_human_text_for_both_passes() {
    let user = macro_id("macro|alice@example.com");
    let user_report = BackfillReport {
        environment: Environment::Local,
        mode: BackfillMode::DryRun,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: 1,
        pass: PassReport::Users(UserPassReport {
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
        }),
    };

    let mut json_buf = Vec::new();
    write_report(&mut json_buf, true, &user_report).expect("write user json");
    let json_text = String::from_utf8(json_buf).expect("utf-8 json");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).expect("valid json");
    assert_eq!(parsed["pass"], "users");
    assert_eq!(parsed["mode"], "dry-run");
    assert_eq!(parsed["total_unflagged_threads"], 5);
    assert_eq!(parsed["results"][0]["macro_id"], user.to_string());

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &user_report).expect("write user text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Pass: users"), "{text}");
    assert!(text.contains("Unflagged threads: 5"), "{text}");
    assert!(text.contains(&user.to_string()), "{text}");

    let block_report = BackfillReport {
        environment: Environment::Local,
        mode: BackfillMode::Execute,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: 1,
        pass: PassReport::Blocks(BlockPassReport {
            table_blocks: 500,
            start_block: 0,
            end_block: 200,
            blocks_per_batch: 50,
            pause_ms: 200,
            batches_completed: 2,
            timeout_splits: 1,
            unflagged_thread_updates: 12,
            flagged_thread_updates: 10,
            skipped_locked_updates: 2,
            completed: false,
            reached_table_end: false,
            next_start_block: 100,
            error: Some("backfilling attachment flags in blocks failed".to_owned()),
        }),
    };

    let mut block_json_buf = Vec::new();
    write_report(&mut block_json_buf, true, &block_report).expect("write block json");
    let block_json_text = String::from_utf8(block_json_buf).expect("utf-8 block json");
    assert!(block_json_text.ends_with('\n'));
    assert_eq!(block_json_text.lines().count(), 1);
    let parsed_block: serde_json::Value =
        serde_json::from_str(&block_json_text).expect("valid block json");
    assert_eq!(parsed_block["pass"], "blocks");
    assert_eq!(parsed_block["mode"], "execute");
    assert_eq!(parsed_block["next_start_block"], 100);
    assert_eq!(parsed_block["skipped_locked_updates"], 2);
    assert_eq!(parsed_block["completed"], false);

    let mut block_text_buf = Vec::new();
    write_report(&mut block_text_buf, false, &block_report).expect("write block text");
    let block_text = String::from_utf8(block_text_buf).expect("utf-8 block text");
    assert!(block_text.contains("Pass: blocks"), "{block_text}");
    assert!(block_text.contains("Block range: 0..200"), "{block_text}");
    assert!(block_text.contains("Next start block: 100"), "{block_text}");
    assert!(block_text.contains("Skipped as locked: 2"), "{block_text}");
    assert!(block_text.contains("Error: backfilling"), "{block_text}");
}
