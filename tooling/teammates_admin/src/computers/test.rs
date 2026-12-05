use clap::Parser;
use hosted_runtimes::domain::enrollment::EnrollmentGeneration;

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
