use std::io::Cursor;
use std::process::ExitCode;

use clap::{CommandFactory as _, Parser as _};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;

use crate::core::{
    BackfillMode, BackfillReport, Outcome, UploadConcurrency, UserResult, UserStatus,
    parse_upload_concurrency, same_environment,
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

    let dry_run = Cli::try_parse_from(["backfill_gmail_attachments", "--env", "local"])
        .expect("parse bare dry-run");
    assert_eq!(dry_run.env, TargetEnv::Local);
    assert_eq!(dry_run.mode(), BackfillMode::DryRun);
    assert!(!dry_run.needs_confirmation());
    assert!(dry_run.can_confirm(false, false));
    assert!(dry_run.macro_ids.is_empty());
    assert_eq!(dry_run.upload_concurrency, None);
    assert_eq!(dry_run.dss_url, None);
    assert_eq!(dry_run.fusionauth_base_url, None);

    let execute = Cli::try_parse_from([
        "backfill_gmail_attachments",
        "--env",
        "dev",
        "--macro-id",
        &format!("{alice},{bob}"),
        "--macro-id",
        carol,
        "--dss-url",
        "https://dev-gateway.macro.com/dss",
        "--fusionauth-base-url",
        "https://auth-dev.example.com",
        "--upload-concurrency",
        "100",
        "--execute",
        "--yes",
        "--json",
    ])
    .expect("parse execute");
    assert_eq!(execute.env, TargetEnv::Dev);
    assert_eq!(execute.mode(), BackfillMode::Execute);
    assert!(!execute.needs_confirmation());
    assert!(execute.json);
    assert_eq!(
        execute.macro_ids,
        vec![
            sample_user("alice@example.com"),
            sample_user("bob@example.com"),
            sample_user("carol@example.com"),
        ]
    );
    assert_eq!(
        execute.dss_url.as_deref(),
        Some("https://dev-gateway.macro.com/dss")
    );
    assert_eq!(
        execute.fusionauth_base_url.as_deref(),
        Some("https://auth-dev.example.com")
    );
    assert_eq!(
        execute.upload_concurrency.map(UploadConcurrency::get),
        Some(100)
    );

    let interactive = Cli::try_parse_from([
        "backfill_gmail_attachments",
        "--env",
        "prod",
        "--macro-id",
        alice,
        "--execute",
    ])
    .expect("parse interactive execute");
    assert!(interactive.needs_confirmation());
    assert!(!interactive.can_confirm(false, true));
    assert!(!interactive.can_confirm(true, false));
    assert!(interactive.can_confirm(true, true));
}

#[test]
fn rejects_invalid_cli_arguments() {
    assert!(Cli::try_parse_from(["backfill_gmail_attachments"]).is_err());
    assert!(Cli::try_parse_from(["backfill_gmail_attachments", "--env", "staging"]).is_err());
    assert!(
        Cli::try_parse_from(["backfill_gmail_attachments", "--env", "local", "--yes"]).is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_gmail_attachments",
            "--env",
            "local",
            "--macro-id",
            "not-a-macro-id",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_gmail_attachments",
            "--env",
            "local",
            "--macro-id",
            "",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_gmail_attachments",
            "--env",
            "local",
            "--upload-concurrency",
            "0",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "backfill_gmail_attachments",
            "--env",
            "local",
            "--upload-concurrency",
            "101",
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
fn confirm_execute_requires_exact_yes_shows_sanitized_target_and_never_echoes_emails() {
    let macro_ids = vec![
        sample_user("alice-secret@example.com"),
        sample_user("bob-secret@example.com"),
    ];
    let target = ConfirmationTarget {
        environment: Environment::Production,
        database: "macro-db-prod.example.com:5432/macrodb",
        dss_url: "https://gateway.macro.com/dss",
        fusionauth_base_url: "https://auth.example.com",
        macro_ids: &macro_ids,
        upload_concurrency: parse_upload_concurrency("12").expect("twelve"),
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
            confirm_execute(Cursor::new(input), &mut diagnostics, &target).expect("prompt io");
        assert_eq!(approved, expected, "input={input:?}");
        let prompt = String::from_utf8(diagnostics).expect("utf-8 prompt");
        assert!(prompt.contains("prod"), "{prompt}");
        assert!(
            prompt.contains("macro-db-prod.example.com:5432/macrodb"),
            "{prompt}"
        );
        assert!(prompt.contains("https://gateway.macro.com/dss"), "{prompt}");
        assert!(prompt.contains("https://auth.example.com"), "{prompt}");
        assert!(prompt.contains("2 macro IDs"), "{prompt}");
        assert!(prompt.contains("12"), "{prompt}");
        assert!(!prompt.contains("alice-secret@example.com"), "{prompt}");
        assert!(!prompt.contains("bob-secret@example.com"), "{prompt}");
    }
}

#[test]
fn write_report_renders_single_line_json_and_human_text() {
    let alice = sample_user("alice@example.com");
    let report = BackfillReport {
        environment: Environment::Local,
        mode: BackfillMode::DryRun,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        dss_url: "http://localhost:8086".to_owned(),
        fusionauth_base_url: Some("http://127.0.0.1:9011".to_owned()),
        upload_concurrency: 10,
        total_users: 1,
        succeeded_users: 1,
        users_without_attachments: 0,
        failed_users: 0,
        total_pending_attachments: 3,
        total_uploaded_attachments: 0,
        total_skipped_attachments: 0,
        total_failed_attachments: 0,
        results: vec![UserResult {
            macro_id: alice.clone(),
            status: UserStatus::Planned,
            pending_attachments: 3,
            uploaded_attachments: 0,
            skipped_attachments: 0,
            failed_attachments: 0,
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
    assert_eq!(parsed["dss_url"], "http://localhost:8086");
    assert_eq!(parsed["upload_concurrency"], 10);
    assert_eq!(parsed["total_pending_attachments"], 3);
    assert_eq!(parsed["results"][0]["macro_id"], alice.as_ref());
    assert_eq!(parsed["results"][0]["status"], "planned");

    let mut text_buf = Vec::new();
    write_report(&mut text_buf, false, &report).expect("write text");
    let text = String::from_utf8(text_buf).expect("utf-8 text");
    assert!(text.contains("Environment: local"), "{text}");
    assert!(text.contains("Mode: dry-run"), "{text}");
    assert!(text.contains("DSS URL: http://localhost:8086"), "{text}");
    assert!(
        text.contains("FusionAuth URL: http://127.0.0.1:9011"),
        "{text}"
    );
    assert!(text.contains("Pending attachments: 3"), "{text}");
    assert!(text.contains(alice.as_ref()), "{text}");
}
