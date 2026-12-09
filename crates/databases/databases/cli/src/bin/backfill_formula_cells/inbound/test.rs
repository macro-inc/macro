use super::*;
use clap::{CommandFactory, error::ErrorKind};

#[test]
fn validates_clap_grammar() {
    Cli::command().debug_assert();
}

#[test]
fn approval_is_independent_of_execution() {
    let preview =
        Cli::try_parse_from(["backfill_formula_cells", "--env", "dev", "--json", "--yes"])
            .expect("valid preview");
    assert!(matches!(preview.env.into(), Environment::Develop));
    assert!(preview.json);
    assert_eq!(preview.mode(), Mode::DryRun);
    assert!(!preview.needs_confirmation());

    let explicit_preview =
        Cli::try_parse_from(["backfill_formula_cells", "--env", "dev", "--dry-run"])
            .expect("valid explicit preview");
    assert_eq!(explicit_preview.mode(), Mode::DryRun);

    let write = Cli::try_parse_from(["backfill_formula_cells", "--env", "prod", "--execute"])
        .expect("valid interactive write");
    assert!(matches!(write.env.into(), Environment::Production));
    assert_eq!(write.mode(), Mode::Execute);
    assert!(write.needs_confirmation());

    let approved = Cli::try_parse_from([
        "backfill_formula_cells",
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
        (
            vec!["--env", "dev", "--dry-run", "--execute"],
            ErrorKind::ArgumentConflict,
        ),
        (vec!["--help"], ErrorKind::DisplayHelp),
    ] {
        let error = Cli::try_parse_from(std::iter::once("backfill_formula_cells").chain(args))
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
        assert!(prompt.contains("Backfill stored formula cells in prod"));
        assert!(prompt.contains("macro-db-prod.example.us-east-1.rds.amazonaws.com/macrodb"));
    }
}

#[test]
fn renders_one_json_document_with_a_trailing_newline_or_a_human_summary() {
    let execute = Summary::Execute {
        table_count: 3,
        changed: 1,
        unchanged: 1,
        failed: 1,
    };
    let mut stdout = Vec::new();
    write_summary(&mut stdout, true, &execute).expect("JSON execution summary");
    assert_eq!(
        stdout,
        b"{\"mode\":\"execute\",\"table_count\":3,\"changed\":1,\"unchanged\":1,\"failed\":1}\n"
    );
    assert_eq!(Outcome::from_summary(&execute), Outcome::Failed);

    let preview = Summary::DryRun {
        tables: vec![FormulaTable {
            database_id: "00000000-0000-0000-0000-000000000001"
                .parse()
                .expect("database id"),
            table_id: "00000000-0000-0000-0000-000000000002"
                .parse()
                .expect("table id"),
        }],
    };
    stdout.clear();
    write_summary(&mut stdout, true, &preview).expect("JSON preview summary");
    assert_eq!(
        stdout,
        b"{\"mode\":\"dry-run\",\"tables\":[{\"database_id\":\"00000000-0000-0000-0000-000000000001\",\"table_id\":\"00000000-0000-0000-0000-000000000002\"}]}\n"
    );

    stdout.clear();
    write_summary(&mut stdout, false, &preview).expect("human preview summary");
    assert_eq!(
        stdout,
        b"tables with a formula column: 1\ndatabase=00000000-0000-0000-0000-000000000001 table=00000000-0000-0000-0000-000000000002\n"
    );
    assert_eq!(Outcome::from_summary(&preview), Outcome::Success);
}

#[test]
fn maps_completion_failure_and_refusal_to_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
