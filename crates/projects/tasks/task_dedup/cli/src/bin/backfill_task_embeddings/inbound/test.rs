use clap::CommandFactory as _;

use std::process::ExitCode;

use super::*;
use crate::operator_inbound::Outcome;

#[test]
fn clap_requires_an_explicit_target_and_execute_is_opt_in() {
    Cli::command().debug_assert();
    for env in ["local", "dev", "prod"] {
        let cli = Cli::try_parse_from(["backfill", "--env", env, "--force", "--limit", "5"])
            .expect("preview");
        assert_eq!(cli.mode(), Mode::DryRun);
        assert!(cli.selection().force);
        assert_eq!(cli.selection().limit, Some(5));
    }

    let execute = Cli::try_parse_from(["backfill", "--env", "prod", "--execute", "--yes"])
        .expect("approved execution");
    assert_eq!(execute.mode(), Mode::Execute);
    assert!(execute.yes);

    let clear = Cli::try_parse_from(["backfill", "--env", "dev", "--execute", "--clear"])
        .expect("clear with interactive approval");
    assert_eq!(clear.mode(), Mode::Clear);
    assert!(!clear.yes);
}

#[test]
fn clap_rejects_ambiguous_or_invalid_writes() {
    for args in [
        &["backfill"][..],
        &["backfill", "prod"],
        &["backfill", "--env", "production"],
        &["backfill", "--env", "prod", "--clear"],
        &["backfill", "--env", "prod", "--yes"],
        &["backfill", "--env", "prod", "--execute", "--dry-run"],
        &[
            "backfill",
            "--env",
            "prod",
            "--execute",
            "--clear",
            "--force",
        ],
        &[
            "backfill",
            "--env",
            "prod",
            "--execute",
            "--clear",
            "--limit",
            "1",
        ],
        &["backfill", "--env", "prod", "--limit=-1"],
        &["backfill", "--env", "prod", "--concurrency", "0"],
    ] {
        assert!(Cli::try_parse_from(args).is_err(), "{args:?}");
    }
}

#[test]
fn json_stdout_contains_only_the_report_and_stderr_contains_the_prompt() {
    let mut stderr = Vec::new();
    assert!(confirm(
        &b"prod backfill task embeddings\n"[..],
        &mut stderr,
        macro_env::Environment::Production,
        "db",
        "macrodb",
        "backfill task embeddings",
    ));

    for (report, expected) in [
        (
            Report::DryRun { selected: 3 },
            serde_json::json!({"mode": "dry_run", "selected": 3}),
        ),
        (
            Report::Execute {
                selected: 3,
                succeeded: 2,
                failed: 1,
            },
            serde_json::json!({"mode": "execute", "selected": 3, "succeeded": 2, "failed": 1}),
        ),
        (Report::Clear, serde_json::json!({"mode": "clear"})),
    ] {
        let mut stdout = Vec::new();
        write_report(&mut stdout, true, &report).expect("JSON report");
        assert!(stdout.ends_with(b"\n"));
        assert_eq!(stdout.split(|byte| *byte == b'\n').count(), 2);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&stdout).expect("one JSON document"),
            expected
        );
    }
    let diagnostics = String::from_utf8(stderr).expect("UTF-8 prompt");
    assert!(diagnostics.contains("prod PostgreSQL db/macrodb"));
    assert!(diagnostics.contains("Type 'prod backfill task embeddings'"));
    assert!(!diagnostics.contains("selected"));
}

#[test]
fn approval_requires_stdin_and_stderr_terminals_or_yes() {
    assert!(can_confirm(false, true, true));
    assert!(!can_confirm(false, true, false));
    assert!(!can_confirm(false, false, true));
    assert!(!can_confirm(false, false, false));
    assert!(can_confirm(true, false, false));
}

#[test]
fn confirmation_requires_a_complete_matching_line() {
    for (reply, accepted) in [
        ("prod clear all task embeddings\n", true),
        ("prod clear all task embeddings\r\n", true),
        ("prod clear all task embeddings", false),
        ("dev clear all task embeddings\n", false),
        ("prod backfill task embeddings\n", false),
        ("no\n", false),
        ("", false),
    ] {
        let mut stderr = Vec::new();
        assert_eq!(
            confirm(
                reply.as_bytes(),
                &mut stderr,
                Environment::Production,
                "db",
                "macrodb",
                "clear all task embeddings",
            ),
            accepted
        );
        let diagnostics = String::from_utf8(stderr).expect("UTF-8 prompt");
        assert!(diagnostics.contains("clear all task embeddings on prod PostgreSQL db/macrodb"));
    }

    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
