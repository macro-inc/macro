use std::io::Cursor;
use std::path::Path;
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser as _};
use macro_env::Environment;

use crate::core::{CleanupReport, Mode, Outcome, same_environment};

use super::*;

#[test]
fn cli_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_cli_invocations() {
    let dry_run = Cli::try_parse_from(["cleanup_unused_sfs", "--env", "local"])
        .expect("parse minimal dry-run");
    assert_eq!(dry_run.env, TargetEnv::Local);
    assert_eq!(dry_run.mode(), Mode::DryRun);
    assert!(!dry_run.needs_confirmation());
    assert!(dry_run.can_confirm(false, false));
    assert!(dry_run.uuids_file.is_none());
    assert!(dry_run.batch_size.is_none());
    assert!(dry_run.concurrency.is_none());

    let full = Cli::try_parse_from([
        "cleanup_unused_sfs",
        "--env",
        "dev",
        "--uuids-file",
        "/tmp/unused.txt",
        "--sfs-url",
        "https://static-file-service-dev.macro.com",
        "--destination-url-prefix",
        "https://static-file-service-dev.macro.com/file/",
        "--batch-size",
        "100",
        "--concurrency",
        "8",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("parse full execute");
    assert_eq!(full.env, TargetEnv::Dev);
    assert_eq!(full.mode(), Mode::Execute);
    assert!(!full.needs_confirmation());
    assert!(full.json);
    assert_eq!(
        full.uuids_file.as_deref(),
        Some(Path::new("/tmp/unused.txt"))
    );
    assert_eq!(full.batch_size.map(BatchSize::get), Some(100));
    assert_eq!(full.concurrency.map(NonZeroUsize::get), Some(8));

    let interactive = Cli::try_parse_from(["cleanup_unused_sfs", "--env", "prod", "--execute"])
        .expect("parse interactive execute");
    assert!(interactive.needs_confirmation());
    assert!(!interactive.can_confirm(false, true));
    assert!(!interactive.can_confirm(true, false));
    assert!(interactive.can_confirm(true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    assert!(Cli::try_parse_from(["cleanup_unused_sfs"]).is_err());
    assert!(Cli::try_parse_from(["cleanup_unused_sfs", "--env", "staging"]).is_err());
    assert!(Cli::try_parse_from(["cleanup_unused_sfs", "--env", "local", "--yes"]).is_err());
    assert!(
        Cli::try_parse_from(["cleanup_unused_sfs", "--env", "local", "--batch-size", "0"]).is_err()
    );
    assert!(
        Cli::try_parse_from([
            "cleanup_unused_sfs",
            "--env",
            "local",
            "--batch-size",
            "101"
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from(["cleanup_unused_sfs", "--env", "local", "--concurrency", "0"])
            .is_err()
    );
    assert!(
        Cli::try_parse_from(["cleanup_unused_sfs", "--env", "local", "--uuids-file", ""]).is_err()
    );
    assert!(
        Cli::try_parse_from([
            "cleanup_unused_sfs",
            "--env",
            "local",
            "--uuids-file",
            "bad\0path"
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
fn confirm_execute_requires_exact_yes_and_shows_all_sanitized_target_details() {
    let target = ConfirmationTarget {
        environment: Environment::Production,
        database: "macro-db-prod.abc.example.com:5432/macrodb",
        sfs_url: "https://static-file-service.macro.com",
        destination_url_prefix: "https://static-file-service.macro.com/file/",
        uuids_file: "/tmp/unused_sfs_uuids.txt",
        uuid_count: 42,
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
        assert!(prompt.contains("prod"), "{prompt}");
        assert!(
            prompt.contains("macro-db-prod.abc.example.com:5432/macrodb"),
            "{prompt}"
        );
        assert!(
            prompt.contains("https://static-file-service.macro.com"),
            "{prompt}"
        );
        assert!(
            prompt.contains("https://static-file-service.macro.com/file/"),
            "{prompt}"
        );
        assert!(prompt.contains("/tmp/unused_sfs_uuids.txt"), "{prompt}");
        assert!(prompt.contains("42 UUIDs"), "{prompt}");
    }
}

#[test]
fn write_report_renders_single_line_json_and_human_text() {
    let report = CleanupReport {
        environment: Environment::Local,
        mode: Mode::DryRun,
        database: Some("127.0.0.1:5432/macrodb".to_owned()),
        sfs_url: "http://localhost:8100".to_owned(),
        destination_url_prefix: "http://localhost:8100/file/".to_owned(),
        uuids_file: "/tmp/uuids.txt".to_owned(),
        batch_size: 50,
        concurrency: 5,
        total_uuids: 3,
        processed: 0,
        sfs_deleted: 0,
        sfs_already_deleted: 0,
        sfs_failed: 0,
        db_deleted: 0,
        db_failed: 0,
        read_errors: 0,
    };

    let mut json_buf = Vec::new();
    write_report(&mut json_buf, true, &report).expect("write json");
    let json_text = String::from_utf8(json_buf).expect("utf-8 json");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).expect("valid json");
    assert_eq!(parsed["environment"], "local");
    assert_eq!(parsed["mode"], "dry-run");
    assert_eq!(parsed["total_uuids"], 3);
    assert_eq!(parsed["sfs_url"], "http://localhost:8100");
    assert_eq!(
        parsed["destination_url_prefix"],
        "http://localhost:8100/file/"
    );

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &report).expect("write text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Environment: local"), "{text}");
    assert!(text.contains("Mode: dry-run"), "{text}");
    assert!(text.contains("Database: 127.0.0.1:5432/macrodb"), "{text}");
    assert!(text.contains("Total UUIDs: 3"), "{text}");
}
