use super::*;
use clap::{CommandFactory, error::ErrorKind};

const NAME: &str = "recheck_outlook_unlisted_mail";
const LINK: &str = "00000000-0000-0000-0000-000000000001";
const OTHER_LINK: &str = "00000000-0000-0000-0000-000000000002";

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(std::iter::once(NAME).chain(args.iter().copied()))
}

#[test]
fn validates_clap_grammar() {
    Cli::command().debug_assert();
}

#[test]
fn counts_unless_told_to_execute_and_confirms_unattended_runs_only_with_yes() {
    let preview = parse(&["--env", "dev", "--all-links", "--json"]).expect("valid preview");
    assert!(matches!(preview.env.into(), Environment::Develop));
    assert_eq!(preview.mode(), RecheckMode::Verify);
    assert!(!preview.needs_confirmation());
    assert_eq!(preview.requested_links(), None);
    assert_eq!((preview.concurrency, preview.batch_size), (1, 200));

    let run = parse(&["--env", "prod", "--link-id", LINK, "--execute"]).expect("valid run");
    assert!(matches!(run.env.into(), Environment::Production));
    assert_eq!(run.mode(), RecheckMode::Apply);
    assert!(run.needs_confirmation());
    assert_eq!(run.requested_links(), Some(vec![LINK.parse().unwrap()]));

    let approved = parse(&[
        "--env",
        "local",
        "--link-id",
        &format!("{LINK},{OTHER_LINK}"),
        "--link-id",
        LINK,
        "--concurrency",
        "10",
        "--batch-size",
        "1000",
        "--execute",
        "--yes",
    ])
    .expect("valid unattended run");
    assert!(!approved.needs_confirmation());
    assert_eq!(
        approved.requested_links(),
        Some(vec![
            LINK.parse().unwrap(),
            OTHER_LINK.parse().unwrap(),
            LINK.parse().unwrap()
        ])
    );
    assert_eq!(approved.concurrency, MAX_CONCURRENCY);
    assert_eq!(approved.batch_size, MAX_BATCH_SIZE);

    let tunnelled = parse(&["--env", "dev", "--all-links", "--tunnel-port", "18041"])
        .expect("valid tunnelled preview");
    assert_eq!(tunnelled.tunnel_port.map(NonZeroU16::get), Some(18041));
}

#[test]
fn refuses_a_run_without_a_target_or_with_limits_out_of_range() {
    for args in [
        vec![],
        vec!["--all-links"],
        vec!["--env", "dev"],
        vec!["--env", "staging", "--all-links"],
        vec!["--env", "dev", "--all-links", "--link-id", LINK],
        vec!["--env", "dev", "--link-id", "not-a-uuid"],
        vec!["--env", "dev", "--all-links", "--yes"],
        vec!["--env", "dev", "--all-links", "--concurrency", "0"],
        vec!["--env", "dev", "--all-links", "--concurrency", "11"],
        vec!["--env", "dev", "--all-links", "--batch-size", "0"],
        vec!["--env", "dev", "--all-links", "--batch-size", "1001"],
        vec!["--env", "dev", "--all-links", "--tunnel-port", "0"],
    ] {
        let Err(error) = parse(&args) else {
            panic!("accepted {args:?}");
        };
        assert_ne!(error.kind(), ErrorKind::DisplayHelp, "{args:?}");
    }
}

fn destination() -> Destination<'static> {
    Destination {
        environment: Environment::Production,
        host: "macro-db-prod.example.us-east-1.rds.amazonaws.com",
        database: "macrodb",
        tunnel: Some("127.0.0.1:18041"),
    }
}

#[test]
fn proceeds_only_on_an_exact_yes_and_shows_where_and_how_wide() {
    let cli = parse(&[
        "--env",
        "prod",
        "--all-links",
        "--concurrency",
        "3",
        "--execute",
    ])
    .expect("valid run");
    for (answer, proceeds) in [
        ("yes\n", true),
        ("yes\r\n", true),
        ("y\n", false),
        ("YES\n", false),
        (" yes\n", false),
        ("", false),
    ] {
        let mut prompt = Vec::new();
        assert_eq!(
            confirm(answer.as_bytes(), &mut prompt, &destination(), &cli),
            proceeds,
            "{answer:?}"
        );
        let prompt = String::from_utf8(prompt).unwrap();
        assert_eq!(
            prompt,
            "Queue Outlook mail in unlisted folders for another read, every Outlook link, 3 at a time, in prod (macro-db-prod.example.us-east-1.rds.amazonaws.com/macrodb through 127.0.0.1:18041)? Type 'yes' to proceed: "
        );
    }

    let one = parse(&["--env", "prod", "--link-id", LINK, "--execute"]).expect("valid run");
    let mut prompt = Vec::new();
    confirm("no\n".as_bytes(), &mut prompt, &destination(), &one);
    assert!(
        String::from_utf8(prompt)
            .unwrap()
            .contains(&format!("link {LINK}, 1 at a time"))
    );
}

fn report() -> Report {
    let mut report = Report::new(RecheckMode::Apply);
    report.add(
        LinkOutcome::Rechecked,
        &RecheckCounts {
            recoverable: 3,
            other: 2,
            batches: 1,
            queued: 5,
            settled: 3,
            found: 1,
            abandoned: 1,
        },
    );
    report.add(LinkOutcome::Undiscovered, &RecheckCounts::default());
    report.add(
        LinkOutcome::Rechecked,
        &RecheckCounts {
            recoverable: 1,
            batches: 1,
            queued: 1,
            settled: 1,
            ..RecheckCounts::default()
        },
    );
    report
}

#[test]
fn reports_outcomes_and_totals_as_a_line_or_one_json_document() {
    let mut text = Vec::new();
    write_report(&mut text, false, &report()).unwrap();
    assert_eq!(
        String::from_utf8(text).unwrap(),
        "mode=execute links=3 rechecked=2 undiscovered=1\nrecoverable=4 other=2 batches=2 queued=6 settled=4 found=1 abandoned=1\n"
    );

    let mut json = Vec::new();
    write_report(&mut json, true, &report()).unwrap();
    let json = String::from_utf8(json).unwrap();
    assert_eq!(json.lines().count(), 1);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap(),
        serde_json::json!({
            "mode": "execute",
            "links": 3,
            "outcomes": {"rechecked": 2, "undiscovered": 1},
            "totals": {
                "recoverable": 4, "other": 2, "batches": 2, "queued": 6,
                "settled": 4, "found": 1, "abandoned": 1
            },
            "failed": []
        })
    );
    assert_eq!(report().outcome(), Outcome::Success);
}

#[test]
fn a_failed_link_fails_the_run_and_is_named_for_a_rerun() {
    let mut report = Report::new(RecheckMode::Verify);
    report.add(LinkOutcome::Planned, &RecheckCounts::default());
    report.fail(LINK.parse().unwrap());
    report.fail(OTHER_LINK.parse().unwrap());

    let mut text = Vec::new();
    write_report(&mut text, false, &report).unwrap();
    assert_eq!(
        String::from_utf8(text).unwrap(),
        format!(
            "mode=dry-run links=3 failed=2 planned=1\nrecoverable=0 other=0 batches=0 queued=0 settled=0 found=0 abandoned=0\nrerun the failed links with --link-id {LINK},{OTHER_LINK}\n"
        )
    );
    assert_eq!(report.outcome(), Outcome::Failed);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
