use super::*;
use clap::CommandFactory as _;

#[test]
fn grammar_requires_one_explicit_deployment_and_positive_limit() {
    Cli::command().debug_assert();

    let dev = Cli::try_parse_from(["backfill_turn_states", "--env", "dev"]).expect("dev preview");
    assert!(matches!(Environment::from(dev.env), Environment::Develop));
    assert_eq!(dev.limit.get(), 100);

    let prod = Cli::try_parse_from(["backfill_turn_states", "--env", "prod", "--limit", "7"])
        .expect("prod preview with explicit limit");
    assert!(matches!(
        Environment::from(prod.env),
        Environment::Production
    ));
    assert_eq!(prod.limit.get(), 7);

    for args in [
        vec![],
        vec!["--env", "local"],
        vec!["--env", "dev", "--env", "prod"],
        vec!["--env", "prod", "--limit", "0"],
        vec!["--env", "dev", "--limit", "-1"],
        vec![
            "--env",
            "dev",
            "--database-url",
            "postgres://example.invalid/db",
        ],
    ] {
        assert!(
            Cli::try_parse_from(std::iter::once("backfill_turn_states").chain(args.clone()))
                .is_err(),
            "{args:?}"
        );
    }
}

#[test]
fn only_execute_selects_writes() {
    for (flags, mode, confirm) in [
        (vec![], Mode::DryRun, false),
        (vec!["--yes"], Mode::DryRun, false),
        (vec!["--execute"], Mode::Execute, true),
        (vec!["--execute", "--yes"], Mode::Execute, false),
    ] {
        let cli = Cli::try_parse_from(
            ["backfill_turn_states", "--env", "prod"]
                .into_iter()
                .chain(flags),
        )
        .expect("valid mode flags");
        assert_eq!(cli.mode(), mode);
        assert_eq!(cli.needs_confirmation(), confirm);
    }
}

#[test]
fn confirmation_requires_a_complete_affirmative_line() {
    for (answer, approved) in [
        ("yes\n", true),
        ("yes\r\n", true),
        ("no\n", false),
        ("\n", false),
        ("yes", false),
        ("", false),
    ] {
        let mut diagnostics = Vec::new();
        assert_eq!(
            confirm(
                answer.as_bytes(),
                &mut diagnostics,
                Environment::Production,
                "db.example.invalid",
                "macrodb",
                NonZeroUsize::new(7).expect("positive limit"),
            ),
            approved,
            "{answer:?}"
        );
        let prompt = String::from_utf8(diagnostics).expect("UTF-8 prompt");
        assert!(prompt.contains("Initialize missing turn projections for up to 7 sessions"));
        assert!(prompt.contains(&Environment::Production.to_string()));
        assert!(prompt.contains("db.example.invalid/macrodb"));
    }
}

#[test]
fn summary_is_one_newline_terminated_document() {
    for (summary, human, json) in [
        (
            Summary::DryRun { pending: 7 },
            "mode=dry-run pending=7\n",
            "{\"mode\":\"dry-run\",\"pending\":7}\n",
        ),
        (
            Summary::Execute {
                examined: 7,
                projected: 5,
            },
            "examined=7 projected=5\n",
            "{\"mode\":\"execute\",\"examined\":7,\"projected\":5}\n",
        ),
    ] {
        let mut output = Vec::new();
        write_summary(&mut output, false, &summary).expect("write text");
        assert_eq!(output, human.as_bytes());
        output.clear();
        write_summary(&mut output, true, &summary).expect("write JSON");
        assert_eq!(output, json.as_bytes());
    }
}

#[test]
fn process_outcomes_map_to_documented_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
