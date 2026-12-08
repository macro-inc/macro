use super::*;
use clap::{CommandFactory, error::ErrorKind};

#[test]
fn validates_clap_grammar() {
    Cli::command().debug_assert();
}

#[test]
fn approval_is_independent_of_execution() {
    let preview = Cli::try_parse_from(["backfill_teammate_dms", "--env", "dev", "--json", "--yes"])
        .expect("valid preview");
    assert!(matches!(preview.env.into(), Environment::Develop));
    assert!(preview.json);
    assert_eq!(preview.mode(), Mode::DryRun);
    assert!(!preview.needs_confirmation());

    let write = Cli::try_parse_from(["backfill_teammate_dms", "--env", "prod", "--execute"])
        .expect("valid interactive write");
    assert!(matches!(write.env.into(), Environment::Production));
    assert_eq!(write.mode(), Mode::Execute);
    assert!(write.needs_confirmation());

    let approved = Cli::try_parse_from([
        "backfill_teammate_dms",
        "--env",
        "prod",
        "--execute",
        "--yes",
    ])
    .expect("valid unattended write");
    assert_eq!(approved.mode(), Mode::Execute);
    assert!(!approved.needs_confirmation());
}

#[test]
fn rejects_missing_invalid_or_conflicting_environments_and_supports_help() {
    for (args, kind) in [
        (vec![], ErrorKind::MissingRequiredArgument),
        (vec!["--env", "local"], ErrorKind::InvalidValue),
        (
            vec!["--env", "dev", "--env", "prod"],
            ErrorKind::ArgumentConflict,
        ),
        (vec!["--help"], ErrorKind::DisplayHelp),
    ] {
        let error = Cli::try_parse_from(std::iter::once("backfill_teammate_dms").chain(args))
            .expect_err("clap displays help or the argument error");
        assert_eq!(error.kind(), kind);
    }
}

#[test]
fn confirms_only_an_affirmative_line_and_shows_the_resolved_target() {
    for (answer, approved) in [
        ("yes\n", true),
        ("yes\r\n", true),
        ("no\n", false),
        ("\n", false),
        ("", false),
        ("yes", false),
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
            approved
        );
        let prompt = String::from_utf8(stderr).expect("UTF-8 prompt");
        assert!(prompt.contains("Create missing teammate DMs for all team rosters in prod"));
        assert!(prompt.contains("macro-db-prod.example.us-east-1.rds.amazonaws.com/macrodb"));
    }
}

#[test]
fn renders_one_json_document_with_a_trailing_newline_or_a_human_summary() {
    let summary = Summary {
        mode: Mode::Execute,
        teams_processed: 3,
        pairs_considered: 8,
        created: 5,
        existing: 2,
        failed: 1,
    };

    let mut stdout = Vec::new();
    write_summary(&mut stdout, true, &summary).expect("JSON summary");
    assert_eq!(
        stdout,
        b"{\"mode\":\"execute\",\"teams_processed\":3,\"pairs_considered\":8,\"created\":5,\"existing\":2,\"failed\":1}\n"
    );
    assert_eq!(Outcome::from_summary(&summary), Outcome::Failed);

    stdout.clear();
    let preview = Summary {
        mode: Mode::DryRun,
        created: 0,
        existing: 0,
        failed: 0,
        ..summary
    };
    write_summary(&mut stdout, false, &preview).expect("human summary");
    assert_eq!(
        stdout,
        b"total mode=dry_run teams_processed=3 pairs_considered=8 created=0 existing=0 failed=0\n"
    );
    assert_eq!(Outcome::from_summary(&preview), Outcome::Success);
}

#[test]
fn maps_completion_failure_and_refusal_to_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
