use std::io::Cursor;
use std::path::Path;
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser as _};
use macro_env::Environment;

use crate::core::{
    FetchBatchSize, FindUsedSfsReport, Outcome, PrefetchBatches, ProgressBatchSize,
    same_environment,
};

use super::*;

#[test]
fn cli_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_cli_invocations() {
    let minimal = Cli::try_parse_from(["find_used_sfs_ids", "--env", "local"])
        .expect("parse minimal invocation");
    assert_eq!(minimal.env, TargetEnv::Local);
    assert!(minimal.sfs_domain.is_none());
    assert!(minimal.message_ids_file.is_none());
    assert!(minimal.used_uuids_file.is_none());
    assert!(minimal.fetch_batch_size.is_none());
    assert!(minimal.progress_batch_size.is_none());
    assert!(minimal.prefetch_batches.is_none());
    assert!(!minimal.overwrite);
    assert!(!minimal.yes);
    assert!(!minimal.json);
    assert!(!minimal.needs_overwrite_confirmation(false));
    assert!(!minimal.needs_overwrite_confirmation(true));
    assert!(minimal.can_confirm_overwrite(false, false, false));

    let full = Cli::try_parse_from([
        "find_used_sfs_ids",
        "--env",
        "dev",
        "--sfs-domain",
        "static-file-service-dev.macro.com",
        "--message-ids-file",
        "custom_messages.txt",
        "--used-uuids-file",
        "custom_used.txt",
        "--fetch-batch-size",
        "2500",
        "--progress-batch-size",
        "5000",
        "--prefetch-batches",
        "8",
        "--overwrite",
        "--yes",
        "--json",
    ])
    .expect("parse full invocation");
    assert_eq!(full.env, TargetEnv::Dev);
    assert_eq!(
        full.sfs_domain.as_deref(),
        Some("static-file-service-dev.macro.com")
    );
    assert_eq!(
        full.message_ids_file.as_deref(),
        Some(Path::new("custom_messages.txt"))
    );
    assert_eq!(
        full.used_uuids_file.as_deref(),
        Some(Path::new("custom_used.txt"))
    );
    assert_eq!(full.fetch_batch_size.map(FetchBatchSize::get), Some(2500));
    assert_eq!(
        full.progress_batch_size.map(ProgressBatchSize::get),
        Some(5000)
    );
    assert_eq!(full.prefetch_batches.map(PrefetchBatches::get), Some(8));
    assert!(full.overwrite);
    assert!(full.yes);
    assert!(full.json);
    assert!(!full.needs_overwrite_confirmation(true));

    let with_alias = Cli::try_parse_from([
        "find_used_sfs_ids",
        "--env",
        "prod",
        "--batch-size",
        "250",
        "--overwrite",
    ])
    .expect("parse --batch-size alias");
    assert_eq!(
        with_alias.progress_batch_size.map(ProgressBatchSize::get),
        Some(250)
    );
    assert!(!with_alias.needs_overwrite_confirmation(false));
    assert!(with_alias.needs_overwrite_confirmation(true));
    assert!(with_alias.can_confirm_overwrite(false, false, false));
    assert!(!with_alias.can_confirm_overwrite(true, false, true));
    assert!(!with_alias.can_confirm_overwrite(true, true, false));
    assert!(with_alias.can_confirm_overwrite(true, true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    for bad_args in [
        vec!["find_used_sfs_ids"],
        vec!["find_used_sfs_ids", "--env", "staging"],
        vec!["find_used_sfs_ids", "--env", "local", "--yes"],
        vec![
            "find_used_sfs_ids",
            "--env",
            "local",
            "--fetch-batch-size",
            "0",
        ],
        vec![
            "find_used_sfs_ids",
            "--env",
            "local",
            "--fetch-batch-size",
            "10001",
        ],
        vec![
            "find_used_sfs_ids",
            "--env",
            "local",
            "--progress-batch-size",
            "0",
        ],
        vec![
            "find_used_sfs_ids",
            "--env",
            "local",
            "--progress-batch-size",
            "100001",
        ],
        vec!["find_used_sfs_ids", "--env", "local", "--batch-size", "0"],
        vec![
            "find_used_sfs_ids",
            "--env",
            "local",
            "--prefetch-batches",
            "0",
        ],
        vec![
            "find_used_sfs_ids",
            "--env",
            "local",
            "--prefetch-batches",
            "65",
        ],
    ] {
        assert!(Cli::try_parse_from(&bad_args).is_err(), "args={bad_args:?}");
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
    assert_eq!(
        ExitCode::from(Outcome::OperationalFailure),
        ExitCode::FAILURE
    );
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[test]
fn confirm_overwrite_requires_exact_yes_and_shows_sanitized_target_details() {
    let target = OverwriteConfirmationTarget {
        environment: Environment::Develop,
        database: "macro-db-dev.abc.example.com:5432/macrodb",
        sfs_domain: "static-file-service-dev.macro.com",
        used_uuids_file: Path::new("used_sfs_uuids.txt"),
        processed_file: Path::new("message_ids.processed"),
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
            confirm_overwrite(Cursor::new(input), &mut diagnostics, &target).expect("confirm io");

        assert_eq!(approved, expected, "input={input:?}");
        let prompt = String::from_utf8(diagnostics).expect("utf-8 prompt");
        assert!(prompt.contains("dev"), "{prompt}");
        assert!(
            prompt.contains("macro-db-dev.abc.example.com:5432/macrodb"),
            "{prompt}"
        );
        assert!(
            prompt.contains("static-file-service-dev.macro.com"),
            "{prompt}"
        );
        assert!(prompt.contains("used_sfs_uuids.txt"), "{prompt}");
        assert!(prompt.contains("message_ids.processed"), "{prompt}");
    }
}

#[test]
fn write_report_renders_single_line_json_and_human_text() {
    let report = FindUsedSfsReport {
        environment: Environment::Local,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        sfs_domain: "localhost:8100".to_owned(),
        message_ids_file: "message_ids.txt".to_owned(),
        used_uuids_file: "used_sfs_uuids.txt".to_owned(),
        processed_file: "message_ids.processed".to_owned(),
        fetch_batch_size: 1000,
        progress_batch_size: 1000,
        prefetch_batches: 2,
        overwrite: false,
        message_ids_from_cache: false,
        total_message_ids: 100,
        previously_processed: 10,
        messages_processed: 90,
        existing_uuids_loaded: 5,
        new_uuids_found: 12,
        total_unique_uuids: 17,
    };

    let mut json_buf = Vec::new();
    write_report(&mut json_buf, true, &report).expect("write json");
    let json_text = String::from_utf8(json_buf).expect("utf-8 json");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).expect("valid json");
    assert_eq!(parsed["environment"], "local");
    assert_eq!(parsed["database"], "127.0.0.1:5432/macrodb");
    assert_eq!(parsed["sfs_domain"], "localhost:8100");
    assert_eq!(parsed["total_message_ids"], 100);
    assert_eq!(parsed["messages_processed"], 90);
    assert_eq!(parsed["new_uuids_found"], 12);
    assert_eq!(parsed["total_unique_uuids"], 17);

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &report).expect("write text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Environment: local"), "{text}");
    assert!(text.contains("Database: 127.0.0.1:5432/macrodb"), "{text}");
    assert!(text.contains("SFS domain: localhost:8100"), "{text}");
    assert!(text.contains("Messages processed: 90"), "{text}");
    assert!(text.contains("Total unique UUIDs: 17"), "{text}");
}
