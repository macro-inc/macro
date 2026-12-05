use clap::Parser;

use super::*;

const COMPUTER: &str = "01930000-0000-7000-8000-0000000000c1";

/// `agents` alone, as the root parses it.
#[derive(Debug, clap::Parser)]
struct Root {
    #[command(subcommand)]
    agents: AgentCommandLine,
}

fn parse(line: &[&str]) -> Result<AgentCommandLine, clap::Error> {
    Root::try_parse_from(std::iter::once("agents").chain(line.iter().copied()))
        .map(|root| root.agents)
}

#[test]
fn list_takes_a_team_or_an_owner_never_both() {
    let team = Uuid::from_u128(5).to_string();
    let AgentCommandLine::List {
        team: by_team,
        owner,
    } = parse(&["list", "--team", &team]).unwrap()
    else {
        panic!("not list");
    };
    assert_eq!(
        list(by_team, owner).unwrap(),
        AgentCommand::List {
            of: AgentsOf::Team {
                team: Uuid::from_u128(5)
            }
        }
    );
    assert!(parse(&["list"]).is_err());
    assert!(parse(&["list", "--team", &team, "--owner", "macro|a@b.c"]).is_err());
}

#[test]
fn an_owner_is_named_by_their_email_or_their_user_id() {
    let owner_of = |typed: &str| {
        let AgentCommandLine::List { team, owner } = parse(&["list", "--owner", typed]).unwrap()
        else {
            panic!("not list");
        };
        list(team, owner).map_err(|_| ())
    };
    let expected = Ok(AgentCommand::List {
        of: AgentsOf::Owner {
            user_id: "macro|ada@example.com".to_owned(),
        },
    });

    assert_eq!(owner_of("ada@example.com"), expected);
    assert_eq!(owner_of("macro|ada@example.com"), expected);
    assert_eq!(owner_of("Ada@Example.com"), expected);
    assert_eq!(owner_of("ada"), Err(()));
    assert_eq!(owner_of("ada@"), Err(()));
}

#[test]
fn an_agent_is_named_by_its_computer_or_its_user_id() {
    let by_computer: Agent = COMPUTER.parse().unwrap();
    let by_user: Agent = "macro|ada-1@agents.macro.invalid".parse().unwrap();

    assert_eq!(by_computer.0.typed(), COMPUTER);
    assert!(matches!(by_user.0, AgentRef::Agent { .. }));
    assert!("ada".parse::<Agent>().is_err());
}

#[test]
fn remove_needs_a_reason_from_the_closed_set() {
    assert!(parse(&["remove", COMPUTER]).is_err());
    let AgentCommandLine::Remove { dry_run, yes, .. } =
        parse(&["remove", COMPUTER, "--reason", "seat-ended", "--dry-run"]).unwrap()
    else {
        panic!("not remove");
    };
    assert!(dry_run && !yes);
    assert!(parse(&["remove", COMPUTER, "--reason", "the owner asked"]).is_err());
}
