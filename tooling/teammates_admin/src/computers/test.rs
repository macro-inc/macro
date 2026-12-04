use hosted_runtimes::domain::enrollment::EnrollmentGeneration;

use super::*;

const COMPUTER: &str = "01930000-0000-7000-8000-0000000000c1";

#[test]
fn a_teammate_is_named_by_its_computer_or_its_account() {
    let by_computer: Teammate = COMPUTER.parse().unwrap();
    assert_eq!(
        by_computer.redeliver_route(),
        format!("/internal/computers/{COMPUTER}/agent/redeliver")
    );
    assert_eq!(by_computer.typed(), COMPUTER);

    let by_account: Teammate = "macro|ada@agents.macro.invalid".parse().unwrap();
    assert_eq!(
        by_account.redeliver_route(),
        "/internal/agents/macro|ada@agents.macro.invalid/redeliver"
    );
    assert_eq!(by_account.typed(), "macro|ada@agents.macro.invalid");

    assert!("ada".parse::<Teammate>().is_err());
}

#[test]
fn the_outcome_says_whether_it_was_handed_over_and_what_becomes_of_the_key() {
    let computer = ComputerId::new_from_uuid(COMPUTER.parse().unwrap());
    let generation = EnrollmentGeneration::new(3);

    assert_eq!(
        outcome(&AgentRedelivery::new(computer, generation, true)),
        format!(
            "computer {COMPUTER} generation 3: environment handed over; previous API key revoked once the agent reports online with the new one"
        )
    );
    assert_eq!(
        outcome(&AgentRedelivery::new(computer, generation, false)),
        format!(
            "computer {COMPUTER} generation 3: environment not handed over; previous API key kept"
        )
    );
}
