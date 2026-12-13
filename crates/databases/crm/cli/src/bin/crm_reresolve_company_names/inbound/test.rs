use std::{collections::BTreeMap, io::Cursor, path::PathBuf};

use clap::{CommandFactory as _, Parser as _, error::ErrorKind};
use uuid::Uuid;

use super::*;
use crate::core::{ChangeKind, MaskedChange};

#[test]
fn cli_definition_is_valid() {
    Cli::command().debug_assert();
}

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(
        ["crm_reresolve_company_names"]
            .into_iter()
            .chain(args.iter().copied()),
    )
}

#[test]
fn a_dry_run_is_the_default_and_needs_one_plan_file() {
    let cli = parse(&["--env", "prod", "--plan", "/tmp/plan.jsonl"]).expect("dry run");
    assert_eq!(cli.mode(), Mode::DryRun);
    assert_eq!(cli.env, Deployment::Prod);
    assert!(!cli.needs_confirmation());
    assert_eq!(cli.refusal(), None);
    assert_eq!(
        (cli.batch_size, cli.concurrency, cli.rate, cli.sample),
        (200, 8, 5, 50)
    );

    let two = parse(&["--env", "dev", "--plan", "/tmp/a", "--plan", "/tmp/b"]).expect("parses");
    assert!(two.refusal().is_some());

    let missing = parse(&["--env", "dev"]).expect_err("needs --plan");
    assert_eq!(missing.kind(), ErrorKind::MissingRequiredArgument);
}

#[test]
fn execute_takes_plan_files_and_asks_unless_yes() {
    let cli = parse(&[
        "--env",
        "prod",
        "--execute",
        "--plan",
        "/tmp/a",
        "--plan",
        "/tmp/b",
    ])
    .expect("execute");
    assert_eq!(cli.mode(), Mode::Execute);
    assert!(cli.needs_confirmation());
    assert_eq!(cli.refusal(), None);
    assert_eq!(
        cli.plans,
        vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]
    );

    let unattended =
        parse(&["--env", "prod", "--execute", "--yes", "--plan", "/tmp/a"]).expect("yes");
    assert!(!unattended.needs_confirmation());
}

#[test]
fn fetch_options_and_yes_are_refused_where_they_do_nothing() {
    for args in [
        &["--env", "dev", "--yes", "--plan", "/tmp/a"][..],
        &[
            "--env",
            "dev",
            "--execute",
            "--rate",
            "9",
            "--plan",
            "/tmp/a",
        ],
        &[
            "--env",
            "dev",
            "--execute",
            "--after",
            "00000000-0000-0000-0000-000000000001",
            "--plan",
            "/tmp/a",
        ],
        &[
            "--env",
            "dev",
            "--execute",
            "--max-batches",
            "1",
            "--plan",
            "/tmp/a",
        ],
        &[
            "--env",
            "dev",
            "--execute",
            "--concurrency",
            "2",
            "--plan",
            "/tmp/a",
        ],
        &[
            "--env",
            "dev",
            "--execute",
            "--sample",
            "2",
            "--plan",
            "/tmp/a",
        ],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}

#[test]
fn rates_and_sizes_stay_in_bounds() {
    for args in [
        &["--env", "dev", "--plan", "/tmp/a", "--rate", "0"][..],
        &["--env", "dev", "--plan", "/tmp/a", "--rate", "51"],
        &["--env", "dev", "--plan", "/tmp/a", "--concurrency", "0"],
        &["--env", "dev", "--plan", "/tmp/a", "--concurrency", "33"],
        &["--env", "dev", "--plan", "/tmp/a", "--batch-size", "0"],
        &["--env", "dev", "--plan", "/tmp/a", "--batch-size", "1001"],
        &["--env", "dev", "--plan", "/tmp/a", "--max-batches", "0"],
        &["--env", "dev", "--plan", "/tmp/a", "--tunnel-port", "0"],
        &["--env", "staging", "--plan", "/tmp/a"],
    ] {
        assert!(parse(args).is_err(), "{args:?}");
    }
}

#[test]
fn confirmation_needs_an_exact_yes_and_names_the_target() {
    let mut prompt = Vec::new();
    assert!(confirm(
        Cursor::new("yes\n"),
        &mut prompt,
        3,
        2,
        "db.example.com",
        Some("127.0.0.1:15432"),
    ));
    let prompt = String::from_utf8(prompt).unwrap_or_default();
    assert!(
        prompt.contains(
            "Rename 3 and clear 2 company names in db.example.com through 127.0.0.1:15432"
        )
    );

    for answer in ["y\n", "YES\n", "yes please\n", ""] {
        assert!(
            !confirm(
                Cursor::new(answer),
                Vec::new(),
                3,
                2,
                "db.example.com",
                None
            ),
            "{answer:?}"
        );
    }
}

fn dry_run_summary() -> DryRunSummary {
    DryRunSummary {
        batches: 2,
        selected: 6,
        fetch_failed: 1,
        no_name: 1,
        unchanged: 1,
        would_change: 2,
        would_clear: 1,
        would_clear_after_fetch_failed: 0,
        kinds: BTreeMap::from([(ChangeKind::LeadingTextCut, 2)]),
        sample: vec![
            MaskedChange {
                old: "Welcome to Xxxx".to_owned(),
                new: Some("Xxxx".to_owned()),
                kind: ChangeKind::LeadingTextCut,
            },
            MaskedChange {
                old: "Xx of /".to_owned(),
                new: None,
                kind: ChangeKind::Cleared,
            },
        ],
        complete: false,
        next_after: Some(Uuid::from_u128(7)),
    }
}

#[test]
fn reports_print_counts_and_masked_shapes() {
    let mut text = Vec::new();
    write_report(&mut text, false, &Report::DryRun(&dry_run_summary())).expect("text");
    assert_eq!(
        String::from_utf8(text).unwrap_or_default(),
        "mode=dry-run batches=2 selected=6 fetch_failed=1 no_name=1 unchanged=1 would_change=2 would_clear=1 would_clear_after_fetch_failed=0 complete=false\n  \
         leading_text_cut: 2\n  sample (leading_text_cut): Welcome to Xxxx -> Xxxx\n  \
         sample (cleared): Xx of / -> (cleared)\n\
         resume with --after 00000000-0000-0000-0000-000000000007 and a new --plan file\n"
    );

    let mut json = Vec::new();
    write_report(&mut json, true, &Report::DryRun(&dry_run_summary())).expect("json");
    let value: serde_json::Value = serde_json::from_slice(&json).expect("one document");
    assert_eq!(value["mode"], "dry-run");
    assert_eq!(value["wouldChange"], 2);
    assert_eq!(value["wouldClear"], 1);
    assert_eq!(value["sample"][1]["new"], serde_json::Value::Null);
    assert_eq!(value["kinds"]["leading_text_cut"], 2);
    assert_eq!(value["nextAfter"], "00000000-0000-0000-0000-000000000007");

    let mut applied = Vec::new();
    let summary = ApplySummary {
        planned: 4,
        renamed: 2,
        cleared: 1,
        skipped: 1,
        batches: 1,
        complete: true,
    };
    write_report(&mut applied, false, &Report::Execute(&summary)).expect("text");
    assert_eq!(
        String::from_utf8(applied).unwrap_or_default(),
        "mode=execute batches=1 planned=4 renamed=2 cleared=1 skipped=1 complete=true\n"
    );
}
