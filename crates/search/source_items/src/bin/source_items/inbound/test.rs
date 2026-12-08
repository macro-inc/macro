use super::*;
use clap::{CommandFactory, error::ErrorKind};

#[test]
fn validates_clap_grammar() {
    Cli::command().debug_assert();
}

#[test]
fn parses_audit_and_backfill_modes_with_independent_approval() {
    let audit =
        Cli::try_parse_from(["source_items", "--env", "dev", "audit"]).expect("valid dev audit");
    assert!(matches!(Environment::from(audit.env), Environment::Develop));
    assert!(!audit.json);
    assert_eq!(audit.operation(), Operation::Audit);
    assert!(!audit.needs_confirmation());

    let audit_json_before =
        Cli::try_parse_from(["source_items", "--env", "prod", "--json", "audit"])
            .expect("valid prod audit with leading --json");
    assert!(matches!(
        Environment::from(audit_json_before.env),
        Environment::Production
    ));
    assert!(audit_json_before.json);
    assert_eq!(audit_json_before.operation(), Operation::Audit);
    assert!(!audit_json_before.needs_confirmation());

    let audit_json_after =
        Cli::try_parse_from(["source_items", "--env", "prod", "audit", "--json"])
            .expect("valid prod audit with trailing --json");
    assert!(audit_json_after.json);

    let preview_default = Cli::try_parse_from(["source_items", "--env", "dev", "backfill"])
        .expect("valid default dry-run backfill");
    assert_eq!(
        preview_default.operation(),
        Operation::Backfill(BackfillMode::DryRun)
    );
    assert!(!preview_default.needs_confirmation());

    let preview_with_yes = Cli::try_parse_from([
        "source_items",
        "--env",
        "dev",
        "backfill",
        "--yes",
        "--json",
    ])
    .expect("valid dry-run backfill with --yes");
    assert!(preview_with_yes.json);
    assert_eq!(
        preview_with_yes.operation(),
        Operation::Backfill(BackfillMode::DryRun)
    );
    assert!(!preview_with_yes.needs_confirmation());

    let explicit_preview =
        Cli::try_parse_from(["source_items", "--env", "prod", "backfill", "--dry-run"])
            .expect("valid explicit dry-run backfill");
    assert_eq!(
        explicit_preview.operation(),
        Operation::Backfill(BackfillMode::DryRun)
    );
    assert!(!explicit_preview.needs_confirmation());

    let interactive_write =
        Cli::try_parse_from(["source_items", "--env", "prod", "backfill", "--execute"])
            .expect("valid interactive backfill");
    assert!(matches!(
        Environment::from(interactive_write.env),
        Environment::Production
    ));
    assert_eq!(
        interactive_write.operation(),
        Operation::Backfill(BackfillMode::Execute)
    );
    assert!(interactive_write.needs_confirmation());

    let approved_write = Cli::try_parse_from([
        "source_items",
        "--env",
        "prod",
        "backfill",
        "--execute",
        "--yes",
    ])
    .expect("valid unattended backfill");
    assert_eq!(
        approved_write.operation(),
        Operation::Backfill(BackfillMode::Execute)
    );
    assert!(!approved_write.needs_confirmation());
}

#[test]
fn rejects_missing_invalid_or_conflicting_arguments_and_supports_help() {
    for (args, kind) in [
        (vec![], ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand),
        (vec!["--env", "dev"], ErrorKind::MissingSubcommand),
        (vec!["audit"], ErrorKind::MissingRequiredArgument),
        (vec!["backfill"], ErrorKind::MissingRequiredArgument),
        (vec!["--env", "local", "audit"], ErrorKind::InvalidValue),
        (
            vec!["--env", "staging", "backfill"],
            ErrorKind::InvalidValue,
        ),
        (
            vec!["--env", "dev", "--env", "prod", "audit"],
            ErrorKind::ArgumentConflict,
        ),
        (
            vec!["--env", "dev", "backfill", "--dry-run", "--execute"],
            ErrorKind::ArgumentConflict,
        ),
        (
            vec!["--env", "dev", "audit", "--execute"],
            ErrorKind::UnknownArgument,
        ),
        (
            vec!["--env", "dev", "audit", "--yes"],
            ErrorKind::UnknownArgument,
        ),
        (vec!["audit", "--env", "dev"], ErrorKind::UnknownArgument),
        (vec!["--help"], ErrorKind::DisplayHelp),
        (vec!["backfill", "--help"], ErrorKind::DisplayHelp),
    ] {
        let error = Cli::try_parse_from(std::iter::once("source_items").chain(args))
            .expect_err("clap displays help or argument error");
        assert_eq!(error.kind(), kind);
    }
}

#[test]
fn dev_confirmation_requires_exact_y_line_and_shows_resolved_target() {
    for (answer, approved) in [
        ("y\n", true),
        ("y\r\n", true),
        ("Y\n", false),
        ("yes\n", false),
        ("prod backfill\n", false),
        ("n\n", false),
        ("\n", false),
        ("", false),
        ("y", false),
    ] {
        let mut stderr = Vec::new();
        assert_eq!(
            confirm(
                answer.as_bytes(),
                &mut stderr,
                Environment::Develop,
                "macro-db-dev.example.us-east-1.rds.amazonaws.com",
                "macrodb",
            ),
            approved,
            "answer={answer:?}"
        );
        let prompt = String::from_utf8(stderr).expect("UTF-8 prompt");
        assert!(prompt.contains("Backfill source_items projection in dev"));
        assert!(prompt.contains("macro-db-dev.example.us-east-1.rds.amazonaws.com/macrodb"));
        assert!(prompt.contains("'y'"));
    }
}

