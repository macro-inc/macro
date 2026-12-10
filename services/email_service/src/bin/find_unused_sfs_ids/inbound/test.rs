use std::io::Cursor;
use std::path::Path;
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser as _};
use macro_env::Environment;

use crate::core::{ExtractionConcurrency, FindUnusedSfsReport, Outcome, same_environment};

use super::*;

#[test]
fn cli_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_cli_invocations() {
    let minimal = Cli::try_parse_from(["find_unused_sfs_ids", "--env", "local"])
        .expect("parse minimal invocation");
    assert_eq!(minimal.env, TargetEnv::Local);
    assert!(minimal.used_uuids_file.is_none());
    assert!(minimal.all_mappings_file.is_none());
    assert!(minimal.unused_uuids_file.is_none());
    assert!(minimal.extraction_concurrency.is_none());
    assert!(!minimal.overwrite);
    assert!(!minimal.yes);
    assert!(!minimal.json);
    assert!(!minimal.needs_overwrite_confirmation(false));
    assert!(!minimal.needs_overwrite_confirmation(true));
    assert!(minimal.can_confirm_overwrite(false, false, false));

    let full = Cli::try_parse_from([
        "find_unused_sfs_ids",
        "--env",
        "dev",
        "--used-uuids-file",
        "custom_used.txt",
        "--all-mappings-file",
        "custom_mappings.txt",
        "--unused-uuids-file",
        "custom_unused.txt",
        "--extraction-concurrency",
        "250",
        "--overwrite",
        "--yes",
        "--json",
    ])
    .expect("parse full invocation");
    assert_eq!(full.env, TargetEnv::Dev);
    assert_eq!(
        full.used_uuids_file.as_deref(),
        Some(Path::new("custom_used.txt"))
    );
    assert_eq!(
        full.all_mappings_file.as_deref(),
        Some(Path::new("custom_mappings.txt"))
    );
    assert_eq!(
        full.unused_uuids_file.as_deref(),
        Some(Path::new("custom_unused.txt"))
    );
    assert_eq!(
        full.extraction_concurrency.map(ExtractionConcurrency::get),
        Some(250)
    );
    assert!(full.overwrite);
    assert!(full.yes);
    assert!(full.json);
    assert!(!full.needs_overwrite_confirmation(true));

    let overwrite_only =
        Cli::try_parse_from(["find_unused_sfs_ids", "--env", "prod", "--overwrite"])
            .expect("parse --overwrite");
    assert_eq!(overwrite_only.env, TargetEnv::Prod);
    assert!(!overwrite_only.needs_overwrite_confirmation(false));
    assert!(overwrite_only.needs_overwrite_confirmation(true));
    assert!(overwrite_only.can_confirm_overwrite(false, false, false));
    assert!(!overwrite_only.can_confirm_overwrite(true, false, true));
    assert!(!overwrite_only.can_confirm_overwrite(true, true, false));
    assert!(overwrite_only.can_confirm_overwrite(true, true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    for bad_args in [
        vec!["find_unused_sfs_ids"],
        vec!["find_unused_sfs_ids", "--env", "staging"],
        vec!["find_unused_sfs_ids", "--env", "local", "--yes"],
        vec![
            "find_unused_sfs_ids",
            "--env",
            "local",
            "--extraction-concurrency",
            "0",
        ],
        vec![
            "find_unused_sfs_ids",
            "--env",
            "local",
            "--extraction-concurrency",
            "1001",
        ],
        vec![
            "find_unused_sfs_ids",
            "--env",
            "local",
            "--extraction-concurrency",
            "abc",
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
        database: Some("macro-db-dev.abc.example.com:5432/macrodb"),
        cache_reused: false,
        used_uuids_file: Path::new("used_sfs_uuids.txt"),
        all_mappings_file: Path::new("all_sfs_mappings.txt"),
        unused_uuids_file: Path::new("unused_sfs_uuids.txt"),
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
        assert!(prompt.contains("used_sfs_uuids.txt"), "{prompt}");
        assert!(prompt.contains("all_sfs_mappings.txt"), "{prompt}");
        assert!(prompt.contains("unused_sfs_uuids.txt"), "{prompt}");
    }
}

#[test]
fn write_report_renders_single_line_json_and_human_text() {
    let report = FindUnusedSfsReport {
        environment: Environment::Local,
        database: None,
        used_uuids_file: "used_sfs_uuids.txt".to_owned(),
        all_mappings_file: "all_sfs_mappings.txt".to_owned(),
        unused_uuids_file: "unused_sfs_uuids.txt".to_owned(),
        extraction_concurrency: 100,
        overwrite: false,
        cache_reused: true,
        total_used_uuids: 2,
        total_mapping_uuids: 5,
        unused_uuids: 3,
        unused_percentage: Some(60.0),
    };

    let mut json_buf = Vec::new();
    write_report(&mut json_buf, true, &report).expect("write json");
    let json_text = String::from_utf8(json_buf).expect("utf-8 json");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).expect("valid json");
    assert_eq!(parsed["environment"], "local");
    assert!(parsed["database"].is_null());
    assert_eq!(parsed["cache_reused"], true);
    assert_eq!(parsed["total_used_uuids"], 2);
    assert_eq!(parsed["total_mapping_uuids"], 5);
    assert_eq!(parsed["unused_uuids"], 3);
    assert_eq!(parsed["unused_percentage"], 60.0);

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &report).expect("write text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Environment: local"), "{text}");
    assert!(text.contains("All mappings source: cached file"), "{text}");
    assert!(text.contains("Total used UUIDs: 2"), "{text}");
    assert!(text.contains("Total mapping UUIDs: 5"), "{text}");
    assert!(text.contains("Unused UUIDs: 3"), "{text}");
    assert!(text.contains("Percentage unused: 60.00%"), "{text}");

    let empty_report = FindUnusedSfsReport {
        total_mapping_uuids: 0,
        unused_uuids: 0,
        unused_percentage: None,
        cache_reused: false,
        database: Some("127.0.0.1:5432/macrodb".to_owned()),
        ..report
    };
    let mut empty_text_buf = Vec::new();
    write_report(&mut empty_text_buf, false, &empty_report).expect("write empty text");
    let empty_text = String::from_utf8(empty_text_buf).expect("utf-8 empty text");
    assert!(
        empty_text.contains("Database: 127.0.0.1:5432/macrodb"),
        "{empty_text}"
    );
    assert!(
        empty_text.contains("All mappings source: database"),
        "{empty_text}"
    );
    assert!(
        empty_text.contains("Percentage unused: N/A (no mappings)"),
        "{empty_text}"
    );
}
