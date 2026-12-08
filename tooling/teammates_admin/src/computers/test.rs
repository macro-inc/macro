use clap::Parser;
use hosted_runtimes_core::enrollment::EnrollmentGeneration;

use super::*;

const COMPUTER: &str = "01930000-0000-7000-8000-0000000000c1";

/// `computers` alone, as the root parses it.
#[derive(Debug, clap::Parser)]
struct Root {
    #[command(subcommand)]
    computers: ComputerCommandLine,
}

fn parse(line: &[&str]) -> ComputerCommandLine {
    Root::try_parse_from(std::iter::once("computers").chain(line.iter().copied()))
        .unwrap()
        .computers
}

fn computer() -> ComputerId {
    ComputerId::new_from_uuid(COMPUTER.parse().unwrap())
}

#[test]
fn a_teammate_is_named_by_its_computer_or_its_account() {
    let by_computer: Teammate = COMPUTER.parse().unwrap();
    assert_eq!(
        redeliver(by_computer, COMPUTER.to_owned()),
        ComputerCommand::Redeliver {
            teammate: TeammateRef::Computer {
                computer: computer()
            },
            confirm: COMPUTER.to_owned(),
        }
    );

    let by_account: Teammate = "macro|ada@agents.macro.invalid".parse().unwrap();
    assert_eq!(
        TeammateRef::from(by_account).typed(),
        "macro|ada@agents.macro.invalid"
    );

    assert!("ada".parse::<Teammate>().is_err());
}

#[test]
fn move_takes_the_computer_and_the_host() {
    let ComputerCommandLine::Move {
        computer: moved,
        to_host,
        yes,
    } = parse(&[
        "move",
        COMPUTER,
        "--to-host",
        "01930000-0000-7000-8000-0000000000d2",
        "--yes",
    ])
    else {
        panic!("not move");
    };
    assert_eq!(moved, computer());
    assert_eq!(to_host.to_string(), "01930000-0000-7000-8000-0000000000d2");
    assert!(yes);
}

#[test]
fn the_outcome_says_whether_it_was_handed_over_and_what_becomes_of_the_key() {
    let generation = EnrollmentGeneration::new(3);
    let handed = |delivered, revocation| ComputerOutcome::Redelivered {
        computer: computer(),
        generation,
        delivered,
        revocation,
    };

    assert_eq!(
        lines(&handed(true, Revocation::Pending)),
        vec![format!(
            "computer {COMPUTER} generation 3: environment handed over; previous API key revoked once the agent reports online with the new one"
        )]
    );
    assert_eq!(
        lines(&handed(false, Revocation::Kept)),
        vec![format!(
            "computer {COMPUTER} generation 3: environment not handed over; previous API key kept"
        )]
    );
}

#[test]
fn list_narrows_by_each_filter_and_asks_for_at_most_the_most_by_default() {
    let ComputerCommandLine::List {
        host,
        team,
        agent,
        hibernated,
        limit,
    } = parse(&[
        "list",
        "--team",
        "01930000-0000-7000-8000-0000000000e1",
        "--agent",
        "macro|ada@agents.macro.invalid",
        "--hibernated",
        "true",
    ])
    else {
        panic!("not list");
    };
    assert_eq!(host, None);
    assert_eq!(
        team,
        Some("01930000-0000-7000-8000-0000000000e1".parse().unwrap())
    );
    assert_eq!(
        agent.as_ref().map(|agent| agent.as_ref()),
        Some("macro|ada@agents.macro.invalid")
    );
    assert_eq!(hibernated, Some(true));
    assert_eq!(limit, MAX_LISTED_COMPUTERS);

    assert!(
        Root::try_parse_from(["computers", "list", "--limit", "101"]).is_err(),
        "a list is at most {MAX_LISTED_COMPUTERS}"
    );
}

#[test]
fn show_prints_the_first_setups_milestones() {
    use chrono::TimeZone;
    use hosted_runtimes_core::models::ComputerStatusKind;
    use hosted_runtimes_core::setup::SetupTimeline;

    let at = |second: i64| {
        chrono::Utc
            .timestamp_opt(1_800_000_000 + second, 0)
            .unwrap()
    };
    let outcome = ComputerOutcome::Computer {
        computer: ComputerFacts {
            id: computer(),
            team_id: "01930000-0000-7000-8000-0000000000e1".parse().unwrap(),
            host: None,
            status: ComputerStatusKind::Ready,
            image: None,
            runtime_version: None,
            runtime_bundle: None,
            enrollment_generation: None,
            hibernated: false,
            enrolled_at: None,
            created_at: Some(at(0)),
            setup: Some(SetupTimeline {
                reserved_at: at(0),
                provisioned_at: Some(at(1)),
                booting_at: Some(at(2)),
                connected_at: Some(at(5)),
                waited_for_capacity: false,
                agent_delivered_at: Some(at(6)),
                agent_online_at: None,
            }),
        },
    };

    assert_eq!(
        lines(&outcome)[1..],
        [
            "  setup: reserved 2027-01-15 08:00:00 UTC",
            "  provisioned: 2027-01-15 08:00:01 UTC",
            "  booting: 2027-01-15 08:00:02 UTC",
            "  connected: 2027-01-15 08:00:05 UTC",
            "  agent delivered: 2027-01-15 08:00:06 UTC",
            "  agent online: not yet",
        ]
    );
}