#[test]
fn prod_confirmation_requires_explicit_phrase_and_rejects_short_answers() {
    for (answer, approved) in [
        ("prod backfill\n", true),
        ("prod backfill\r\n", true),
        ("y\n", false),
        ("yes\n", false),
        ("prod\n", false),
        ("prod backfill \n", false),
        ("\n", false),
        ("", false),
        ("prod backfill", false),
    ] {
        let mut stderr = Vec::new();
        assert_eq!(
            confirm(
                answer.as_bytes(),
                &mut stderr,
                Environment::Production,
                "macro-db-prod.example.us-east-1.rds.amazonaws.com",
                "macrodb",
            ),
            approved,
            "answer={answer:?}"
        );
        let prompt = String::from_utf8(stderr).expect("UTF-8 prompt");
        assert!(prompt.contains("Backfill source_items projection in prod"));
        assert!(prompt.contains("macro-db-prod.example.us-east-1.rds.amazonaws.com/macrodb"));
        assert!(prompt.contains("'prod backfill'"));
    }
}

#[test]
fn local_confirmation_fails_closed() {
    let mut stderr = Vec::new();
    assert!(!confirm(
        b"y\n".as_slice(),
        &mut stderr,
        Environment::Local,
        "localhost",
        "macrodb",
    ));
    assert!(stderr.is_empty());
}

#[test]
fn renders_single_json_document_with_newline_and_human_summaries() {
    let audit_exact = Summary::Audit {
        missing_or_wrong: 0,
        extra_or_wrong: 0,
        exact: true,
    };
    let mut stdout = Vec::new();
    write_summary(&mut stdout, true, &audit_exact).expect("audit JSON");
    assert_eq!(
        stdout,
        b"{\"command\":\"audit\",\"missing_or_wrong\":0,\"extra_or_wrong\":0,\"exact\":true}\n"
    );
    assert_eq!(Outcome::from_summary(&audit_exact), Outcome::Success);
    assert!(failure_message(&audit_exact).is_none());

    let audit_drifted = Summary::Audit {
        missing_or_wrong: 3,
        extra_or_wrong: 1,
        exact: false,
    };
    stdout.clear();
    write_summary(&mut stdout, false, &audit_drifted).expect("audit human");
    assert_eq!(stdout, b"missing_or_wrong=3 extra_or_wrong=1\n");
    assert_eq!(Outcome::from_summary(&audit_drifted), Outcome::Failed);
    assert!(failure_message(&audit_drifted).is_some());

    let preview = Summary::Backfill(BackfillSummary::DryRun {
        missing_or_wrong: 5,
        extra_or_wrong: 2,
        exact: false,
    });
    stdout.clear();
    write_summary(&mut stdout, true, &preview).expect("dry-run JSON");
    assert_eq!(
        stdout,
        b"{\"command\":\"backfill\",\"mode\":\"dry-run\",\"missing_or_wrong\":5,\"extra_or_wrong\":2,\"exact\":false}\n"
    );
    stdout.clear();
    write_summary(&mut stdout, false, &preview).expect("dry-run human");
    assert_eq!(
        stdout,
        b"mode=dry-run missing_or_wrong=5 extra_or_wrong=2\n"
    );
    assert_eq!(Outcome::from_summary(&preview), Outcome::Success);
    assert!(failure_message(&preview).is_none());

    let executed_ok = Summary::Backfill(BackfillSummary::Execute {
        items: 42,
        readable: true,
    });
    stdout.clear();
    write_summary(&mut stdout, true, &executed_ok).expect("execute JSON");
    assert_eq!(
        stdout,
        b"{\"command\":\"backfill\",\"mode\":\"execute\",\"items\":42,\"readable\":true}\n"
    );
    stdout.clear();
    write_summary(&mut stdout, false, &executed_ok).expect("execute human");
    assert_eq!(
        stdout,
        b"Backfilled 42 item keys.\nReads may now trust the table. Run the audit before enabling them.\n"
    );
    assert_eq!(Outcome::from_summary(&executed_ok), Outcome::Success);
    assert!(failure_message(&executed_ok).is_none());

    let executed_unreadable = Summary::Backfill(BackfillSummary::Execute {
        items: 42,
        readable: false,
    });
    stdout.clear();
    write_summary(&mut stdout, false, &executed_unreadable).expect("unreadable human");
    assert_eq!(stdout, b"Backfilled 42 item keys.\n");
    assert_eq!(Outcome::from_summary(&executed_unreadable), Outcome::Failed);
    assert!(
        failure_message(&executed_unreadable)
            .is_some_and(|message| message.contains("install the triggers"))
    );
}

#[test]
fn maps_completion_failure_and_refusal_to_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
